#define _GNU_SOURCE
#include <dlfcn.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

enum { FRAMES = 256, ENCS = 7, ERBS = 1, DFS = 2, TOTAL = 11746 };
static const size_t enc_sizes[ENCS] = {2048, 1024, 512, 512, 512, 6144, 1};
static const size_t erb_sizes[ERBS] = {32};
static const size_t df_sizes[DFS] = {960, 1};
typedef size_t (*size_fn)(void);
typedef void (*reset_fn)(void *);
typedef void (*run_fn)(void *, const unsigned char *, const float *const *,
                       float *const *);
typedef struct {
  void *so;
  unsigned char *ew, *rw, *dw;
  void *es, *rs, *ds;
  size_fn esz, rsz, dsz;
  reset_fn er, rr, dr;
  run_fn eu, ru, du;
  float *eo[ENCS], *ro[ERBS], *dout[DFS];
} Engine;

static void *sym(void *h, const char *n) {
  void *p = dlsym(h, n);
  if (!p) {
    fprintf(stderr, "missing %s\n", n);
    exit(2);
  }
  return p;
}
static unsigned char *load(const char *p) {
  FILE *f = fopen(p, "rb");
  if (!f) {
    perror(p);
    exit(2);
  }
  fseek(f, 0, SEEK_END);
  long n = ftell(f);
  rewind(f);
  unsigned char *b = malloc(n);
  if (fread(b, 1, n, f) != (size_t)n)
    exit(2);
  fclose(f);
  return b;
}
static Engine open_engine(const char *so, const char *base) {
  Engine e = {0};
  char path[1024], name[64];
  e.so = dlopen(so, RTLD_NOW | RTLD_LOCAL);
  if (!e.so) {
    fprintf(stderr, "%s\n", dlerror());
    exit(2);
  }
#define LOAD_GRAPH(n, cap)                                                     \
  do {                                                                         \
    snprintf(name, sizeof(name), "%s_size", n);                                \
    e.cap##sz = (size_fn)sym(e.so, name);                                      \
    snprintf(name, sizeof(name), "%s_reset", n);                               \
    e.cap##r = (reset_fn)sym(e.so, name);                                      \
    snprintf(name, sizeof(name), "%s_run", n);                                 \
    e.cap##u = (run_fn)sym(e.so, name);                                        \
  } while (0)
  LOAD_GRAPH("enc", e);
  LOAD_GRAPH("erb_dec", r);
  LOAD_GRAPH("df_dec", d);
  snprintf(path, sizeof(path), "%s/enc.bin", base);
  e.ew = load(path);
  snprintf(path, sizeof(path), "%s/erb_dec.bin", base);
  e.rw = load(path);
  snprintf(path, sizeof(path), "%s/df_dec.bin", base);
  e.dw = load(path);
  e.es = calloc(1, e.esz());
  e.rs = calloc(1, e.rsz());
  e.ds = calloc(1, e.dsz());
  for (int i = 0; i < ENCS; i++)
    e.eo[i] = calloc(enc_sizes[i], 4);
  for (int i = 0; i < ERBS; i++)
    e.ro[i] = calloc(erb_sizes[i], 4);
  for (int i = 0; i < DFS; i++)
    e.dout[i] = calloc(df_sizes[i], 4);
  e.er(e.es);
  e.rr(e.rs);
  e.dr(e.ds);
  return e;
}
static void reset(Engine *e) {
  e->er(e->es);
  e->rr(e->rs);
  e->dr(e->ds);
}
static float feats[FRAMES][224];
static void init_feats(void) {
  uint32_t x = 43;
  for (int f = 0; f < FRAMES; f++)
    for (int i = 0; i < 224; i++) {
      x ^= x << 13;
      x ^= x >> 17;
      x ^= x << 5;
      feats[f][i] = (((int32_t)(x & 0xffff) - 32768) / 32768.0f) * .3f;
    }
}
static void run_frames(Engine *e, float *out) {
  for (int f = 0; f < FRAMES; f++) {
    const float *ei[2] = {feats[f], feats[f] + 32};
    e->eu(e->es, e->ew, ei, e->eo);
    const float *ri[5] = {e->eo[4], e->eo[3], e->eo[2], e->eo[1], e->eo[0]};
    e->ru(e->rs, e->rw, ri, e->ro);
    const float *di[2] = {e->eo[4], e->eo[5]};
    e->du(e->ds, e->dw, di, e->dout);
    if (out) {
      float *p = out + (size_t)f * TOTAL;
      for (int i = 0; i < ENCS; i++) {
        memcpy(p, e->eo[i], enc_sizes[i] * 4);
        p += enc_sizes[i];
      }
      for (int i = 0; i < ERBS; i++) {
        memcpy(p, e->ro[i], erb_sizes[i] * 4);
        p += erb_sizes[i];
      }
      for (int i = 0; i < DFS; i++) {
        memcpy(p, e->dout[i], df_sizes[i] * 4);
        p += df_sizes[i];
      }
    }
  }
}
static double cpu(void) {
  struct timespec t;
  clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &t);
  return t.tv_sec + t.tv_nsec * 1e-9;
}
static int cmp(const void *a, const void *b) {
  double x = *(const double *)a, y = *(const double *)b;
  return (x > y) - (x < y);
}
int main(int argc, char **argv) {
  if (argc != 4)
    return 2;
  init_feats();
  Engine a = open_engine(argv[1], argv[3]), b = open_engine(argv[2], argv[3]);
  size_t n = (size_t)FRAMES * TOTAL;
  float *ar = malloc(n * 4), *br = malloc(n * 4);
  run_frames(&a, ar);
  run_frames(&b, br);
  size_t mismatch = 0;
  double max = 0;
  for (size_t i = 0; i < n; i++) {
    if (memcmp(ar + i, br + i, 4)) {
      mismatch++;
      double d = fabs((double)ar[i] - br[i]);
      if (d > max)
        max = d;
    }
  }
  double ta[5], tb[5];
  for (int i = 0; i < 5; i++) {
    Engine *x = (i & 1) ? &b : &a, *y = (i & 1) ? &a : &b;
    reset(x);
    double t = cpu();
    run_frames(x, NULL);
    (i & 1 ? tb : ta)[i] = cpu() - t;
    reset(y);
    t = cpu();
    run_frames(y, NULL);
    (i & 1 ? ta : tb)[i] = cpu() - t;
  }
  qsort(ta, 5, sizeof(double), cmp);
  qsort(tb, 5, sizeof(double), cmp);
  printf("C whole-model 256-hop CPU median: ref=%.6fs candidate=%.6fs "
         "speedup=%.3fx\n",
         ta[2], tb[2], ta[2] / tb[2]);
  printf("checked floats=%zu mismatches=%zu max_abs_diff=%.9g bit-exact=%s\n",
         n, mismatch, max, mismatch ? "no" : "yes");
  return mismatch ? 1 : 0;
}
