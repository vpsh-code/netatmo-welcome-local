#include <stdint.h>
#include <stddef.h>
#include <math.h>
#include <string.h>


static inline float half_to_float_reference(uint16_t h)
{
    uint32_t sign = ((uint32_t)h & 0x8000u) << 16;
    uint32_t exp = (h >> 10) & 31u;
    uint32_t mant = h & 1023u;
    uint32_t u;

    if (exp == 0) {
        if (mant == 0) {
            u = sign;
        } else {
            int e = -14;
            while (!(mant & 1024u)) {
                mant <<= 1;
                --e;
            }
            mant &= 1023u;
            u = sign |
                ((uint32_t)(e + 127) << 23) |
                (mant << 13);
        }
    } else if (exp == 31) {
        u = sign | 0x7f800000u | (mant << 13);
    } else {
        u = sign | ((exp + 112u) << 23) |
            (mant << 13);
    }

    float result;
    memcpy(&result, &u, sizeof(result));
    return result;
}


static float half_table[65536];

__attribute__((constructor))
static void initialize_half_table(void)
{
    for (unsigned i = 0; i < 65536; ++i)
        half_table[i] =
            half_to_float_reference((uint16_t)i);
}

static inline float half_to_float(uint16_t h)
{
    return half_table[h];
}

static float sigmoid(float x)
{
    return 1.0f / (1.0f + expf(-x));
}

/* Packed integers: little-endian bit order.
   Each 64-weight block ends with an FP32 scale.
   FP16 blocks contain 128 bytes and no scale. */


#if defined(__x86_64__) && defined(__GNUC__) && !defined(__APPLE__)
#include <immintrin.h>
static int fast_dot;

__attribute__((constructor))
static void detect_fast_dot(void)
{
    __builtin_cpu_init();
    fast_dot = __builtin_cpu_supports("avx2") && __builtin_cpu_supports("f16c");
}

// Preserve the reference's eight independent sums and final reduction order.
// Each 6-bit group occupies six bytes, including the last group of a row.
__attribute__((target("avx2,f16c")))
static float dot_avx2(const uint8_t *p, const float *x, size_t n,
                      unsigned bits, float sum)
{
    __m256 acc = _mm256_setzero_ps();
    for (size_t block = 0; block < n; block += 64) {
        float scale = 1;
        if (bits != 16)
            memcpy(&scale, p + bits * 8, sizeof scale);
        for (size_t j = 0; j < 64; j += 8, p += bits) {
            __m256 values;
            if (bits == 16) {
                values = _mm256_cvtph_ps(_mm_loadu_si128((const __m128i *)p));
            } else {
                __m256i ints;
                if (bits == 8) {
                    ints = _mm256_cvtepi8_epi32(_mm_loadl_epi64((const __m128i *)p));
                } else {
                    // The last two bytes of this load are within the scale.
                    __m128i bytes = _mm_loadl_epi64((const __m128i *)p);
                    __m128i pairs = _mm_shuffle_epi8(bytes,
                        _mm_setr_epi8(0,1,0,1,1,2,2,3,3,4,3,4,4,5,5,6));
                    __m256i lanes = _mm256_cvtepu16_epi32(pairs);
                    ints = _mm256_srai_epi32(_mm256_sllv_epi32(lanes,
                        _mm256_setr_epi32(26,20,22,24,26,20,22,24)), 26);
                }
                values = _mm256_mul_ps(_mm256_cvtepi32_ps(ints), _mm256_set1_ps(scale));
            }
            acc = _mm256_add_ps(acc, _mm256_mul_ps(values, _mm256_loadu_ps(x + block + j)));
        }
        if (bits != 16) p += 4;
    }
    float lanes[8];
    _mm256_storeu_ps(lanes, acc);
    for (int i = 0; i < 8; ++i) sum += lanes[i];
    return sum;
}
#endif

#if defined(__aarch64__)
#include <arm_neon.h>

// Decode eight values at a time. As in the portable kernel, round scaled
// weights to float before the multiply and keep the eight sums independent.
static float dot_neon(const uint8_t *p, const float *x, size_t n,
                      unsigned bits, float sum)
{
    float acc[8] = {0};
    for (size_t block = 0; block < n; block += 64) {
        float scale = 1;
        if (bits != 16)
            memcpy(&scale, p + bits * 8, sizeof scale);
        for (size_t j = 0; j < 64; j += 8, p += bits) {
            float decoded[8];
            if (bits == 16) {
                float16x8_t h = vreinterpretq_f16_u8(vld1q_u8(p));
                vst1q_f32(decoded, vcvt_f32_f16(vget_low_f16(h)));
                vst1q_f32(decoded + 4, vcvt_f32_f16(vget_high_f16(h)));
            } else {
                int16x8_t q;
                if (bits == 8) {
                    q = vmovl_s8(vreinterpret_s8_u8(vld1_u8(p)));
                } else {
                    // Six bytes per group, followed by at least the scale.
                    const uint8x16_t index = {0,1,0,1,1,2,2,3,3,4,3,4,4,5,5,6};
                    const int16x8_t shifts = {10,4,6,8,10,4,6,8};
                    uint8x8_t bytes = vld1_u8(p);
                    uint8x16_t pairs = vqtbl1q_u8(vcombine_u8(bytes, bytes), index);
                    q = vshrq_n_s16(vshlq_s16(vreinterpretq_s16_u8(pairs), shifts), 10);
                }
                float32x4_t lo = vcvtq_f32_s32(vmovl_s16(vget_low_s16(q)));
                float32x4_t hi = vcvtq_f32_s32(vmovl_high_s16(q));
                vst1q_f32(decoded, vmulq_n_f32(lo, scale));
                vst1q_f32(decoded + 4, vmulq_n_f32(hi, scale));
            }
            for (int k = 0; k < 8; ++k)
                acc[k] += decoded[k] * x[block + j + k];
        }
        if (bits != 16) p += 4;
    }
    for (int k = 0; k < 8; ++k) sum += acc[k];
    return sum;
}
#endif

float packed_dot(
    const uint8_t *weights,
    const float *x,
    size_t n,
    unsigned bits,
    float sum)
{
    if (n > 512 || n % 64)
        return NAN;

#if defined(__x86_64__) && defined(__GNUC__) && !defined(__APPLE__)
    if (fast_dot && (bits == 6 || bits == 8 || bits == 16))
        return dot_avx2(weights, x, n, bits, sum);
#endif
#if defined(__aarch64__)
    if (bits == 6 || bits == 8 || bits == 16)
        return dot_neon(weights, x, n, bits, sum);
#endif
    float decoded[512];

    if (bits == 16) {
        for (size_t i = 0; i < n; ++i) {
            uint16_t h =
                (uint16_t)weights[2*i] |
                ((uint16_t)weights[2*i+1] << 8);
            decoded[i] = half_to_float(h);
        }
    } else {
        if (bits != 4 && bits != 6 && bits != 8)
            return NAN;

        size_t payload = 8 * bits;
        int sign = 1 << (bits-1);

        for (size_t b = 0; b < n/64; ++b) {
            const uint8_t *p =
                weights + b*(payload+4);

            uint32_t sb =
                (uint32_t)p[payload] |
                ((uint32_t)p[payload+1] << 8) |
                ((uint32_t)p[payload+2] << 16) |
                ((uint32_t)p[payload+3] << 24);

            float scale;
            memcpy(&scale, &sb, 4);
            float *d = decoded + b*64;

            if (bits == 4) {
                for (size_t k = 0; k < 32; ++k) {
                    int a = p[k] & 15;
                    int c = p[k] >> 4;
                    d[2*k] = (float)((a^8)-8)*scale;
                    d[2*k+1] = (float)((c^8)-8)*scale;
                }
            } else if (bits == 8) {
                for (size_t k = 0; k < 64; ++k)
                    d[k] = (float)(((int)p[k]^128)-128)*scale;
            } else {
                for (size_t k = 0; k < 16; ++k) {
                    unsigned v =
                        (unsigned)p[3*k] |
                        ((unsigned)p[3*k+1] << 8) |
                        ((unsigned)p[3*k+2] << 16);

                    for (size_t j = 0; j < 4; ++j) {
                        int q = (v >> (6*j)) & 63;
                        d[4*k+j] =
                            (float)((q^sign)-sign)*scale;
                    }
                }
            }
        }
    }

    float acc[8] = {0};

    for (size_t i = 0; i < n; i += 8)
        for (size_t j = 0; j < 8; ++j)
            acc[j] += decoded[i+j]*x[i+j];

    for (size_t j = 0; j < 8; ++j)
        sum += acc[j];

    return sum;
}

static size_t row_bytes(size_t n, unsigned bits)
{
    return bits == 16
        ? n * 2
        : (n / 64) * (8 * bits + 4);
}

static void original_gru_step(
    size_t inputs,
    size_t hidden,
    const float *x,
    const float *prev,
    const uint8_t *w,
    const uint8_t *r,
    const float *bias,
    unsigned wb,
    unsigned rb,
    float *out)
{
    size_t ws = row_bytes(inputs, wb);
    size_t rs = row_bytes(hidden, rb);

    for (size_t j = 0; j < hidden; ++j) {
        float a[3], b[3];

        for (size_t g = 0; g < 3; ++g) {
            size_t row = g * hidden + j;

            a[g] = packed_dot(
                w + row*ws, x, inputs,
                wb, bias[row]);

            b[g] = packed_dot(
                r + row*rs, prev, hidden,
                rb, bias[3*hidden+row]);
        }

        float z = sigmoid(a[0] + b[0]);
        float reset = sigmoid(a[1] + b[1]);

        out[j] = z * prev[j] +
            (1.0f-z) * tanhf(a[2] + reset*b[2]);
    }
}


/* Quantize activations once, in blocks of 64. */

static void quantize_activation(
    const float *x,
    int8_t *q,
    float *scales,
    size_t n)
{
    for (size_t b = 0; b < n/64; ++b) {
        const float *v = x+b*64;
        float maximum = 0.0f;

        for (size_t k = 0; k < 64; ++k)
            maximum = fmaxf(maximum, fabsf(v[k]));

        float scale = maximum/127.0f;

        scales[b] = scale;

        if (scale == 0.0f) {
            memset(q+b*64, 0, 64);
            continue;
        }

        for (size_t k = 0; k < 64; ++k) {
            float z = roundf(v[k]/scale);
            z = fmaxf(-127.0f, fminf(127.0f, z));
            q[b*64+k] = (int8_t)z;
        }
    }
}

/* INT4 x INT8 -> INT32.
   Convert only the block sum back to FP32. */

static float dot_int4_scalar(
    const uint8_t *w,
    const int8_t *x,
    const float *scales,
    size_t n,
    float sum)
{
    for (size_t b = 0; b < n/64; ++b) {
        const uint8_t *p = w+b*36;
        const int8_t *v = x+b*64;

        int32_t acc = 0;

        for (size_t k = 0; k < 32; ++k) {
            unsigned byte = p[k];

            int lo = ((int)(byte&15)^8)-8;
            int hi = ((int)(byte>>4)^8)-8;

            acc += lo*(int)v[2*k];
            acc += hi*(int)v[2*k+1];
        }

        uint32_t sb =
            (uint32_t)p[32] |
            ((uint32_t)p[33]<<8) |
            ((uint32_t)p[34]<<16) |
            ((uint32_t)p[35]<<24);

        float scale;
        memcpy(&scale, &sb, 4);

        sum += (float)acc*(scale*scales[b]);
    }

    return sum;
}


#if defined(__x86_64__) && defined(__GNUC__)
#include <immintrin.h>

__attribute__((target("avx2")))
static int32_t block_dot_avx2(
    const uint8_t *p, const int8_t *x)
{
    __m256i packed = _mm256_loadu_si256(
        (const __m256i *)(const void *)p);

    __m256i mask = _mm256_set1_epi8(15);
    __m256i shift = _mm256_set1_epi8(8);
    __m256i ones = _mm256_set1_epi16(1);

    /* Signed INT4 + 8, represented as unsigned bytes. */

    __m256i lo = _mm256_xor_si256(
        _mm256_and_si256(packed,mask),shift);

    __m256i hi = _mm256_xor_si256(
        _mm256_and_si256(
            _mm256_srli_epi16(packed,4),mask),
        shift);

    __m256i a = _mm256_unpacklo_epi8(lo,hi);
    __m256i b = _mm256_unpackhi_epi8(lo,hi);

    __m256i w0 = _mm256_permute2x128_si256(a,b,0x20);
    __m256i w1 = _mm256_permute2x128_si256(a,b,0x31);

    __m256i x0 = _mm256_loadu_si256(
        (const __m256i *)(const void *)x);

    __m256i x1 = _mm256_loadu_si256(
        (const __m256i *)(const void *)(x+32));

    __m256i d0 = _mm256_madd_epi16(
        _mm256_maddubs_epi16(w0,x0),ones);

    __m256i d1 = _mm256_madd_epi16(
        _mm256_maddubs_epi16(w1,x1),ones);

    __m256i correction = _mm256_madd_epi16(
        _mm256_add_epi16(
            _mm256_maddubs_epi16(shift,x0),
            _mm256_maddubs_epi16(shift,x1)),
        ones);

    __m256i result = _mm256_sub_epi32(
        _mm256_add_epi32(d0,d1),correction);

    int32_t lanes[8];

    _mm256_storeu_si256(
        (__m256i *)(void *)lanes,result);

    int32_t total = 0;

    for (size_t j=0;j<8;++j)
        total += lanes[j];

    return total;
}

static int use_avx2;

#if defined(__APPLE__)
#include <sys/sysctl.h>
__attribute__((constructor))
static void detect_avx2(void)
{
    int value = 0;
    size_t size = sizeof value;
    use_avx2 = sysctlbyname("hw.optional.avx2_0", &value, &size, 0, 0) == 0 && value == 1;
}
#else
__attribute__((constructor))
static void detect_avx2(void)
{
    __builtin_cpu_init();
    use_avx2 = __builtin_cpu_supports("avx2");
}
#endif

__attribute__((target("avx2")))
static float dot_int4_avx2(
    const uint8_t *w,
    const int8_t *x,
    const float *scales,
    size_t n,
    float sum)
{
    for (size_t b=0;b<n/64;++b) {
        const uint8_t *p = w+b*36;

        int32_t acc = block_dot_avx2(p,x+b*64);

        uint32_t sb =
            (uint32_t)p[32] |
            ((uint32_t)p[33]<<8) |
            ((uint32_t)p[34]<<16) |
            ((uint32_t)p[35]<<24);

        float scale;
        memcpy(&scale,&sb,4);

        sum += (float)acc*(scale*scales[b]);
    }

    return sum;
}
#endif

#if defined(__aarch64__)

// Separate even and odd activations, then sign-extend both nibbles.
// A lane accumulates at most four products of magnitude 8 * 127.
static float dot_int4_neon(const uint8_t *w, const int8_t *x,
                           const float *scales, size_t n, float sum)
{
    for (size_t b = 0; b < n / 64; ++b, w += 36, x += 64) {
        int32x4_t acc = vdupq_n_s32(0);
        for (size_t i = 0; i < 32; i += 16) {
            int8x16_t packed = vreinterpretq_s8_u8(vld1q_u8(w + i));
            int8x16_t lo = vshrq_n_s8(vshlq_n_s8(packed, 4), 4);
            int8x16_t hi = vshrq_n_s8(packed, 4);
            int8x16x2_t v = vld2q_s8(x + 2 * i);
            int16x8_t pair = vmull_s8(vget_low_s8(lo), vget_low_s8(v.val[0]));
            pair = vmlal_high_s8(pair, lo, v.val[0]);
            pair = vmlal_s8(pair, vget_low_s8(hi), vget_low_s8(v.val[1]));
            pair = vmlal_high_s8(pair, hi, v.val[1]);
            acc = vpadalq_s16(acc, pair);
        }
        float scale;
        memcpy(&scale, w + 32, sizeof scale);
        sum += (float)vaddvq_s32(acc) * (scale * scales[b]);
    }
    return sum;
}
#endif

static float dot_int4(
    const uint8_t *w,
    const int8_t *x,
    const float *scales,
    size_t n,
    float sum)
{
#if defined(__x86_64__) && defined(__GNUC__)
    if (use_avx2)
        return dot_int4_avx2(w,x,scales,n,sum);
#endif

#if defined(__aarch64__)
    return dot_int4_neon(w,x,scales,n,sum);
#else
    return dot_int4_scalar(w,x,scales,n,sum);
#endif
}

/* Test interfaces; excluded from release build. */

#ifdef SIMD_TEST
float test_scalar(
    const uint8_t *w,const int8_t *x,
    const float *s,size_t n,float bias)
{
    return dot_int4_scalar(w,x,s,n,bias);
}

float test_simd(
    const uint8_t *w,const int8_t *x,
    const float *s,size_t n,float bias)
{
    return dot_int4(w,x,s,n,bias);
}

int test_avx2_enabled(void)
{
#if defined(__x86_64__) && defined(__GNUC__)
    return !!use_avx2;
#else
    return 0;
#endif
}
#endif

void packed_gru_step(
    size_t inputs,
    size_t hidden,
    const float *x,
    const float *prev,
    const uint8_t *w,
    const uint8_t *r,
    const float *bias,
    unsigned wb,
    unsigned rb,
    float *out)
{
    /* Only the four exclusively INT4 GRUs change. */

    if (wb != 4 || rb != 4 ||
        inputs > 512 || hidden > 512 ||
        inputs % 64 || hidden % 64) {

        original_gru_step(
            inputs, hidden, x, prev,
            w, r, bias, wb, rb, out
        );

        return;
    }

    int8_t qx[512], qprev[512];
    float sx[8], sp[8];

    quantize_activation(x, qx, sx, inputs);
    quantize_activation(prev, qprev, sp, hidden);

    size_t ws = row_bytes(inputs, 4);
    size_t rs = row_bytes(hidden, 4);

    for (size_t j = 0; j < hidden; ++j) {
        float a[3], b[3];

        for (size_t g = 0; g < 3; ++g) {
            size_t row = g*hidden+j;

            a[g] = dot_int4(
                w+row*ws, qx, sx,
                inputs, bias[row]
            );

            b[g] = dot_int4(
                r+row*rs, qprev, sp,
                hidden, bias[3*hidden+row]
            );
        }

        float z = sigmoid(a[0]+b[0]);
        float reset = sigmoid(a[1]+b[1]);

        out[j] = z*prev[j] +
            (1.0f-z)*tanhf(a[2]+reset*b[2]);
    }
}
