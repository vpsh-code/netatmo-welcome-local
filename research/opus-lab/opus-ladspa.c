#define _POSIX_C_SOURCE 200809L
#include <dlfcn.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define PI 3.14159265358979323846

typedef void OpusEncoder;
typedef void OpusDecoder;
typedef void *LHandle;
typedef struct {
  unsigned long hint;
  float lo, hi;
} Hint;
typedef struct Desc Desc;
struct Desc {
  unsigned long id;
  const char *label;
  unsigned long props;
  const char *name, *maker, *copy;
  unsigned long ports;
  const unsigned long *pd;
  const char **pn;
  const Hint *hints;
  void *data;
  LHandle (*instantiate)(const Desc *, unsigned long);
  void (*connect)(LHandle, unsigned long, float *);
  void (*activate)(LHandle);
  void (*run)(LHandle, unsigned long);
  void *runadd, *gain;
  void (*deactivate)(LHandle);
  void (*cleanup)(LHandle);
};
typedef struct {
  double delay[240], gain, step;
  unsigned pos, remaining;
} Limiter;
typedef struct {
  void *ol, *pl;
  OpusDecoder *(*dc)(int, int, int *);
  int (*dec)(OpusDecoder *, const unsigned char *, int, float *, int, int);
  void (*dd)(OpusDecoder *);
  OpusEncoder *(*ec)(int, int, int, int *);
  int (*enc)(OpusEncoder *, const float *, int, unsigned char *, int);
  void (*ed)(OpusEncoder *);
  const Desc *(*get)(unsigned long);
  const Desc *d;
  LHandle h;
  float controls[6];
  double x1, x2, y1, y2, env;
  Limiter pre, post;
} P;
static void die(const char *s) {
  fprintf(stderr, "opus-ladspa: %s\n", s);
  exit(2);
}
static void *sym(void *h, const char *s) {
  void *p = dlsym(h, s);
  if (!p)
    die(s);
  return p;
}
static void load(P *p, const char *opus, const char *plugin) {
  p->pre.gain = p->post.gain = 1;
  p->ol = dlopen(opus, RTLD_NOW | RTLD_LOCAL);
  p->pl = dlopen(plugin, RTLD_NOW | RTLD_LOCAL);
  if (!p->ol || !p->pl)
    die("cannot load Opus or LADSPA library");
  *(void **)(&p->dc) = sym(p->ol, "opus_decoder_create");
  *(void **)(&p->dec) = sym(p->ol, "opus_decode_float");
  *(void **)(&p->dd) = sym(p->ol, "opus_decoder_destroy");
  *(void **)(&p->ec) = sym(p->ol, "opus_encoder_create");
  *(void **)(&p->enc) = sym(p->ol, "opus_encode_float");
  *(void **)(&p->ed) = sym(p->ol, "opus_encoder_destroy");
  *(void **)(&p->get) = sym(p->pl, "ladspa_descriptor");
  p->d = p->get(0);
  if (!p->d || strcmp(p->d->label, "deep_filter_mono") || p->d->ports != 8)
    die("mono DeepFilter LADSPA index 0 unavailable");
  p->h = p->d->instantiate(p->d, 48000);
  if (!p->h)
    die("LADSPA instantiate failed");
  float c[6] = {100, -10, 30, 20, 0, .02f};
  memcpy(p->controls, c, sizeof c);
  for (int i = 0; i < 6; i++)
    p->d->connect(p->h, (unsigned)i + 2, &p->controls[i]);
  if (p->d->activate)
    p->d->activate(p->h);
}
static void packet_write(FILE *f, const unsigned char *p, unsigned n) {
  unsigned char h[2] = {(n >> 8) & 255, n & 255};
  if (n > 65535 || fwrite(h, 1, 2, f) != 2 || fwrite(p, 1, n, f) != n)
    die("packet write failed");
}
static unsigned packet_read(FILE *f, unsigned char *p) {
  unsigned char h[2];
  size_t n = fread(h, 1, 2, f);
  if (!n)
    return 0;
  if (n != 2)
    die("truncated packet header");
  unsigned z = ((unsigned)h[0] << 8) | h[1];
  if (!z || fread(p, 1, z, f) != z)
    die("truncated packet");
  return z;
}
// A 5 ms delay allows a smooth ramp towards each upcoming peak.
// Consecutive peaks may change the ramp before it has completed.
static double limit(Limiter *l, double x) {
  double bound = fabs(x) > .9 ? .9 / fabs(x) : 1.0;
  double step = (bound - l->gain) / 240;
  if (bound < l->gain && (!l->remaining || step < l->step)) {
    l->step = step;
    l->remaining = 240;
  }
  l->delay[l->pos] = x;
  l->pos = (l->pos + 1) % 240;
  if (l->remaining) {
    l->gain += l->step;
    --l->remaining;
  } else
    l->gain += (1 - l->gain) / 2400;
  return fmax(-.9, fmin(.9, l->gain * l->delay[l->pos]));
}

static void block(P *p, float *in, float *out, unsigned n) {
  float hp[480], df[480];
  // Two-pole high-pass, Q=0.707, before the 20 dB gain stage.
  const double w = 2 * PI * 150 / 48000, c = cos(w),
               alpha = sin(w) / (2 * .707);
  for (unsigned i = 0; i < n; i++) {
    double x = in[i];
    double y = ((1 + c) * .5 * (x - 2 * p->x1 + p->x2) + 2 * c * p->y1 -
                (1 - alpha) * p->y2) /
               (1 + alpha);
    p->x2 = p->x1;
    p->x1 = x;
    p->y2 = p->y1;
    p->y1 = y;
    hp[i] = limit(&p->pre, 10 * y);
  }
  p->d->connect(p->h, 0, hp);
  p->d->connect(p->h, 1, df);
  p->d->run(p->h, n);
  // RMS compression, 4:1 above 0.035, 5 ms attack and 200 ms release.
  const double half = .5 * log(2.82843);
  for (unsigned i = 0; i < n; i++) {
    double x = df[i], power = x * x;
    p->env += (power - p->env) / (power > p->env ? 60 : 2400);
    double gain = 1;
    if (p->env > .035 * .035 / 2.82843) {
      double over = .5 * log(p->env / (.035 * .035));
      double reduction =
          over < half ? (over + half) * (over + half) / (4 * half) : over;
      gain = exp(-.75 * reduction);
    }
    out[i] = (float)(limit(&p->post, 2 * x * gain) / sqrt(2.0));
  }
}
static void process(P *p, FILE *in, FILE *out, unsigned *op, unsigned *ns) {
  int e = 0;
  OpusDecoder *d = p->dc(48000, 2, &e);
  OpusEncoder *enc = p->ec(48000, 2, 2051, &e);
  if (!d || !enc || e)
    die("Opus init failed");
  float decoded[11520], mono[5760], filtered[5760], frame[960], hold[1920];
  unsigned char pkt[65536], coded[65536];
  unsigned nout = 0, np = 0, used = 0;
  for (;;) {
    unsigned bytes = packet_read(in, pkt);
    if (!bytes)
      break;
    int n = p->dec(d, pkt, (int)bytes, decoded, 5760, 0);
    if (n < 0)
      die("Opus packet decode failed");
    if (n % 960)
      die("input packets must decode to 20ms multiples");
    for (int i = 0; i < n; i++)
      mono[i] = (decoded[2 * i] + decoded[2 * i + 1]) * .5f;
    for (int i = 0; i < n; i += 480)
      block(p, mono + i, filtered + i, 480);
    for (int i = 0; i < n; i += 480) {
      for (int j = 0; j < 480; j++) {
        frame[2 * j] = filtered[i + j];
        frame[2 * j + 1] = filtered[i + j];
      }
      if ((used & 1) == 0)
        memcpy(hold, frame, sizeof frame);
      else {
        memcpy(hold + 960, frame, sizeof frame);
        int z = p->enc(enc, hold, 960, coded, sizeof coded);
        if (z < 0)
          die("Opus encode failed");
        packet_write(out, coded, (unsigned)z);
        np++;
      }
      used++;
      nout += 480;
    }
  }
  if (used & 1)
    die("incomplete 20ms output frame");
  p->ed(enc);
  p->dd(d);
  *op = np;
  *ns = nout;
}
static void synthetic(P *p, FILE *out, unsigned seconds, unsigned *op,
                      unsigned *ns) {
  int e = 0;
  OpusEncoder *enc = p->ec(48000, 2, 2049, &e);
  if (!enc || e)
    die("synthetic encoder init failed");
  FILE *tmp = tmpfile();
  if (!tmp)
    die("tmpfile failed");
  float x[1920];
  unsigned char b[65536];
  for (unsigned f = 0; f < seconds * 50; f++) {
    for (unsigned i = 0; i < 960; i++) {
      unsigned t = f * 960 + i;
      float s = .16f * sinf(2.f * (float)PI * 440.f * t / 48000.f) +
                .025f * sinf(2.f * (float)PI * 73.f * t / 48000.f);
      x[2 * i] = s;
      x[2 * i + 1] = .8f * s;
    }
    int n = p->enc(enc, x, 960, b, sizeof b);
    if (n < 0)
      die("synthetic encode failed");
    packet_write(tmp, b, (unsigned)n);
  }
  p->ed(enc);
  rewind(tmp);
  process(p, tmp, out, op, ns);
  fclose(tmp);
}
int main(int argc, char **argv) {
  const char *opus = "libopus.so.0", *plugin = NULL, *input = NULL,
             *output = NULL;
  unsigned seconds = 0;
  for (int i = 1; i < argc; i++) {
    if (!strcmp(argv[i], "--opus") && i + 1 < argc)
      opus = argv[++i];
    else if (!strcmp(argv[i], "--plugin") && i + 1 < argc)
      plugin = argv[++i];
    else if (!strcmp(argv[i], "--input") && i + 1 < argc)
      input = argv[++i];
    else if (!strcmp(argv[i], "--output") && i + 1 < argc)
      output = argv[++i];
    else if (!strcmp(argv[i], "--synthetic") && i + 1 < argc)
      seconds = (unsigned)strtoul(argv[++i], 0, 10);
    else
      die("usage: opus-ladspa --plugin PLUGIN --output FILE (--input FILE | "
          "--synthetic SECONDS) [--opus LIB]");
  }
  if (!plugin || !output || ((input != NULL) == (seconds != 0)))
    die("select one input mode; require plugin and output");
  P p = {0};
  load(&p, opus, plugin);
  FILE *out = fopen(output, "wb");
  if (!out)
    die("output open failed");
  unsigned np = 0, ns = 0;
  if (input) {
    FILE *in = fopen(input, "rb");
    if (!in)
      die("input open failed");
    process(&p, in, out, &np, &ns);
    fclose(in);
  } else
    synthetic(&p, out, seconds, &np, &ns);
  fclose(out);
  if (p.d->deactivate)
    p.d->deactivate(p.h);
  p.d->cleanup(p.h);
  dlclose(p.pl);
  dlclose(p.ol);
  fprintf(stderr,
          "PASS packets=%u samples=%u seconds=%.3f rate=48000 "
          "output=duplicated-mono-stereo\n",
          np, ns, (double)ns / 48000.);
  return 0;
}
