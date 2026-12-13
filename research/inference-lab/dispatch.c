#define conv conv_reference
#include "../../vendor-src/compact-audio/kernels/conv-depthwise.c"
#undef conv

void conv_candidate(const float *restrict x, const float *restrict w,
                    const float *restrict bias, float *restrict y,
                    const int *d);

/* Dispatch only non-overlapping graph tensors through the 1x1 candidate. */
void conv(const float *x, const float *w, const float *bias, float *y,
          const int *d) {
  if (d[6] == 1 && !d[13] && d[4] == 1 && d[5] == 1 && d[7] == 1 && d[8] == 1 &&
      d[9] == 0 && d[10] == 0 && d[11] == d[1] && d[12] == d[2])
    conv_candidate(x, w, bias, y, d);
  else
    conv_reference(x, w, bias, y, d);
}
