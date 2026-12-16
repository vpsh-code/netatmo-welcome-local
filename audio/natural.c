/* Welcome Local "Natural" camera self-noise engine (LADSPA, 16 kHz mono, libc, libm, pthread).
 *
 * Goal: remove the camera's own electronic interference and leave every sound of the room alone.
 * Nothing about any camera is built in. Each camera learns its own fingerprint from its own audio.
 *
 * Live path (audio thread, preallocated, never waits):
 *   subsonic high-pass (2nd order) -> tracked narrow cuts at learned tones -> 256-point STFT
 *   (sqrt-Hann, hop 64, 16 ms delay) -> causal Wiener gain from the learned noise PSD
 *   (Ps = max(0.003 Pn, smooth|X|^2 - 1.35 Pn), G = Ps / (Ps + Pn)), bounded by a floor,
 *   weighted by confidence, smoothed over time and frequency -> overlap-add.
 *   There is no gate: the gain never goes below the floor, and audio is never dropped or muted.
 *
 * Learner (own thread; the audio thread only hands it samples through a lock-free ring):
 *   - keeps only quiet, clean, non-transient frames; discards digital silence, clipping, bursts
 *   - per-epoch (10 s) robust noise PSD: mean over accepted frames of min(P, 8 x median)
 *   - three timescales, alpha = exp(-dt/tau): fast (20 s), slow (12 h), historical (14 d);
 *     persistent layers are updated only from quiet epochs with evidence that the sound is
 *     electronic (narrow tones that stay, 10-45 Hz amplitude modulation found by complex
 *     demodulation at arbitrary frequency, agreement with the established profile), never
 *     merely because it persists. Quiet night observations (local 01:00-04:00) weigh more.
 *   - confidence, variance, outlier rejection, change detection and revalidation
 *   - versioned, CRC-checked per-camera fingerprint written atomically; no audio is stored.
 *
 * Controls: camera id (24-bit integer from a stable device id; 0 = do not persist),
 * mode (0 natural, 1 removed noise only, 2 bypass), maximum attenuation (dB), subsonic cutoff (Hz). */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <float.h>
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#include "ladspa.h"

/* log10f got a new symbol version in glibc 2.43; logf has not, so the plugin loads on older images. */
#define LOG10F(x) (logf(x) * 0.43429448190325176f)
#define FS 16000.0
#define NFFT 256
#define HOP 64
#define BINS 129
#define LNFFT 1024
#define LBINS 513
#define LHOP 128               /* learner frame hop (same window as the live path) */
#define EPOCH_FRAMES 1250      /* 10 s of learner frames */
#define NLINES 6
#define NBANDS 8
#define RING 16384
#define DAYS 7
#define PROFILE_VERSION 1
#define MAGIC 0x504e4c57u      /* "WLNP" */
#define TAU_FAST 20.0
#define TAU_SLOW (12.0 * 3600)
#define TAU_HIST (14.0 * 86400)
#define GATE_BIAS 1.0f
#define MIN_LINE_HZ 1000.0f    /* hum and ventilation harmonics belong to the room: never tonal-cut */
#define MAX_LINE_HZ 7800.0f

/* ---------------------------------------------------------------- persistent fingerprint */
typedef struct { float f, exc, presence; uint32_t seen, age; } Line;
typedef struct {
    uint32_t day;               /* local day number */
    uint32_t accepted, rejected, night_accepted;
    float level_db, conf_end;
} Day;
typedef struct { double t; float conf, accepted_s, supp_db, level_db; uint32_t n_acc, n_rej; } Hist;
#define HIST 96
typedef struct {
    uint32_t magic, version, size, cam;
    double created, updated;
    float fast[BINS], slow[BINS], hist[BINS], var_db2[BINS];
    float level_floor_db, slow_level_db, hist_level_db;
    float conf, ev_avg, mod_hz, mod_strength;
    double fast_t, slow_t, hist_t;       /* unix time of last update of each layer */
    double slow_first_t, accepted_s, slow_s;
    uint32_t n_acc, n_rej, n_night, n_slow, n_hist;
    uint32_t rej_run, change_state;
    float rej_obs[NBANDS];
    uint32_t changes;
    Line lines[NLINES];
    Day days[DAYS];
    Hist history[HIST];      /* one entry per 15 min: how learning is improving */
    uint32_t hist_n;
    uint32_t reset_count, restored_count;
    uint64_t samples_seen, samples_used, samples_rejected;
    double last_checkpoint;
    uint32_t reserved[8];
    uint32_t crc;
} Profile;

static uint32_t crc_table[256];
static void crc_init(void) {
    for (uint32_t i = 0; i < 256; i++) {
        uint32_t c = i;
        for (int k = 0; k < 8; k++) c = c & 1 ? 0xedb88320u ^ (c >> 1) : c >> 1;
        crc_table[i] = c;
    }
}
static uint32_t crc32b(const void *p, size_t n) {
    const unsigned char *b = p;
    uint32_t c = 0xffffffffu;
    while (n--) c = crc_table[(c ^ *b++) & 0xff] ^ (c >> 8);
    return c ^ 0xffffffffu;
}

/* ---------------------------------------------------------------- shared tables */
static float W[NFFT], TW_RE[LNFFT / 2], TW_IM[LNFFT / 2], LW[LNFFT];
static pthread_once_t tables_once = PTHREAD_ONCE_INIT;
static void tables_init(void) {
    const double pi = 3.14159265358979323846;
    crc_init();
    for (int i = 0; i < NFFT; i++) W[i] = (float)sqrt(0.5 - 0.5 * cos(2 * pi * i / NFFT));
    for (int i = 0; i < LNFFT; i++) LW[i] = (float)(0.5 - 0.5 * cos(2 * pi * i / LNFFT));
    for (int i = 0; i < LNFFT / 2; i++) {
        TW_RE[i] = (float)cos(-2 * pi * i / LNFFT);
        TW_IM[i] = (float)sin(-2 * pi * i / LNFFT);
    }
}
static void fft(float *re, float *im, int n, int inverse) {
    const int step = LNFFT / n;
    for (int i = 1, j = 0; i < n; i++) {
        int bit = n >> 1;
        for (; j & bit; bit >>= 1) j ^= bit;
        j ^= bit;
        if (i < j) {
            float t = re[i]; re[i] = re[j]; re[j] = t;
            t = im[i]; im[i] = im[j]; im[j] = t;
        }
    }
    for (int len = 2; len <= n; len <<= 1)
        for (int i = 0; i < n; i += len)
            for (int k = 0; k < len / 2; k++) {
                float wr = TW_RE[k * (n / len) * step];
                float wi = inverse ? -TW_IM[k * (n / len) * step] : TW_IM[k * (n / len) * step];
                int a = i + k, b = a + len / 2;
                float tr = re[b] * wr - im[b] * wi, ti = re[b] * wi + im[b] * wr;
                re[b] = re[a] - tr; im[b] = im[a] - ti;
                re[a] += tr; im[a] += ti;
            }
}

/* Tunables. Defaults are the shipped values; natural_test_tune exists for the validation harness only. */
/* 0 noise over-estimate, 1 decision-directed weight, 2 attack, 3 release, 4 tone cuts on, 5 -, 6 decision-directed,
 * 7 spectral floor, 8 tone cut depth per dB of line excess, 9 tone cut maximum depth (dB), 10 tone cut Q */
static float TU[15] = {2.0f, 0.93f, 0.5f, 0.15f, 1.0f, 1.0f, 1.0f, 0.003f, 1.5f, 24.0f, 25.0f, 3500.0f, 1.0f, 6.0f, 1.0f};
void natural_test_tune(int i, float v) { if (i >= 0 && i < 15) TU[i] = v; }

/* ---------------------------------------------------------------- published parameters */
typedef struct {
    float pn[BINS];     /* noise PSD the Wiener filter uses (sample-variance units per bin) */
    float cb[BINS];     /* suppression confidence per bin, 0..1 */
    float lf[NLINES], ld[NLINES]; /* tone frequency (Hz) and cut depth (dB, positive) */
    int nlines;
    float conf;
    float mod_hz;       /* confirmed modulation of the high-band hiss (Hz), 0 = none */
    float supp_db[NBANDS]; /* estimated suppression of camera-like noise per band; an estimate, not ground truth */
} Params;

/* ---------------------------------------------------------------- instance */
typedef struct { double b0, b1, b2, a1, a2, z1, z2; } Biquad;
static double bq(Biquad *q, double x) {
    double y = q->b0 * x + q->z1;
    q->z1 = q->b1 * x - q->a1 * y + q->z2;
    q->z2 = q->b2 * x - q->a2 * y;
    return y;
}
static void bq_hp(Biquad *q, double fc) {
    double w = 2 * 3.14159265358979323846 * fc / FS, c = cos(w), s = sin(w), a = s / (2 * 0.70710678), a0 = 1 + a;
    q->b0 = (1 + c) / 2 / a0; q->b1 = -(1 + c) / a0; q->b2 = (1 + c) / 2 / a0;
    q->a1 = -2 * c / a0; q->a2 = (1 - a) / a0;
}
static void bq_peak(Biquad *q, double f0, double depth_db, double q_factor) {
    double A = pow(10, -depth_db / 40), w = 2 * 3.14159265358979323846 * f0 / FS;
    double c = cos(w), a = sin(w) / (2 * q_factor), a0 = 1 + a / A;
    q->b0 = (1 + a * A) / a0; q->b1 = -2 * c / a0; q->b2 = (1 - a * A) / a0;
    q->a1 = -2 * c / a0; q->a2 = (1 - a / A) / a0;
}

typedef struct Natural Natural;
struct Natural {
    /* ports */
    LADSPA_Data *port[6];
    /* live DSP */
    float hist_x[NFFT];      /* filtered input history, circular */
    float dl[NFFT];          /* raw delayed input for removed-noise mode */
    float ola[NFFT];
    float out_blk[HOP];
    float ssm[BINS], clean[BINS], gs[BINS], band_gain_db[NBANDS];
    double th_phi;                  /* throb canceller: phase of the confirmed modulation, */
    float th_re, th_im, th_ebar;    /* its running demodulation and mean level of the 3 to 7.5 kHz energy */
    int pos, fill;
    Biquad hp, notch[NLINES];
    double hp_fc;
    unsigned params_seen;
    int nlines_active;
    float lf_cur[NLINES], ld_cur[NLINES];
    /* params double buffer */
    Params slot[2];
    _Atomic int cur;
    _Atomic unsigned version;
    /* ring to learner */
    float ring[RING];
    _Atomic uint32_t rhead, rtail;
    _Atomic uint64_t dropped_samples;
    /* telemetry */
    _Atomic uint64_t run_ns, wall_samples, overruns, frames;
    _Atomic uint64_t learner_ns;
    /* learner */
    pthread_t thread;
    int thread_started, sync_mode;
    _Atomic int stop;
    Profile *P;
    int holder, lock_fd, persist_ok;
    char dir[256], path[300], lockpath[300], statpath[300], cmdpath[300];
    double last_ck, last_stat, last_follow_check, last_lock_try, loaded_mtime;
    int dirty;
    /* learner working state */
    float lbuf[NFFT];
    int lfill;
    float lring[LNFFT];
    int lrfill, lr_ok_frames;
    float acc[BINS], med[BINS], fastlast[BINS];
    int nacc, nsil, nclip, ntrans, nfr, med_init;
    float q_lo, q_hi, e_prev;
    int q_init, trans_hold;
    float env[EPOCH_FRAMES];
    float lacc[LBINS];
    int lacc_n;
    double epoch_t0;
    double epoch_start_clock;
    int have_epoch_clock;
    double last_epoch_t;
    float maxatt;
    float level_floor_db;
    int level_floor_init;
    double boot_t;
    uint64_t learner_calls;
    float last_obs_level_db;
    int last_reject_reason;  /* 0 none, 1 quiet, 2 invalid, 3 outlier, 4 level */
    float ev_last, band_obs_db[NBANDS];
    pthread_mutex_t mu;      /* guards P between the learner thread and status/commands; never taken by run() */
};

static double (*test_clock)(void) = NULL;
static double g_test_now = 0;
static int g_test_sync = 0;
static double test_clock_fn(void) { return g_test_now; }
void natural_test_set_time(double t) { g_test_now = t; test_clock = test_clock_fn; }
void natural_test_set_sync(int s) { g_test_sync = s; }
static double now_s(void) {
    if (test_clock) return test_clock();
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    return ts.tv_sec + ts.tv_nsec * 1e-9;
}
static uint64_t mono_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + ts.tv_nsec;
}
static uint64_t thread_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_THREAD_CPUTIME_ID, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + ts.tv_nsec;
}
static int local_hour(double t, uint32_t *day) {
    time_t tt = (time_t)t;
    struct tm tm;
    localtime_r(&tt, &tm);
    if (day) *day = (uint32_t)((tt + tm.tm_gmtoff) / 86400);
    return tm.tm_hour;
}
static double band_lo[NBANDS + 1] = {0, 125, 250, 500, 1000, 2000, 3500, 5500, 8000};
static int band_of_bin(int k) {
    double f = k * FS / NFFT;
    for (int b = 0; b < NBANDS; b++) if (f < band_lo[b + 1]) return b;
    return NBANDS - 1;
}

/* ---------------------------------------------------------------- profile persistence */
static void profile_fresh(Natural *s, uint32_t cam) {
    memset(s->P, 0, sizeof *s->P);
    s->P->magic = MAGIC; s->P->version = PROFILE_VERSION; s->P->size = sizeof(Profile);
    s->P->cam = cam; s->P->created = now_s();
    s->P->level_floor_db = 0;
}
static int profile_valid(const Profile *p, uint32_t cam) {
    if (p->magic != MAGIC || p->version != PROFILE_VERSION || p->size != sizeof(Profile) || p->cam != cam) return 0;
    if (crc32b(p, offsetof(Profile, crc)) != p->crc) return 0;
    for (int k = 0; k < BINS; k++) {
        if (!isfinite(p->fast[k]) || !isfinite(p->slow[k]) || !isfinite(p->hist[k]) || !isfinite(p->var_db2[k])) return 0;
        if (p->slow[k] < 0 || p->slow[k] > 1e3f || p->hist[k] < 0 || p->hist[k] > 1e3f || p->fast[k] < 0 || p->fast[k] > 1e3f) return 0;
    }
    return isfinite(p->conf) && p->conf >= 0 && p->conf <= 1;
}
static int profile_read(const char *path, Profile *out, uint32_t cam, double *mtime) {
    FILE *f = fopen(path, "rb");
    if (!f) return -1;
    struct stat st;
    if (fstat(fileno(f), &st) == 0 && mtime) *mtime = st.st_mtime + st.st_mtim.tv_nsec * 1e-9;
    int ok = fread(out, 1, sizeof *out, f) == sizeof *out && fgetc(f) == EOF && profile_valid(out, cam);
    fclose(f);
    return ok ? 0 : -2;
}
static int profile_write(Natural *s) {
    if (!s->persist_ok) return -1;
    char tmp[320];
    snprintf(tmp, sizeof tmp, "%s.tmp", s->path);
    s->P->updated = now_s();
    s->P->crc = crc32b(s->P, offsetof(Profile, crc));
    int fd = open(tmp, O_WRONLY | O_CREAT | O_TRUNC, 0600);
    if (fd < 0) return -1;
    ssize_t w = write(fd, s->P, sizeof(Profile));
    int ok = w == (ssize_t)sizeof(Profile) && fsync(fd) == 0;
    close(fd);
    if (ok) ok = rename(tmp, s->path) == 0;
    if (!ok) unlink(tmp);
    return ok ? 0 : -1;
}
static void profile_copy_file(const char *from, const char *to) {
    FILE *a = fopen(from, "rb");
    if (!a) return;
    char tmp[320];
    snprintf(tmp, sizeof tmp, "%s.tmp", to);
    FILE *b = fopen(tmp, "wb");
    if (b) {
        char buf[4096];
        size_t n;
        while ((n = fread(buf, 1, sizeof buf, a)) > 0) fwrite(buf, 1, n, b);
        fflush(b); fsync(fileno(b)); fclose(b);
        rename(tmp, to);
    }
    fclose(a);
}

/* ---------------------------------------------------------------- publish parameters to the audio thread */
static float level_db_of(const float *p) {
    double m = 0;
    for (int k = 1; k < BINS; k++) m += p[k];
    return (float)(10 * log10(m / (BINS - 1) + 1e-20));
}
static void publish(Natural *s) {
    Profile *P = s->P;
    int nxt = 1 - atomic_load_explicit(&s->cur, memory_order_acquire);
    Params *q = &s->slot[nxt];
    int have_slow = P->n_slow > 0, have_fast = P->fast_t > 0;
    double wh = P->n_hist > 0 ? fmin(0.7, (P->hist_t - P->slow_first_t + 1) / (3 * 86400.0)) : 0;
    if (wh < 0) wh = 0;
    for (int k = 0; k < BINS; k++) {
        float base = have_slow ? (float)((1 - wh) * P->slow[k] + wh * P->hist[k]) : (have_fast ? P->fast[k] : 0);
        float use = base;
        if (have_slow && have_fast && base > 0) {
            float lo = base * 0.35f, hi = base * 1.4f, f = P->fast[k];
            use = f < lo ? lo : (f > hi ? hi : f);
        }
        q->pn[k] = use;
        float stab = expf(-P->var_db2[k] / (2 * 4.0f * 4.0f));
        q->cb[k] = P->conf * (have_slow ? stab : 0.7f * stab);
    }
    int n = 0;
    for (int i = 0; i < NLINES; i++) {
        Line *L = &P->lines[i];
        if (L->age >= 5 && L->presence >= 0.6f && L->f >= MIN_LINE_HZ && L->f <= MAX_LINE_HZ) {
            q->lf[n] = L->f;
            q->ld[n] = (L->f < TU[11] ? fminf(12.0f, 0.8f * L->exc) : fminf(TU[9], TU[8] * L->exc)) * P->conf;
            n++;
        }
    }
    q->nlines = n;
    q->conf = P->conf;
    q->mod_hz = (P->conf > 0.4f && P->mod_hz >= 12 && P->mod_hz <= 40 && P->mod_strength > 0.03f) ? P->mod_hz : 0;
    {   /* estimated suppression of camera-like noise per band (noise-only input): an estimate */
        float fl = powf(10.0f, -s->maxatt / 20.0f);
        for (int b = 0; b < NBANDS; b++) {
            double m = 0; int c = 0;
            for (int k = 1; k < BINS; k++) if (band_of_bin(k) == b) {
                float g = expf(q->cb[k] * logf(0.003f));
                m += g < fl ? fl : g; c++;
            }
            q->supp_db[b] = (float)(-20 * log10(m / (c ? c : 1) + 1e-9));
        }
    }
    atomic_store_explicit(&s->cur, nxt, memory_order_release);
    atomic_fetch_add(&s->version, 1);
}

/* ---------------------------------------------------------------- learner */
static void quantile_track(float *q, float v, float p, float step) {
    *q += (v > *q ? p : -(1 - p)) * step;
}

static int detect_lines(const float *pl, Line *found_f, float *found_exc, int max) {
    /* pl: long-resolution average power, LBINS bins. A line is a local maximum 6 dB above the
     * median of its surroundings. */
    int n = 0;
    for (int k = (int)(MIN_LINE_HZ * LNFFT / FS); k < (int)(MAX_LINE_HZ * LNFFT / FS); k++) {
        if (!(pl[k] > pl[k - 1] && pl[k] >= pl[k + 1])) continue;
        float tmp[24];
        int m = 0;
        for (int j = -14; j <= 14; j++) {
            if (j >= -3 && j <= 3) continue;
            if (k + j < 1 || k + j >= LBINS) continue;
            tmp[m++] = pl[k + j];
            if (m == 24) break;
        }
        for (int a = 1; a < m; a++) { float v = tmp[a]; int b = a - 1; while (b >= 0 && tmp[b] > v) { tmp[b + 1] = tmp[b]; b--; } tmp[b + 1] = v; }
        float floor_p = tmp[m / 2] + 1e-20f;
        float exc_db = 10 * LOG10F(pl[k] / floor_p);
        if (exc_db < 6.0f) continue;
        /* parabolic interpolation in the log domain */
        float a = logf(pl[k - 1] + 1e-20f), b = logf(pl[k] + 1e-20f), c = logf(pl[k + 1] + 1e-20f);
        float d = (a - 2 * b + c);
        float off = d != 0 ? 0.5f * (a - c) / d : 0;
        if (off > 0.5f) off = 0.5f;
        if (off < -0.5f) off = -0.5f;
        float f = (k + off) * (float)(FS / LNFFT);
        if (n < max) { found_f[n].f = f; found_exc[n] = exc_db; n++; }
        else {
            int worst = 0;
            for (int i = 1; i < n; i++) if (found_exc[i] < found_exc[worst]) worst = i;
            if (exc_db > found_exc[worst]) { found_f[worst].f = f; found_exc[worst] = exc_db; }
        }
    }
    return n;
}

/* 24 Hz-type modulation by complex demodulation of the high-band envelope at arbitrary frequency */
static void demod(const float *env, int n, float *peak_hz, float *strength, float *prominence) {
    double mean = 0;
    for (int i = 0; i < n; i++) mean += env[i];
    mean /= n;
    if (mean <= 1e-20) { *peak_hz = 0; *strength = 0; *prominence = 0; return; }
    double fr = FS / LHOP;  /* envelope sample rate: 125 Hz */
    float mags[80];
    int nf = 0;
    double best = 0, bestf = 0;
    for (double f = 8.0; f <= 47.5; f += 0.5, nf++) {
        double re = 0, im = 0, w = 2 * 3.14159265358979323846 * f / fr;
        for (int i = 0; i < n; i++) {
            double v = (env[i] - mean) * (0.5 - 0.5 * cos(2 * 3.14159265358979323846 * i / (n - 1)));
            re += v * cos(w * i); im -= v * sin(w * i);
        }
        double m = 2 * sqrt(re * re + im * im) / (n * 0.5) / mean;
        mags[nf] = (float)m;
        if (m > best) { best = m; bestf = f; }
    }
    float tmp[80];
    memcpy(tmp, mags, nf * sizeof(float));
    for (int a = 1; a < nf; a++) { float v = tmp[a]; int b = a - 1; while (b >= 0 && tmp[b] > v) { tmp[b + 1] = tmp[b]; b--; } tmp[b + 1] = v; }
    float med = tmp[nf / 2] + 1e-9f;
    *peak_hz = (float)bestf; *strength = (float)best; *prominence = (float)(best / med);
}

static void epoch_end(Natural *s, double t) {
    Profile *P = s->P;
    int nfr = s->nfr ? s->nfr : 1;
    float sil_frac = (float)s->nsil / nfr, clip_frac = (float)s->nclip / nfr, tr_frac = (float)s->ntrans / nfr;
    int reason = 0;
    float obs[BINS];
    if (s->nacc < 150) reason = 1;                                  /* too little quiet audio */
    else if (sil_frac > 0.3f || clip_frac > 0.01f || tr_frac > 0.3f) reason = 2; /* invalid */
    float dt = (float)(t - (P->fast_t > 0 ? P->fast_t : t - 10));
    if (dt < 1) dt = 10;
    if (!reason) {
        for (int k = 0; k < BINS; k++) obs[k] = s->acc[k] / s->nacc * GATE_BIAS;
        s->last_obs_level_db = level_db_of(obs);
        for (int b = 0; b < NBANDS; b++) {
            double m = 0; int c = 0;
            for (int k = 1; k < BINS; k++) if (band_of_bin(k) == b) { m += obs[k]; c++; }
            s->band_obs_db[b] = (float)(10 * log10(m / (c ? c : 1) + 1e-20));
        }
        /* fast layer: always follows valid quiet observations */
        double af = exp(-dt / TAU_FAST);
        for (int k = 0; k < BINS; k++) P->fast[k] = P->fast_t > 0 ? (float)(P->fast[k] + (1 - af) * (obs[k] - P->fast[k])) : obs[k];
        P->fast_t = t;
        /* evidence */
        float mod_hz, mod_str, mod_prom;
        demod(s->env, EPOCH_FRAMES < s->nfr ? EPOCH_FRAMES : s->nfr, &mod_hz, &mod_str, &mod_prom);
        float ev_mod = (mod_hz >= 12 && mod_hz <= 40) ? fminf(1, fmaxf(0, (mod_prom - 2.5f) / 5.0f)) * fminf(1, mod_str / 0.02f) : 0;
        if (ev_mod > 0) { P->mod_hz = 0.9f * (P->mod_hz > 0 ? P->mod_hz : mod_hz) + 0.1f * mod_hz; P->mod_strength = 0.9f * P->mod_strength + 0.1f * mod_str; }
        /* tones from the long-resolution spectrum */
        float ev_tone = 0;
        if (s->lacc_n > 8) {
            float pl[LBINS];
            for (int k = 0; k < LBINS; k++) pl[k] = s->lacc[k] / s->lacc_n;
            Line fl[NLINES + 2]; float fe[NLINES + 2];
            int nf = detect_lines(pl, fl, fe, NLINES);
            int matched[NLINES] = {0};
            for (int j = 0; j < nf; j++) {
                int hit = -1;
                for (int i = 0; i < NLINES; i++) if (P->lines[i].age && fabsf(P->lines[i].f - fl[j].f) < 45.0f) { hit = i; break; }
                if (hit < 0) {
                    int slot = -1;
                    for (int i = 0; i < NLINES; i++) if (!P->lines[i].age) { slot = i; break; }
                    if (slot < 0) { slot = 0; for (int i = 1; i < NLINES; i++) if (P->lines[i].presence < P->lines[slot].presence) slot = i; if (P->lines[slot].presence > 0.5f) continue; }
                    P->lines[slot].f = fl[j].f; P->lines[slot].exc = fe[j]; P->lines[slot].presence = 0.3f; P->lines[slot].seen = 1; P->lines[slot].age = 1;
                    matched[slot] = 1;
                } else {
                    Line *L = &P->lines[hit];
                    L->f = 0.8f * L->f + 0.2f * fl[j].f;                /* drift tracking */
                    L->exc = 0.8f * L->exc + 0.2f * fe[j];
                    L->presence = 0.9f * L->presence + 0.1f; L->seen++; L->age++;
                    matched[hit] = 1;
                }
            }
            for (int i = 0; i < NLINES; i++) if (P->lines[i].age && !matched[i]) {
                P->lines[i].presence *= 0.9f; P->lines[i].age++;
                if (P->lines[i].presence < 0.08f) memset(&P->lines[i], 0, sizeof(Line));
            }
            for (int i = 0; i < NLINES; i++)
                if (P->lines[i].age >= 5 && P->lines[i].presence >= 0.6f) { ev_tone = 1; break; }
        }
        /* agreement with the established profile */
        float sim = 0;
        if (P->n_slow >= 12) {
            double d2 = 0; int c = 0;
            for (int k = 2; k < BINS; k++) {
                float r = 10 * LOG10F((obs[k] + 1e-20f) / (P->slow[k] + 1e-20f));
                d2 += r * r; c++;
            }
            sim = expf(-(float)sqrt(d2 / c) / 4.0f);
        }
        float ev = fminf(1, 0.45f * ev_mod + 0.4f * ev_tone + 0.45f * sim);
        s->ev_last = ev;
        float lvl = s->last_obs_level_db;
        if (!s->level_floor_init) { P->level_floor_db = lvl; s->level_floor_init = 1; }
        if (!(P->level_floor_db < 100)) P->level_floor_db = lvl;
        if (lvl < P->level_floor_db) P->level_floor_db = lvl; else P->level_floor_db += 0.005f;
        int quiet_ok = lvl <= P->level_floor_db + 2.0f;
        /* outlier test against the established profile */
        int outlier = 0;
        if (P->n_slow >= 12) {
            int off = 0;
            for (int b = 0; b < NBANDS; b++) {
                double m = 0; int c = 0;
                for (int k = 1; k < BINS; k++) if (band_of_bin(k) == b) { m += P->slow[k]; c++; }
                float sd = (float)(10 * log10(m / (c ? c : 1) + 1e-20));
                if (fabsf(s->band_obs_db[b] - sd) > 4.0f) off++;
            }
            outlier = off >= 2;
        }
        uint32_t day; int hour = local_hour(t, &day);
        int night = hour >= 1 && hour < 4;
        Day *D = &P->days[day % DAYS];
        if (D->day != day) { memset(D, 0, sizeof *D); D->day = day; }
        if (!quiet_ok) reason = 4;
        else if (outlier) reason = 3;
        if (reason == 3) {
            /* consistent departure from the profile: remember it, revalidate if it persists */
            float dist = 0;
            for (int b = 0; b < NBANDS; b++) { float d = s->band_obs_db[b] - P->rej_obs[b]; dist += d * d; }
            dist = sqrtf(dist / NBANDS);
            if (P->rej_run > 0 && dist < 3.0f) P->rej_run++; else P->rej_run = 1;
            memcpy(P->rej_obs, s->band_obs_db, sizeof P->rej_obs);
            if (P->rej_run == 18) { P->change_state = 1; P->changes++; P->conf *= 0.6f; }
            if (P->rej_run == 180 && ev >= 0.4f) {
                /* the new state is stable and still shows electronic evidence: adopt it */
                memcpy(P->slow, obs, sizeof P->slow);
                P->slow_t = t; P->slow_first_t = t; P->n_slow = 1; P->slow_s = 0; P->change_state = 2;
            }
        } else if (!reason) {
            P->rej_run = 0;
            if (P->change_state == 1) P->change_state = 0;
            float tod = night ? 1.5f : 1.0f;
            float w = fminf(1.0f, fminf(1.0f, s->nacc / 400.0f) * (1 - tr_frac) * tod * (0.35f + 0.65f * ev));
            if (P->n_slow == 0) {
                memcpy(P->slow, obs, sizeof P->slow);
                P->slow_first_t = t; P->slow_t = t; P->n_slow = 1;
                for (int k = 0; k < BINS; k++) P->var_db2[k] = 4.0f;
            } else {
                double age = t - P->slow_first_t;
                double tau = fmin(TAU_SLOW, fmax(60.0, 0.7 * age));
                double a = exp(-(t - P->slow_t) / tau);
                for (int k = 0; k < BINS; k++) {
                    float d = 10 * LOG10F((obs[k] + 1e-20f) / (P->slow[k] + 1e-20f));
                    P->var_db2[k] += 0.05f * w * (d * d - P->var_db2[k]);
                    P->slow[k] = (float)(P->slow[k] + w * (1 - a) * (obs[k] - P->slow[k]));
                }
                P->slow_t = t; P->n_slow++;
            }
            P->slow_s += 10.0;
            P->slow_level_db = level_db_of(P->slow);
            if (P->hist_t == 0 && P->slow_s >= 1800) { memcpy(P->hist, P->slow, sizeof P->hist); P->hist_t = t; P->n_hist = 1; P->hist_level_db = P->slow_level_db; }
            else if (P->hist_t > 0) {
                double a = exp(-(t - P->hist_t) / TAU_HIST);
                float wh = fminf(1, P->slow_s / 21600.0f);
                for (int k = 0; k < BINS; k++) P->hist[k] = (float)(P->hist[k] + wh * (1 - a) * (P->slow[k] - P->hist[k]));
                P->hist_t = t; P->n_hist++; P->hist_level_db = level_db_of(P->hist);
            }
            P->accepted_s += 10.0;
            P->ev_avg = P->n_acc ? 0.95f * P->ev_avg + 0.05f * ev : ev;
            P->n_acc++;
            if (night) { P->n_night++; D->night_accepted++; }
            D->accepted++;
            float time_f = 1 - expf(-(float)P->slow_s / 300.0f);
            float c = time_f * (0.35f + 0.65f * P->ev_avg) * expf(-0.0f);
            if (P->change_state) c *= 0.8f;
            P->conf = fminf(0.95f, c);
            D->conf_end = P->conf; D->level_db = P->slow_level_db;
        }
        if (reason && reason != 3) { P->n_rej++; D->rejected++; }
        else if (reason == 3) { P->n_rej++; D->rejected++; }
    } else {
        P->n_rej++;
        uint32_t day; local_hour(t, &day);
        Day *D = &P->days[day % DAYS];
        if (D->day != day) { memset(D, 0, sizeof *D); D->day = day; }
        D->rejected++;
    }
    P->samples_seen += (uint64_t)s->nfr * LHOP;
    if (!reason) P->samples_used += (uint64_t)s->nacc * LHOP; else P->samples_rejected += (uint64_t)s->nfr * LHOP;
    s->last_reject_reason = reason;
    s->dirty = 1;
    publish(s);
    /* reset epoch */
    memset(s->acc, 0, sizeof s->acc);
    memset(s->lacc, 0, sizeof s->lacc);
    s->nacc = s->nsil = s->nclip = s->ntrans = s->nfr = s->lacc_n = 0;
}

static void learner_frame(Natural *s, const float *x, double t) {
    float re[NFFT], im[NFFT] = {0}, P[BINS];
    double e = 0;
    float mx = 0;
    for (int i = 0; i < NFFT; i++) { e += (double)x[i] * x[i]; if (fabsf(x[i]) > mx) mx = fabsf(x[i]); re[i] = x[i] * W[i]; }
    e /= NFFT;
    int dsil = e < 1e-12, clip = mx >= 0.98f;
    fft(re, im, NFFT, 0);
    for (int k = 0; k < BINS; k++) P[k] = (re[k] * re[k] + im[k] * im[k]) / 128.0f;
    float le = (float)(10 * log10(e + 1e-20));
    int accept = 0;
    if (dsil) s->nsil++;
    else {
        if (clip) s->nclip++;
        if (!s->q_init) { s->q_lo = le; s->e_prev = le; s->q_init = 1; }
        quantile_track(&s->q_lo, le, 0.35f, 0.02f);
        if (le - s->e_prev > 6.0f) s->trans_hold = 6;
        s->e_prev = 0.7f * s->e_prev + 0.3f * le;
        if (s->trans_hold > 0) { s->trans_hold--; s->ntrans++; }
        else if (!clip && le <= s->q_lo + 1.5f) accept = 1;
    }
    if (accept) {
        if (!s->med_init) { memcpy(s->med, P, sizeof P); s->med_init = 1; }
        for (int k = 0; k < BINS; k++) {
            s->med[k] *= P[k] > s->med[k] ? 1.02f : 0.98f;
            float c = 8.0f * s->med[k];
            s->acc[k] += P[k] < c ? P[k] : c;
        }
        s->nacc++;
    }
    s->lr_ok_frames = (s->lr_ok_frames * 7) / 8 + (accept ? 8 : 0);
    if (s->nfr < EPOCH_FRAMES) {
        double hf = 0;
        for (int k = 48; k < 120; k++) hf += P[k];
        s->env[s->nfr] = dsil ? 0 : (float)sqrt(hf);
    }
    s->nfr++;
    /* long-resolution spectrum for tones: every 4th frame, only from clean quiet stretches */
    memmove(s->lring, s->lring + LHOP, (LNFFT - LHOP) * sizeof(float));
    for (int i = 0; i < LHOP; i++) s->lring[LNFFT - LHOP + i] = x[NFFT - LHOP + i];
    s->lrfill++;
    if (s->lrfill >= LNFFT / LHOP && s->nfr % 4 == 0 && s->lr_ok_frames >= 6 * 8 / 1) {
        float lre[LNFFT], lim[LNFFT] = {0};
        for (int i = 0; i < LNFFT; i++) lre[i] = s->lring[i] * LW[i];
        fft(lre, lim, LNFFT, 0);
        for (int k = 0; k < LBINS; k++) s->lacc[k] += (lre[k] * lre[k] + lim[k] * lim[k]) / 384.0f;
        s->lacc_n++;
    }
    if (s->nfr >= EPOCH_FRAMES) { pthread_mutex_lock(&s->mu); epoch_end(s, t); pthread_mutex_unlock(&s->mu); }
}

static void learner_block(Natural *s, const float *x, uint32_t n, double t) {
    for (uint32_t i = 0; i < n; i++) {
        /* lbuf holds the last NFFT samples; a frame is formed every LHOP samples */
        memmove(s->lbuf, s->lbuf + 1, (NFFT - 1) * sizeof(float));
        s->lbuf[NFFT - 1] = x[i];
        if (++s->lfill == LHOP) { s->lfill = 0; learner_frame(s, s->lbuf, t); }
    }
}

static void profile_reload_follow(Natural *s);

static int build_status(Natural *s, char *b, size_t n) {
    Profile *P = s->P;
    uint32_t cur = (uint32_t)atomic_load(&s->cur);
    Params *q = &s->slot[cur];
    double t = now_s();
    uint64_t wall = atomic_load(&s->wall_samples);
    double audio_s = wall / FS;
    double cpu_audio = audio_s > 0 ? atomic_load(&s->run_ns) * 1e-9 / audio_s * 100 : 0;
    double cpu_learn = audio_s > 0 ? atomic_load(&s->learner_ns) * 1e-9 / audio_s * 100 : 0;
    const char *maturity = P->slow_s < 120 ? "starting" : P->slow_s < 1800 ? "provisional" : P->slow_s < 6 * 3600 ? "learning" : (P->hist_t > 0 && P->hist_t - P->slow_first_t > 3 * 86400) ? "mature" : "established";
    int o = snprintf(b, n,
        "{\"engine\":\"natural\",\"profile_version\":%u,\"camera_id\":%u,\"holder\":%d,\"persist_ok\":%d,"
        "\"updated\":%.0f,\"created\":%.0f,\"last_checkpoint\":%.0f,\"maturity\":\"%s\",\"confidence\":%.3f,\"evidence\":%.3f,"
        "\"epochs_accepted\":%u,\"epochs_rejected\":%u,\"night_epochs_accepted\":%u,\"accepted_seconds\":%.0f,"
        "\"samples_seen\":%llu,\"samples_used\":%llu,\"samples_rejected\":%llu,"
        "\"layers\":{\"fast_age_s\":%.0f,\"slow_s\":%.0f,\"slow_level_db\":%.2f,\"hist_level_db\":%.2f,\"hist_updates\":%u},"
        "\"modulation_hz\":%.2f,\"modulation_strength\":%.4f,\"change_state\":%u,\"changes\":%u,\"last_reject_reason\":%d,"
        "\"latency_ms\":%.1f,\"cpu_audio_pct\":%.3f,\"cpu_learner_pct\":%.3f,\"overruns\":%llu,\"dropped_samples\":%llu,\"frames\":%llu,"
        "\"resets\":%u,\"restores\":%u,\"suppression_db_est\":[",
        P->version, P->cam, s->holder, s->persist_ok, P->updated, P->created, P->last_checkpoint, maturity, P->conf, P->ev_avg,
        P->n_acc, P->n_rej, P->n_night, P->accepted_s, (unsigned long long)P->samples_seen, (unsigned long long)P->samples_used,
        (unsigned long long)P->samples_rejected, P->fast_t > 0 ? t - P->fast_t : -1.0, P->slow_s, P->slow_level_db, P->hist_level_db, P->n_hist,
        P->mod_hz, P->mod_strength, P->change_state, P->changes, s->last_reject_reason, (double)NFFT / FS * 1000,
        cpu_audio, cpu_learn, (unsigned long long)atomic_load(&s->overruns), (unsigned long long)atomic_load(&s->dropped_samples),
        (unsigned long long)atomic_load(&s->frames), P->reset_count, P->restored_count);
    for (int i = 0; i < NBANDS && o < (int)n; i++) o += snprintf(b + o, n - o, "%s%.1f", i ? "," : "", q->supp_db[i]);
    o += snprintf(b + o, n - o, "],\"applied_gain_db\":[");
    for (int i = 0; i < NBANDS && o < (int)n; i++) o += snprintf(b + o, n - o, "%s%.1f", i ? "," : "", s->band_gain_db[i]);
    o += snprintf(b + o, n - o, "],\"band_edges_hz\":[0,125,250,500,1000,2000,3500,5500,8000],\"tones\":[");
    int first = 1;
    for (int i = 0; i < NLINES && o < (int)n; i++) if (P->lines[i].age)
        { o += snprintf(b + o, n - o, "%s{\"hz\":%.1f,\"excess_db\":%.1f,\"presence\":%.2f,\"active\":%d}", first ? "" : ",", P->lines[i].f, P->lines[i].exc, P->lines[i].presence, P->lines[i].age >= 5 && P->lines[i].presence >= 0.6f); first = 0; }
    o += snprintf(b + o, n - o, "],\"history\":[");
    uint32_t cnt = P->hist_n < HIST ? P->hist_n : HIST;
    for (uint32_t i = 0; i < cnt && o < (int)n - 200; i++) {
        Hist *h = &P->history[(P->hist_n - cnt + i) % HIST];
        o += snprintf(b + o, n - o, "%s[%.0f,%.3f,%.0f,%.1f,%u,%u]", i ? "," : "", h->t, h->conf, h->accepted_s, h->supp_db, h->n_acc, h->n_rej);
    }
    o += snprintf(b + o, n - o, "],\"days\":[");
    first = 1;
    for (int i = 0; i < DAYS && o < (int)n - 200; i++) if (P->days[i].day) {
        o += snprintf(b + o, n - o, "%s{\"day\":%u,\"accepted\":%u,\"rejected\":%u,\"night_accepted\":%u,\"level_db\":%.2f,\"confidence\":%.3f}", first ? "" : ",", P->days[i].day, P->days[i].accepted, P->days[i].rejected, P->days[i].night_accepted, P->days[i].level_db, P->days[i].conf_end);
        first = 0;
    }
    o += snprintf(b + o, n - o, "]}\n");
    return o;
}

static void write_status(Natural *s) {
    if (!s->persist_ok || !s->holder) return;
    char buf[12288];
    int o = build_status(s, buf, sizeof buf);
    if (o <= 0 || o >= (int)sizeof buf) return;
    char tmp[320];
    snprintf(tmp, sizeof tmp, "%s.tmp", s->statpath);
    FILE *f = fopen(tmp, "w");
    if (!f) return;
    fwrite(buf, 1, o, f);
    fclose(f);
    rename(tmp, s->statpath);
}

static void handle_command(Natural *s) {
    if (!s->persist_ok || !s->holder) return;
    FILE *f = fopen(s->cmdpath, "r");
    if (!f) return;
    char c[32] = {0};
    if (!fgets(c, sizeof c, f)) c[0] = 0;
    fclose(f);
    unlink(s->cmdpath);
    char prev[320];
    snprintf(prev, sizeof prev, "%s.prev", s->path);
    if (!strncmp(c, "reset", 5)) {
        profile_copy_file(s->path, prev);
        uint32_t rc = s->P->reset_count + 1, rs = s->P->restored_count;
        pthread_mutex_lock(&s->mu);
        profile_fresh(s, s->P->cam);
        s->P->reset_count = rc; s->P->restored_count = rs;
        s->level_floor_init = 0;
        memset(s->acc, 0, sizeof s->acc); s->nacc = s->nfr = 0;
        publish(s);
        pthread_mutex_unlock(&s->mu);
        profile_write(s);
    } else if (!strncmp(c, "restore", 7)) {
        Profile *tmp = malloc(sizeof *tmp);
        if (tmp && profile_read(prev, tmp, s->P->cam, NULL) == 0) {
            tmp->restored_count = s->P->restored_count + 1; tmp->reset_count = s->P->reset_count;
            pthread_mutex_lock(&s->mu);
            memcpy(s->P, tmp, sizeof *tmp);
            publish(s);
            pthread_mutex_unlock(&s->mu);
            profile_write(s);
        }
        free(tmp);
    }
}

static void profile_reload_follow(Natural *s) {
    struct stat st;
    if (stat(s->path, &st) != 0) return;
    double mt = st.st_mtime + st.st_mtim.tv_nsec * 1e-9;
    if (mt == s->loaded_mtime) return;
    Profile *tmp = malloc(sizeof *tmp);
    double m2 = 0;
    if (tmp && profile_read(s->path, tmp, s->P->cam, &m2) == 0) {
        pthread_mutex_lock(&s->mu);
        memcpy(s->P, tmp, sizeof *tmp);
        publish(s);
        pthread_mutex_unlock(&s->mu);
        s->loaded_mtime = mt;
    }
    free(tmp);
}

static void try_hold(Natural *s) {
    if (!s->persist_ok || s->holder) return;
    if (s->lock_fd < 0) s->lock_fd = open(s->lockpath, O_RDWR | O_CREAT, 0600);
    if (s->lock_fd >= 0 && flock(s->lock_fd, LOCK_EX | LOCK_NB) == 0) {
        s->holder = 1;
        profile_reload_follow(s); /* the file is newer than anything this follower held */
    }
}

static void service(Natural *s) {
    uint64_t c0 = thread_ns();
    double t = now_s();
    uint32_t head = atomic_load_explicit(&s->rhead, memory_order_acquire), tail = atomic_load_explicit(&s->rtail, memory_order_relaxed);
    float tmp[1024];
    while (tail != head) {
        uint32_t n = head - tail;
        if (n > 1024) n = 1024;
        for (uint32_t i = 0; i < n; i++) tmp[i] = s->ring[(tail + i) % RING];
        tail += n;
        if (s->holder || !s->persist_ok) learner_block(s, tmp, n, t);
    }
    atomic_store_explicit(&s->rtail, tail, memory_order_release);
    if (s->persist_ok && !s->holder && t - s->last_lock_try > 5) { s->last_lock_try = t; try_hold(s); }
    if (s->persist_ok && !s->holder && t - s->last_follow_check > 5) { s->last_follow_check = t; profile_reload_follow(s); }
    if (s->holder || !s->persist_ok) {
        if (t - s->last_stat > 5) { s->last_stat = t; handle_command(s); write_status(s); }
        Profile *P = s->P;
        if (t - P->hist_t * 0 - (P->hist_n ? P->history[(P->hist_n - 1) % HIST].t : 0) >= 900 && P->n_acc + P->n_rej > 0) {
            Hist *h = &P->history[P->hist_n % HIST];
            Params *q = &s->slot[atomic_load(&s->cur)];
            double sm = 0; for (int b = 0; b < NBANDS; b++) sm += q->supp_db[b];
            h->t = t; h->conf = P->conf; h->accepted_s = (float)P->accepted_s; h->supp_db = (float)(sm / NBANDS);
            h->level_db = P->slow_level_db; h->n_acc = P->n_acc; h->n_rej = P->n_rej;
            P->hist_n++; s->dirty = 1;
        }
        if (s->persist_ok && s->dirty && t - s->last_ck > 60) {
            s->last_ck = t;
            char prev[320];
            snprintf(prev, sizeof prev, "%s.prev", s->path);
            struct stat st;
            if (stat(prev, &st) != 0 || t - st.st_mtime > 6 * 3600) {
                Profile *old = malloc(sizeof *old);
                if (old && profile_read(s->path, old, s->P->cam, NULL) == 0) profile_copy_file(s->path, prev);
                free(old);
            }
            pthread_mutex_lock(&s->mu);
            s->P->last_checkpoint = t;
            int rc = profile_write(s);
            pthread_mutex_unlock(&s->mu);
            if (rc == 0) s->dirty = 0;
            struct stat st2;
            if (stat(s->path, &st2) == 0) s->loaded_mtime = st2.st_mtime + st2.st_mtim.tv_nsec * 1e-9;
        }
    }
    atomic_fetch_add(&s->learner_ns, thread_ns() - c0);
}

static void *thread_main(void *arg) {
    Natural *s = arg;
    while (!atomic_load(&s->stop)) { service(s); usleep(50000); }
    return NULL;
}

/* ---------------------------------------------------------------- live path */
static void frame_live(Natural *s, int mode, float floor_gain) {
    float re[NFFT], im[NFFT];
    for (int i = 0; i < NFFT; i++) { re[i] = s->hist_x[(s->pos + i) % NFFT] * W[i]; im[i] = 0; }
    fft(re, im, NFFT, 0);
    const Params *q = &s->slot[atomic_load_explicit(&s->cur, memory_order_acquire)];
    unsigned ver = atomic_load_explicit(&s->version, memory_order_relaxed);
    if (ver != s->params_seen) {
        s->params_seen = ver;
        for (int i = 0; i < NLINES; i++) {
            double f = i < q->nlines ? q->lf[i] : s->lf_cur[i], d = i < q->nlines ? q->ld[i] : 0;
            if (fabs(f - s->lf_cur[i]) > 0.5 || fabs(d - s->ld_cur[i]) > 0.25) {
                Biquad n;
                bq_peak(&n, f > 0 ? f : 1000, d, f < TU[11] ? 60.0 : TU[10]);
                s->notch[i].b0 = n.b0; s->notch[i].b1 = n.b1; s->notch[i].b2 = n.b2; s->notch[i].a1 = n.a1; s->notch[i].a2 = n.a2;
                s->lf_cur[i] = (float)f; s->ld_cur[i] = (float)d;
            }
        }
    }
    float P[BINS], g[BINS];
    for (int k = 0; k < BINS; k++) P[k] = (re[k] * re[k] + im[k] * im[k]) / 128.0f;
    /* Throb canceller. Some cameras pulse their hiss at a steady rate (about 24 Hz). Once the learner has
     * confirmed that rate, follow the pulse with a running complex demodulation of the 3 to 7.5 kHz energy and
     * let the noise estimate rise and fall with it, so the Wiener gain cuts deeper at each peak. Energy well above
     * the learned noise (a real sound) is clamped, so it carries no 24 Hz structure into the estimate. */
    float throb = 1.0f;
    if (TU[12] > 0.5f && q->mod_hz > 0 && mode != 2) {
        float e = 0, e0 = 0;
        for (int k = 48; k <= 120; k++) { e += P[k]; e0 += q->pn[k]; }
        if (e0 > 0) {
            float ec = e < 2 * e0 ? e : 2 * e0, a = expf(-(float)(HOP / FS) / TU[13]);
            if (s->th_ebar <= 0) s->th_ebar = e0;
            double ph = s->th_phi;
            s->th_ebar = a * s->th_ebar + (1 - a) * ec;
            float x = ec - s->th_ebar;
            s->th_re = a * s->th_re + (1 - a) * x * (float)cos(ph);
            s->th_im = a * s->th_im - (1 - a) * x * (float)sin(ph);
            s->th_phi = fmod(ph + 2 * 3.14159265358979323846 * q->mod_hz * HOP / FS, 2 * 3.14159265358979323846);
            float amp = 2 * sqrtf(s->th_re * s->th_re + s->th_im * s->th_im) / (s->th_ebar + 1e-20f);
            throb = 1.0f + TU[14] * fminf(amp, 0.8f) * (float)cos(ph + atan2((double)s->th_im, (double)s->th_re));
        }
    }
    for (int k = 0; k < BINS; k++) {
        float pf = 0.25f * P[k ? k - 1 : 1] + 0.5f * P[k] + 0.25f * P[k < BINS - 1 ? k + 1 : BINS - 2];
        float pn = q->pn[k];
        if (k >= 48 && k <= 120) pn *= throb;
        float G;
        if (pn <= 0) { G = 1.0f; s->clean[k] = P[k]; }
        else if (TU[6] > 0.5f) {
            /* decision-directed a-priori SNR (Ephraim and Malah 1984): a causal, low-variance equivalent
             * of Ps = smooth|X|^2 - 1.35 Pn that does not flutter on noise-only bins */
            float gamma = P[k] / (pn * TU[0]);
            float xi = TU[1] * s->clean[k] / (pn * TU[0]) + (1 - TU[1]) * (gamma > 1 ? gamma - 1 : 0);
            G = xi / (1 + xi);
            s->clean[k] = G * G * P[k];
        } else {
            float dec = 0.85f * s->ssm[k] + 0.15f * pf;
            s->ssm[k] = pf > dec ? pf : dec;
            float ps = s->ssm[k] - TU[0] * pn;
            if (ps < TU[7] * pn) ps = TU[7] * pn;
            G = ps / (ps + pn + 1e-20f);
        }
        float ge = expf(q->cb[k] * logf(G + 1e-6f)); /* confidence scales the depth in dB */
        if (ge < floor_gain) ge = floor_gain;
        if (mode == 2) ge = 1.0f;
        s->gs[k] += (ge > s->gs[k] ? TU[2] : TU[3]) * (ge - s->gs[k]);
    }
    for (int k = 0; k < BINS; k++) {
        g[k] = 0.25f * s->gs[k ? k - 1 : 1] + 0.5f * s->gs[k] + 0.25f * s->gs[k < BINS - 1 ? k + 1 : BINS - 2];
        if (g[k] < floor_gain && mode != 2) g[k] = floor_gain;
        if (g[k] > 1.0f) g[k] = 1.0f;
        if (mode == 2) g[k] = 1.0f;
    }
    float bs[NBANDS] = {0}; int bc[NBANDS] = {0};
    for (int k = 0; k < BINS; k++) { int b = band_of_bin(k); bs[b] += g[k]; bc[b]++; }
    for (int b = 0; b < NBANDS; b++) {
        float db = 20 * LOG10F(bs[b] / (bc[b] ? bc[b] : 1) + 1e-6f);
        s->band_gain_db[b] += 0.01f * (db - s->band_gain_db[b]);
    }
    for (int k = 0; k < BINS; k++) { re[k] *= g[k]; im[k] *= g[k]; }
    im[0] = 0; im[BINS - 1] = 0;
    for (int k = 1; k < NFFT / 2; k++) { re[NFFT - k] = re[k]; im[NFFT - k] = -im[k]; }
    fft(re, im, NFFT, 1);
    for (int i = 0; i < NFFT; i++) s->ola[i] += re[i] * W[i] / (2.0f * NFFT);
    memcpy(s->out_blk, s->ola, HOP * sizeof(float));
    memmove(s->ola, s->ola + HOP, (NFFT - HOP) * sizeof(float));
    memset(s->ola + NFFT - HOP, 0, HOP * sizeof(float));
    atomic_fetch_add_explicit(&s->frames, 1, memory_order_relaxed);
}

static void run(LADSPA_Handle h, unsigned long count) {
    Natural *s = h;
    uint64_t t0 = mono_ns();
    int mode = (int)(*s->port[3] + 0.5f);
    s->maxatt = *s->port[4] < 3 ? 3 : (*s->port[4] > 40 ? 40 : *s->port[4]);
    float floor_gain = powf(10.0f, -s->maxatt / 20.0f);
    double fc = *s->port[5];
    if (fc < 5) fc = 5;
    if (fc > 60) fc = 60;
    if (fc != s->hp_fc) { Biquad n; bq_hp(&n, fc); s->hp.b0 = n.b0; s->hp.b1 = n.b1; s->hp.b2 = n.b2; s->hp.a1 = n.a1; s->hp.a2 = n.a2; s->hp_fc = fc; }
    uint32_t head = atomic_load_explicit(&s->rhead, memory_order_relaxed), tail = atomic_load_explicit(&s->rtail, memory_order_acquire);
    uint64_t dropped = 0;
    for (unsigned long i = 0; i < count; i++) {
        float x = s->port[0][i]; /* read first: the host may use one buffer for in and out */
        float raw_delayed = s->dl[s->pos];
        s->dl[s->pos] = x;
        float o = s->out_blk[s->fill];
        s->port[1][i] = mode == 1 ? raw_delayed - o : o;
        if (head - tail < RING) s->ring[head++ % RING] = x; else dropped++;
        double y = x;
        if (mode != 2) {
            y = bq(&s->hp, y);
            for (int l = 0; l < NLINES; l++) if (TU[4] > 0.5f && s->ld_cur[l] > 0.01f) y = bq(&s->notch[l], y);
        }
        s->hist_x[s->pos] = (float)y;
        s->pos = (s->pos + 1) % NFFT;
        if (++s->fill == HOP) { s->fill = 0; frame_live(s, mode, floor_gain); }
    }
    atomic_store_explicit(&s->rhead, head, memory_order_release);
    if (dropped) atomic_fetch_add(&s->dropped_samples, dropped);
    if (s->sync_mode) service(s);
    uint64_t dt = mono_ns() - t0;
    atomic_fetch_add(&s->run_ns, dt);
    atomic_fetch_add(&s->wall_samples, count);
    if (dt > (uint64_t)(count / FS * 1e9 * 0.5)) atomic_fetch_add(&s->overruns, 1);
}

/* ---------------------------------------------------------------- LADSPA glue */
static void init_state(Natural *s) {
    for (int k = 0; k < BINS; k++) s->gs[k] = 1.0f;
    s->hp_fc = 0;
    for (int i = 0; i < NLINES; i++) { bq_peak(&s->notch[i], 1000, 0, 60); s->notch[i].z1 = s->notch[i].z2 = 0; }
    s->hp.z1 = s->hp.z2 = 0;
}
static void load_or_fresh(Natural *s, uint32_t cam) {
    char prev[320];
    snprintf(prev, sizeof prev, "%s.prev", s->path);
    Profile *tmp = malloc(sizeof *tmp);
    int ok = tmp && profile_read(s->path, tmp, cam, &s->loaded_mtime) == 0;
    if (!ok) {
        struct stat st;
        if (stat(s->path, &st) == 0) { /* corrupt or incompatible: keep it aside, never delete */
            char bad[360];
            snprintf(bad, sizeof bad, "%s.corrupt-%lld", s->path, (long long)time(NULL));
            rename(s->path, bad);
        }
        ok = tmp && profile_read(prev, tmp, cam, NULL) == 0;
        if (ok) tmp->restored_count++;
    }
    if (ok) { memcpy(s->P, tmp, sizeof *tmp); s->level_floor_init = 1; }
    else profile_fresh(s, cam);
    free(tmp);
}
static LADSPA_Handle create(const LADSPA_Descriptor *d, unsigned long rate) {
    (void)d;
    if (rate != 16000) return NULL;
    pthread_once(&tables_once, tables_init);
    Natural *s = calloc(1, sizeof *s);
    if (!s) return NULL;
    s->P = calloc(1, sizeof(Profile));
    if (!s->P) { free(s); return NULL; }
    pthread_mutex_init(&s->mu, NULL);
    s->maxatt = 20.0f; s->lock_fd = -1;
    s->boot_t = now_s();
    init_state(s);
    s->sync_mode = g_test_sync;
    const char *dir = getenv("NATURAL_DIR");
    snprintf(s->dir, sizeof s->dir, "%s", dir && *dir ? dir : "/var/lib/netatmo-welcome-local/natural");
    s->P->cam = 0;
    publish(s);
    return s;
}
static void connect_port(LADSPA_Handle h, unsigned long i, LADSPA_Data *data) {
    Natural *s = h;
    if (i < 6) s->port[i] = data;
}
static void activate(LADSPA_Handle h) {
    Natural *s = h;
    if (s->thread_started || s->persist_ok || s->P->cam) return;
    uint32_t cam = (uint32_t)(*s->port[2] + 0.5f);
    if (cam > 0 && cam < (1u << 24)) {
        mkdir(s->dir, 0700);
        if (!getenv("TZ")) { /* the local time zone for the 01:00-04:00 window, from the data volume */
            char tzp[320];
            snprintf(tzp, sizeof tzp, "%s/timezone", s->dir);
            FILE *tf = fopen(tzp, "r");
            if (tf) {
                char tz[96] = {0};
                if (fgets(tz, sizeof tz, tf)) { tz[strcspn(tz, "\r\n")] = 0; if (tz[0]) { setenv("TZ", tz, 0); tzset(); } }
                fclose(tf);
            }
        }
        snprintf(s->path, sizeof s->path, "%s/%06x.prof", s->dir, cam);
        snprintf(s->lockpath, sizeof s->lockpath, "%s/%06x.lock", s->dir, cam);
        snprintf(s->statpath, sizeof s->statpath, "%s/%06x.status.json", s->dir, cam);
        snprintf(s->cmdpath, sizeof s->cmdpath, "%s/%06x.cmd", s->dir, cam);
        struct stat st;
        s->persist_ok = stat(s->dir, &st) == 0 && S_ISDIR(st.st_mode) && access(s->dir, W_OK) == 0;
        s->P->cam = cam;
        if (s->persist_ok) {
            s->lock_fd = open(s->lockpath, O_RDWR | O_CREAT, 0600);
            if (s->lock_fd >= 0 && flock(s->lock_fd, LOCK_EX | LOCK_NB) == 0) s->holder = 1;
            load_or_fresh(s, cam);
        } else profile_fresh(s, cam);
    } else {
        profile_fresh(s, 0);
        s->P->cam = 0;
    }
    s->holder = s->holder || !s->persist_ok;
    s->P->cam = cam;
    publish(s);
    if (!s->sync_mode) {
        pthread_attr_t a;
        pthread_attr_init(&a);
        pthread_attr_setstacksize(&a, 256 * 1024);
        s->thread_started = pthread_create(&s->thread, &a, thread_main, s) == 0;
        pthread_attr_destroy(&a);
    }
}
static void cleanup(LADSPA_Handle h) {
    Natural *s = h;
    if (s->thread_started) { atomic_store(&s->stop, 1); pthread_join(s->thread, NULL); }
    if (s->persist_ok && s->holder && s->dirty) { s->P->last_checkpoint = now_s(); profile_write(s); }
    if (s->persist_ok && s->holder) write_status(s);
    if (s->lock_fd >= 0) close(s->lock_fd);
    free(s->P);
    free(s);
}

static const LADSPA_PortDescriptor PORTS[6] = {
    LADSPA_PORT_INPUT | LADSPA_PORT_AUDIO, LADSPA_PORT_OUTPUT | LADSPA_PORT_AUDIO,
    LADSPA_PORT_INPUT | LADSPA_PORT_CONTROL, LADSPA_PORT_INPUT | LADSPA_PORT_CONTROL,
    LADSPA_PORT_INPUT | LADSPA_PORT_CONTROL, LADSPA_PORT_INPUT | LADSPA_PORT_CONTROL};
static const char *const NAMES[6] = {"Input", "Output", "Camera id (0 = do not persist)", "Mode (0 natural, 1 removed noise, 2 bypass)",
                                     "Maximum attenuation (dB)", "Subsonic cutoff (Hz)"};
static const LADSPA_PortRangeHint HINTS[6] = {
    {0, 0, 0}, {0, 0, 0},
    {LADSPA_HINT_BOUNDED_BELOW | LADSPA_HINT_BOUNDED_ABOVE | LADSPA_HINT_DEFAULT_0, 0, 16777215},
    {LADSPA_HINT_BOUNDED_BELOW | LADSPA_HINT_BOUNDED_ABOVE | LADSPA_HINT_DEFAULT_0, 0, 2},
    {LADSPA_HINT_BOUNDED_BELOW | LADSPA_HINT_BOUNDED_ABOVE | LADSPA_HINT_DEFAULT_HIGH, 3, 40},
    {LADSPA_HINT_BOUNDED_BELOW | LADSPA_HINT_BOUNDED_ABOVE | LADSPA_HINT_DEFAULT_HIGH, 5, 60}};
static const LADSPA_Descriptor DESCRIPTOR = {
    .UniqueID = 4744, .Label = "natural_mono", .Name = "Welcome natural camera self-noise engine",
    .Maker = "welcome-local", .Copyright = "MIT or Apache-2.0", .PortCount = 6,
    .PortDescriptors = PORTS, .PortNames = NAMES, .PortRangeHints = HINTS, .instantiate = create,
    .connect_port = connect_port, .activate = activate, .run = run, .cleanup = cleanup};

int natural_test_status(LADSPA_Handle h, char *buf, int n) { return build_status(h, buf, (size_t)n); }
void natural_test_params(LADSPA_Handle h, float *pn, float *cb) {
    Natural *s = h;
    const Params *q = &s->slot[atomic_load(&s->cur)];
    memcpy(pn, q->pn, sizeof q->pn); memcpy(cb, q->cb, sizeof q->cb);
}

#include "dfn_removed.h"

__attribute__((visibility("default")))
const LADSPA_Descriptor *ladspa_descriptor(unsigned long index) {
    return index == 0 ? &DESCRIPTOR : index == 1 ? &DFN_DESCRIPTOR : NULL;
}
