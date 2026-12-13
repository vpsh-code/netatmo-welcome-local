#define conv conv_reference
#include "../../vendor-src/compact-audio/kernels/conv-depthwise.c"
#undef conv
#include "conv-candidate.c"
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static double now(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec + t.tv_nsec * 1e-9;
}
static uint32_t rng = 1;
static float sample(void) {
  rng = rng * 1664525u + 1013904223u;
  return ((int32_t)rng >> 8) * (1.0f / 8388608.0f);
}
static int cmpd(const void *a, const void *b) {
  double x = *(const double *)a, y = *(const double *)b;
  return (x > y) - (x < y);
}

int main(void) {
  /* Includes graph-like 1x1 planes and larger stress cases. */
  const int shapes[][3] = {
      {64, 64, 96}, {64, 64, 16}, {10, 10, 96}, {32, 64, 1024}, {64, 64, 4096}};
  for (unsigned s = 0; s < sizeof(shapes) / sizeof(shapes[0]); ++s) {
    int ci = shapes[s][0], co = shapes[s][1], plane = shapes[s][2];
    size_t nx = (size_t)ci * plane, nw = (size_t)ci * co,
           ny = (size_t)co * plane;
    float *x = malloc(nx * 4), *w = malloc(nw * 4), *bias = malloc(co * 4),
          *a = malloc(ny * 4), *b = malloc(ny * 4);
    for (size_t i = 0; i < nx; ++i)
      x[i] = sample();
    for (size_t i = 0; i < nw; ++i)
      w[i] = sample();
    for (int i = 0; i < co; ++i)
      bias[i] = sample();
    int d[14] = {ci, 1, plane, co, 1, 1, 1, 1, 1, 0, 0, 1, plane, 0};
    conv_reference(x, w, bias, a, d);
    conv_candidate(x, w, bias, b, d);
    if (memcmp(a, b, ny * 4)) {
      fprintf(stderr, "bit mismatch shape %d\n", s);
      return 1;
    }
    double ref[31], cand[31];
    for (int r = 0; r < 31; ++r) {
      double t = now();
      conv_reference(x, w, bias, a, d);
      ref[r] = now() - t;
      t = now();
      conv_candidate(x, w, bias, b, d);
      cand[r] = now() - t;
    }
    qsort(ref, 31, sizeof(double), cmpd);
    qsort(cand, 31, sizeof(double), cmpd);
    printf("1x1 ci=%d co=%d plane=%d: reference %.3f ms candidate %.3f ms "
           "speedup %.2fx; bitwise identical\n",
           ci, co, plane, ref[15] * 1e3, cand[15] * 1e3, ref[15] / cand[15]);
    free(x);
    free(w);
    free(bias);
    free(a);
    free(b);
  }
  return 0;
}
