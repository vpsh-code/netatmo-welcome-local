/* "What Voice Focus takes out": the camera's sound minus what the DeepFilterNet chain returns.
 *
 * The stripped FFmpeg in the image has no filter that can subtract one signal from another, so the
 * difference is made here. This descriptor loads the DeepFilterNet LADSPA plugin that is already in the
 * image, feeds it the way the Voice Focus stream does (150 Hz high-pass, +20 dB, limit at 0.9), takes the
 * +20 dB back, delays the untouched camera sound by the plugin's own latency and subtracts. The make-up
 * compressor of Voice Focus is not part of it, because it removes nothing.
 *
 * 48 kHz mono. Controls: pre-gain (dB), high-pass (Hz), alignment delay (samples).
 * If the DeepFilterNet plugin cannot be loaded the output is silence: it never passes off the camera
 * sound as "removed". */
#include <dlfcn.h>

#define DFN_PATH_DEFAULT "/opt/netatmo-welcome-local/libdeep_filter_ladspa.so"
#define DFN_BLOCK 4096
#define DFN_RING 16384

typedef struct {
    float *port[5];                        /* in, out, gain dB, high-pass Hz, delay samples */
    const LADSPA_Descriptor *d;
    LADSPA_Handle h;
    float in[DFN_BLOCK], out[DFN_BLOCK], ctl[8];
    float ring[DFN_RING];
    unsigned pos;
    double hz1, hz2, hc_cur;               /* high-pass state */
    double b0, b1, b2, a1, a2;
    int ok;
} DfnRemoved;

static const double DFN_CTL[6] = {100, -10, 30, 20, 0, 0.02};   /* as the Voice Focus recipe */

static void dfn_hp_set(DfnRemoved *s, double fc) {
    double w = 2 * 3.14159265358979323846 * fc / 48000.0, c = cos(w), a = sin(w) / (2 * 0.70710678118654752440);
    double a0 = 1 + a;
    s->b0 = (1 + c) / 2 / a0; s->b1 = -(1 + c) / a0; s->b2 = (1 + c) / 2 / a0;
    s->a1 = -2 * c / a0; s->a2 = (1 - a) / a0; s->hc_cur = fc;
}
static LADSPA_Handle dfn_create(const LADSPA_Descriptor *d, unsigned long rate) {
    (void)d;
    if (rate != 48000) return NULL;
    DfnRemoved *s = calloc(1, sizeof *s);
    if (!s) return NULL;
    const char *path = getenv("NATURAL_DFN_PATH");
    void *lib = dlopen(path && *path ? path : DFN_PATH_DEFAULT, RTLD_NOW | RTLD_LOCAL);
    const LADSPA_Descriptor *(*get)(unsigned long) = lib ? (const LADSPA_Descriptor *(*)(unsigned long))dlsym(lib, "ladspa_descriptor") : NULL;
    for (unsigned long i = 0; get && !s->d; i++) {
        const LADSPA_Descriptor *c = get(i);
        if (!c) break;
        if (c->Label && strcmp(c->Label, "deep_filter_mono") == 0) s->d = c;
    }
    if (s->d && (s->h = s->d->instantiate(s->d, 48000))) {
        unsigned nctl = 0;
        for (unsigned long p = 0; p < s->d->PortCount; p++) {
            LADSPA_PortDescriptor pd = s->d->PortDescriptors[p];
            if (pd & LADSPA_PORT_AUDIO) s->d->connect_port(s->h, p, (pd & LADSPA_PORT_INPUT) ? s->in : s->out);
            else if ((pd & LADSPA_PORT_CONTROL) && (pd & LADSPA_PORT_INPUT) && nctl < 6) {
                s->ctl[nctl] = (float)DFN_CTL[nctl];
                s->d->connect_port(s->h, p, &s->ctl[nctl]);
                nctl++;
            }
        }
        s->ok = nctl == 6;
    }
    return s;
}
static void dfn_connect(LADSPA_Handle h, unsigned long p, LADSPA_Data *data) { if (p < 5) ((DfnRemoved *)h)->port[p] = data; }
static void dfn_activate(LADSPA_Handle h) {
    DfnRemoved *s = h;
    if (s->ok && s->d->activate) s->d->activate(s->h);
}
static void dfn_run(LADSPA_Handle h, unsigned long n) {
    DfnRemoved *s = h;
    if (!s->port[0] || !s->port[1]) return;
    double gain_db = *s->port[2], hp = *s->port[3];
    unsigned delay = (unsigned)(*s->port[4] < 0 ? 0 : *s->port[4] > DFN_RING - DFN_BLOCK - 1 ? DFN_RING - DFN_BLOCK - 1 : *s->port[4]);
    float g = powf(10.0f, (float)gain_db / 20.0f);
    if (fabs(hp - s->hc_cur) > 0.5) dfn_hp_set(s, hp < 20 ? 20 : hp);
    for (unsigned long done = 0; done < n;) {
        unsigned m = (unsigned)(n - done < DFN_BLOCK ? n - done : DFN_BLOCK);
        const float *x = s->port[0] + done;
        if (!s->ok) { for (unsigned i = 0; i < m; i++) s->port[1][done + i] = 0.0f; done += m; continue; }
        for (unsigned i = 0; i < m; i++) {
            s->ring[(s->pos + i) % DFN_RING] = x[i];
            double v = x[i], y = s->b0 * v + s->hz1;
            s->hz1 = s->b1 * v - s->a1 * y + s->hz2;
            s->hz2 = s->b2 * v - s->a2 * y;
            float u = (float)y * g;
            s->in[i] = u > 0.9f ? 0.9f : u < -0.9f ? -0.9f : u;
        }
        s->d->run(s->h, m);
        for (unsigned i = 0; i < m; i++) {
            float raw = s->ring[(s->pos + i + DFN_RING - delay) % DFN_RING];
            s->port[1][done + i] = raw - s->out[i] / g;
        }
        s->pos = (s->pos + m) % DFN_RING;
        done += m;
    }
}
static void dfn_cleanup(LADSPA_Handle h) {
    DfnRemoved *s = h;
    if (s->ok && s->d->cleanup) s->d->cleanup(s->h);
    free(s);
}

static const LADSPA_PortDescriptor DFN_PORTS[5] = {
    LADSPA_PORT_INPUT | LADSPA_PORT_AUDIO, LADSPA_PORT_OUTPUT | LADSPA_PORT_AUDIO,
    LADSPA_PORT_INPUT | LADSPA_PORT_CONTROL, LADSPA_PORT_INPUT | LADSPA_PORT_CONTROL, LADSPA_PORT_INPUT | LADSPA_PORT_CONTROL};
static const char *const DFN_NAMES[5] = {"Input", "Output", "Pre-gain (dB)", "High-pass (Hz)", "Alignment delay (samples)"};
static const LADSPA_PortRangeHint DFN_HINTS[5] = {
    {0, 0, 0}, {0, 0, 0},
    {LADSPA_HINT_BOUNDED_BELOW | LADSPA_HINT_BOUNDED_ABOVE | LADSPA_HINT_DEFAULT_HIGH, 0, 40},
    {LADSPA_HINT_BOUNDED_BELOW | LADSPA_HINT_BOUNDED_ABOVE | LADSPA_HINT_DEFAULT_HIGH, 20, 400},
    {LADSPA_HINT_BOUNDED_BELOW | LADSPA_HINT_BOUNDED_ABOVE | LADSPA_HINT_DEFAULT_HIGH, 0, 12000}};
static const LADSPA_Descriptor DFN_DESCRIPTOR = {
    .UniqueID = 4745, .Label = "dfn_removed_mono", .Name = "Welcome Voice Focus removed sound",
    .Maker = "welcome-local", .Copyright = "MIT or Apache-2.0", .PortCount = 5,
    .PortDescriptors = DFN_PORTS, .PortNames = DFN_NAMES, .PortRangeHints = DFN_HINTS, .instantiate = dfn_create,
    .connect_port = dfn_connect, .activate = dfn_activate, .run = dfn_run, .cleanup = dfn_cleanup};
