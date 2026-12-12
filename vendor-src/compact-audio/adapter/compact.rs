
use df::{DFState, post_filter};
use num_complex::Complex32;

use ndarray::{ArrayView2, ArrayViewMut2};

include!("compact_graph.rs.inc");

// C reads floats at word-aligned offsets. Keep one file-backed copy
// across streams, with alignment guaranteed by the wrapper.
#[cfg(not(target_endian = "little"))]
compile_error!("compact model requires little-endian weights");

#[repr(C, align(4))]
struct Aligned<const N: usize>([u8; N]);

macro_rules! model {
    ($path:literal) => {{
        static DATA: Aligned<{ include_bytes!($path).len() }> =
            Aligned(*include_bytes!($path));
        &DATA.0[..]
    }};
}

pub fn embedded_weights() -> [&'static [u8]; 3] {
    [model!("enc.bin"), model!("erb_dec.bin"), model!("df_dec.bin")]
}

pub struct Processor {
    pub sr: usize,
    pub hop_size: usize,
    pub min_db_thresh: f32,
    pub max_db_erb_thresh: f32,
    pub max_db_df_thresh: f32,
    atten_lim: f32,
    pf_beta: f32,
    dsp: DFState,
    enc: Enc,
    erb: ErbDec,
    deep: DfDec,
    history: [[Complex32; 481]; 5],
    spec: [Complex32; 481],
    erb_features: [f32; 32],
    complex_features: [Complex32; 96],
    planar_features: [f32; 192],
    alpha: f32,
    skip: usize,
}

impl Processor {
    pub fn new(weights: [&'static [u8]; 3]) -> Self {
        let mut dsp = DFState::new(48000, 960, 480, 32, 2);
        dsp.init_norm_states(96);

        Self {
            sr: 48000,
            hop_size: 480,
            min_db_thresh: -10.,
            max_db_erb_thresh: 30.,
            max_db_df_thresh: 20.,
            atten_lim: 0.,
            pf_beta: 0.,
            dsp,
            enc: Enc::new(weights[0]),
            erb: ErbDec::new(weights[1]),
            deep: DfDec::new(weights[2]),
            history: [[Complex32::default(); 481]; 5],
            spec: [Complex32::default(); 481],
            erb_features: [0.; 32],
            complex_features: [Complex32::default(); 96],
            planar_features: [0.; 192],
            alpha: 0.99,
            skip: 0,
        }
    }

    fn process_samples(&mut self, x: &[f32], y: &mut [f32]) {
        let rms = x.iter().map(|v| v*v).sum::<f32>()
            / x.len() as f32;

        if rms < 1e-7 {
            self.skip += 1;
        } else {
            self.skip = 0;
        }

        if self.skip > 5 {
            y.fill(0.);
            return;
        }

        self.dsp.analysis(x, &mut self.spec);
        self.history.rotate_left(1);
        self.history[4] = self.spec;

        if self.atten_lim == 1. {
            y.copy_from_slice(x);
            return;
        }

        self.dsp.feat_erb(
            &self.spec, self.alpha, &mut self.erb_features
        );

        self.dsp.feat_cplx(
            &self.spec[..96],
            self.alpha,
            &mut self.complex_features
        );

        for i in 0..96 {
            self.planar_features[i] =
                self.complex_features[i].re;
            self.planar_features[96+i] =
                self.complex_features[i].im;
        }

        self.enc.run(
            &self.erb_features,
            &self.planar_features
        );

        let snr = self.enc.v_lsnr[0];

        let apply_erb = snr >= self.min_db_thresh && snr <= self.max_db_erb_thresh;
        let apply_df = snr >= self.min_db_thresh && snr <= self.max_db_df_thresh;

        if snr < self.min_db_thresh {
            self.dsp.apply_mask(&mut self.spec, &[0.; 32]);
            self.skip = 0;
        } else if apply_erb {
            self.erb.run(
                &self.enc.v_emb,
                &self.enc.v_e3,
                &self.enc.v_e2,
                &self.enc.v_e1,
                &self.enc.v_e0
            );

            self.dsp.apply_mask(
                &mut self.spec, &self.erb.v_m
            );
            self.skip = 0;
        } else {
            self.skip += 1;
        }

        if apply_df {
            self.deep.run(
                &self.enc.v_emb,
                &self.enc.v_c0
            );

            for f in 0..96 {
                let mut value = Complex32::default();

                for t in 0..5 {
                    let i = f*10 + t*2;
                    let c = Complex32::new(
                        self.deep.v_coefs[i],
                        self.deep.v_coefs[i+1]
                    );
                    value += self.history[t][f] * c;
                }

                self.spec[f] = value;
            }
        }

        if apply_erb && self.pf_beta > 0. {
            post_filter(
                &self.history[4],
                &mut self.spec,
                self.pf_beta
            );
        }

        if self.atten_lim > 0. {
            for i in 0..481 {
                self.spec[i] =
                    self.spec[i] * (1. - self.atten_lim)
                    + self.history[4][i] * self.atten_lim;
            }
        }

        self.dsp.synthesis(&mut self.spec, y);
    }
}


impl Processor {
    pub fn set_atten_lim(&mut self, db: f32) {
        let lim = db.abs();
        self.atten_lim = if lim >= 100. {
            0.
        } else if lim < 0.01 {
            1.
        } else {
            10f32.powf(-lim / 20.)
        };
    }

    pub fn set_pf_beta(&mut self, beta: f32) {
        self.pf_beta = beta.max(0.);
    }

    pub fn process(
        &mut self,
        input: ArrayView2<'_, f32>,
        mut output: ArrayViewMut2<'_, f32>,
    ) -> Result<f32, &'static str> {
        if input.shape() != [1, 480]
            || output.shape() != [1, 480] {
            return Err("Invalid audio frame dimensions");
        }

        let x = input.as_slice().ok_or("Noncontiguous input")?;
        let y = output.as_slice_mut().ok_or("Noncontiguous output")?;

        self.process_samples(x, y);

        if !y.iter().all(|v| v.is_finite()) {
            return Err("Nonfinite compact inference output");
        }

        Ok(self.enc.v_lsnr[0])
    }
}
