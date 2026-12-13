/* Welcome Local camera-noise filter (LADSPA, 16 kHz mono, libc and libm only).
 *
 * The Netatmo Welcome adds its own steady hiss and hum to the microphone signal. This filter knows
 * that noise's fingerprint (noise_profile.h) and removes only what matches it. The live audio can
 * only lower that estimate, never raise it: a camera with less noise is cut less, and a cricket or
 * an alarm can never be learned as noise beyond what the fingerprint already holds.
 *
 * Method: 512-point short-time Fourier transform with a square-root Hann window and 50% overlap;
 * a Wiener gain from the decision-directed signal-to-noise estimate (Ephraim and Malah, 1984),
 * a second pass that removes its one-frame lag (Plapous, Marro and Scalart, 2006), and light
 * smoothing across frequency. Delay: 32 ms. */
#include <float.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include "ladspa.h"
#include "noise_profile.h"

#define NFFT 512
#define HOP 256
#define BINS 257
#define ALPHA 0.98f /* smoothing of the signal-to-noise estimate */
/* The noise actually present is judged from the quietest moment of each frequency over the last
 * WINDOWS x WINDOW_HOPS frames (6 s). A minimum lies below the average, so it is scaled up. */
#define WINDOWS 8
#define WINDOW_HOPS 48
#define MIN_TO_NOISE 8.0f
#define SETTLE_HOPS 16   /* ignore the first quarter second, while the average is still forming */
#define DIGITAL_SILENCE 1e-9f /* a muted or missing frame says nothing about the camera */

typedef struct {
    float window[NFFT], tw_re[NFFT / 2], tw_im[NFFT / 2];
    float in_prev[HOP], ola[HOP], clean[BINS];
    float smooth[BINS], low[WINDOWS][BINS];
    float in[HOP], out[HOP];
    int fill, age, window_now;
    /* in, out, maximum attenuation (dB), noise estimate scale (dB), safety check margin (dB) */
    LADSPA_Data *port[5];
} Plugin;

static void fft(const Plugin *p, float *re, float *im, int inverse) {
    for (int i = 1, j = 0; i < NFFT; i++) {
        int bit = NFFT >> 1;
        for (; j & bit; bit >>= 1) j ^= bit;
        j ^= bit;
        if (i < j) {
            float t = re[i]; re[i] = re[j]; re[j] = t;
            t = im[i]; im[i] = im[j]; im[j] = t;
        }
    }
    for (int len = 2; len <= NFFT; len <<= 1)
        for (int i = 0; i < NFFT; i += len)
            for (int k = 0; k < len / 2; k++) {
                float wr = p->tw_re[k * NFFT / len];
                float wi = inverse ? -p->tw_im[k * NFFT / len] : p->tw_im[k * NFFT / len];
                int a = i + k, b = a + len / 2;
                float tr = re[b] * wr - im[b] * wi, ti = re[b] * wi + im[b] * wr;
                re[b] = re[a] - tr; im[b] = im[a] - ti;
                re[a] += tr; im[a] += ti;
            }
}

static void process_hop(Plugin *p, float floor_gain, float scale, float trust) {
    float re[NFFT], im[NFFT] = {0}, gain[BINS];
    for (int i = 0; i < HOP; i++) {
        re[i] = p->in_prev[i] * p->window[i];
        re[HOP + i] = p->in[i] * p->window[HOP + i];
    }
    memcpy(p->in_prev, p->in, sizeof p->in);
    fft(p, re, im, 0);
    float total = 0;
    for (int f = 0; f < BINS; f++) total += re[f] * re[f] + im[f] * im[f];
    int heard_something = total > DIGITAL_SILENCE;
    if (heard_something) p->age++;
    if (heard_something && p->age % WINDOW_HOPS == 0) {
        p->window_now = (p->window_now + 1) % WINDOWS;
        for (int f = 0; f < BINS; f++) p->low[p->window_now][f] = FLT_MAX;
    }
    for (int f = 0; f < BINS; f++) {
        float power = re[f] * re[f] + im[f] * im[f];
        if (heard_something) {
            p->smooth[f] = p->age > 1 ? 0.8f * p->smooth[f] + 0.2f * power : power;
            if (p->age > SETTLE_HOPS && p->smooth[f] < p->low[p->window_now][f]) p->low[p->window_now][f] = p->smooth[f];
        }
        float quietest = p->low[0][f];
        for (int w = 1; w < WINDOWS; w++)
            if (p->low[w][f] < quietest) quietest = p->low[w][f];
        float present = quietest * trust;
        float noise = (present < NOISE[f] ? present : NOISE[f]) * scale + 1e-20f;
        float post = power / noise;
        float prio = ALPHA * p->clean[f] / noise + (1 - ALPHA) * (post > 1 ? post - 1 : 0);
        float g = prio / (1 + prio);
        float refined = g * g * post; /* second pass, on this frame's own estimate */
        g = refined / (1 + refined);
        gain[f] = g > floor_gain ? g : floor_gain;
        p->clean[f] = g * g * power;
    }
    for (int f = 0; f < BINS; f++) {
        float g = 0.5f * gain[f] + 0.25f * (gain[f ? f - 1 : 1] + gain[f < BINS - 1 ? f + 1 : BINS - 2]);
        re[f] *= g;
        im[f] *= g;
    }
    for (int f = 1; f < NFFT / 2; f++) {
        re[NFFT - f] = re[f];
        im[NFFT - f] = -im[f];
    }
    fft(p, re, im, 1);
    for (int i = 0; i < HOP; i++) {
        p->out[i] = p->ola[i] + re[i] * p->window[i] / NFFT;
        p->ola[i] = re[HOP + i] * p->window[HOP + i] / NFFT;
    }
}

static void activate(LADSPA_Handle h) {
    Plugin *p = h;
    const double pi = 3.14159265358979323846;
    memset(p->in_prev, 0, sizeof p->in_prev);
    memset(p->ola, 0, sizeof p->ola);
    memset(p->clean, 0, sizeof p->clean);
    memset(p->out, 0, sizeof p->out);
    p->fill = p->age = p->window_now = 0;
    memset(p->smooth, 0, sizeof p->smooth);
    for (int w = 0; w < WINDOWS; w++)
        for (int f = 0; f < BINS; f++) p->low[w][f] = FLT_MAX;
    for (int i = 0; i < NFFT; i++) p->window[i] = (float)sqrt(0.5 - 0.5 * cos(2 * pi * i / NFFT));
    for (int i = 0; i < NFFT / 2; i++) {
        p->tw_re[i] = (float)cos(-2 * pi * i / NFFT);
        p->tw_im[i] = (float)sin(-2 * pi * i / NFFT);
    }
}
static LADSPA_Handle create(const LADSPA_Descriptor *d, unsigned long rate) {
    (void)d;
    if (rate != 16000) return NULL;
    Plugin *p = calloc(1, sizeof *p);
    if (p) activate(p);
    return p;
}
static void connect_port(LADSPA_Handle h, unsigned long i, LADSPA_Data *data) {
    if (i < 5) ((Plugin *)h)->port[i] = data;
}
static void run(LADSPA_Handle h, unsigned long count) {
    Plugin *p = h;
    float floor_gain = powf(10.0f, -*p->port[2] / 20.0f);
    float scale = powf(10.0f, *p->port[3] / 10.0f);
    float trust = MIN_TO_NOISE * powf(10.0f, *p->port[4] / 10.0f);
    for (unsigned long i = 0; i < count; i++) {
        float s = p->port[0][i]; /* read first: the host may use one buffer for in and out */
        p->port[1][i] = p->out[p->fill];
        p->in[p->fill] = s;
        if (++p->fill == HOP) {
            process_hop(p, floor_gain, scale, trust);
            p->fill = 0;
        }
    }
}
static void cleanup(LADSPA_Handle h) { free(h); }

static const LADSPA_PortDescriptor PORTS[5] = {
    LADSPA_PORT_INPUT | LADSPA_PORT_AUDIO, LADSPA_PORT_OUTPUT | LADSPA_PORT_AUDIO,
    LADSPA_PORT_INPUT | LADSPA_PORT_CONTROL, LADSPA_PORT_INPUT | LADSPA_PORT_CONTROL,
    LADSPA_PORT_INPUT | LADSPA_PORT_CONTROL};
static const char *const NAMES[5] = {"Input", "Output", "Maximum attenuation (dB)", "Noise scale (dB)",
                                     "Safety check margin (dB)"};
static const LADSPA_PortRangeHint HINTS[5] = {
    {0, 0, 0}, {0, 0, 0},
    {LADSPA_HINT_BOUNDED_BELOW | LADSPA_HINT_BOUNDED_ABOVE | LADSPA_HINT_DEFAULT_HIGH, 0, 80},
    {LADSPA_HINT_BOUNDED_BELOW | LADSPA_HINT_BOUNDED_ABOVE | LADSPA_HINT_DEFAULT_0, -12, 12},
    {LADSPA_HINT_BOUNDED_BELOW | LADSPA_HINT_BOUNDED_ABOVE | LADSPA_HINT_DEFAULT_0, 0, 24}};
static const LADSPA_Descriptor DESCRIPTOR = {
    .UniqueID = 4743, .Label = "camnoise_mono", .Name = "Welcome camera-noise filter",
    .Maker = "welcome-local", .Copyright = "MIT or Apache-2.0", .PortCount = 5,
    .PortDescriptors = PORTS, .PortNames = NAMES, .PortRangeHints = HINTS, .instantiate = create,
    .connect_port = connect_port, .activate = activate, .run = run, .cleanup = cleanup};

__attribute__((visibility("default")))
const LADSPA_Descriptor *ladspa_descriptor(unsigned long index) {
    return index == 0 ? &DESCRIPTOR : NULL;
}
