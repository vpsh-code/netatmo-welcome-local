#include <stddef.h>

/* Bit-order-preserving 1x1 convolution candidate. restrict lets the compiler
   vectorize pixel loops without emitting runtime overlap checks. */
void conv_candidate(const float *restrict x, const float *restrict w,
                    const float *restrict bias, float *restrict y,
                    const int *d) {
  int ci = d[0], hi = d[1], wi = d[2], co = d[3], kh = d[4], kw = d[5],
      g = d[6];
  int sy = d[7], sx = d[8], py = d[9], px = d[10], ho = d[11], wo = d[12],
      trans = d[13];
  int cg = ci / g, og = co / g;
  if (g == 1 && !trans && kh == 1 && kw == 1 && sy == 1 && sx == 1 && py == 0 &&
      px == 0 && ho == hi && wo == wi) {
    size_t plane = (size_t)hi * wi;
    for (int o = 0; o < co; ++o) {
      float *out = y + (size_t)o * plane;
      for (size_t p = 0; p < plane; ++p)
        out[p] = bias[o];
      for (int k = 0; k < cg; ++k) {
        float weight = w[o * cg + k];
        const float *in = x + ((size_t)(o / og) * cg + k) * plane;
        for (size_t p = 0; p < plane; ++p)
          out[p] += weight * in[p];
      }
    }
    return;
  }
  /* For unsupported geometries, callers should use the reference kernel. */
}
