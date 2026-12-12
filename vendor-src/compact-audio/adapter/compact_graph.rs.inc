#[link(name="compact", kind="static")]
unsafe extern "C" {
fn enc_size() -> usize;
fn enc_reset(s: *mut u8);
fn enc_run(s: *mut u8, w: *const u8,
i: *const *const f32, o: *const *mut f32);
fn erb_dec_size() -> usize;
fn erb_dec_reset(s: *mut u8);
fn erb_dec_run(s: *mut u8, w: *const u8,
i: *const *const f32, o: *const *mut f32);
fn df_dec_size() -> usize;
fn df_dec_reset(s: *mut u8);
fn df_dec_run(s: *mut u8, w: *const u8,
i: *const *const f32, o: *const *mut f32);
}
struct Enc {
state: Vec<u64>,
weights: &'static [u8],
v_e0: Vec<f32>,
v_e1: Vec<f32>,
v_e2: Vec<f32>,
v_e3: Vec<f32>,
v_emb: Vec<f32>,
v_c0: Vec<f32>,
v_lsnr: Vec<f32>,
}
impl Enc {
fn new(weights: &'static [u8]) -> Self {
let n = unsafe { enc_size() };
let mut result = Self {
state: vec![0; (n+7)/8], weights,
v_e0: vec![0.; 2048],
v_e1: vec![0.; 1024],
v_e2: vec![0.; 512],
v_e3: vec![0.; 512],
v_emb: vec![0.; 512],
v_c0: vec![0.; 6144],
v_lsnr: vec![0.; 1],
};
unsafe { enc_reset(result.state.as_mut_ptr().cast()) };
result
}
fn run(&mut self, v_feat_erb: &[f32], v_feat_spec: &[f32]) {
assert_eq!(v_feat_erb.len(),32);
assert_eq!(v_feat_spec.len(),192);
let inputs = [v_feat_erb.as_ptr(),v_feat_spec.as_ptr()];
let outputs = [self.v_e0.as_mut_ptr(),self.v_e1.as_mut_ptr(),self.v_e2.as_mut_ptr(),self.v_e3.as_mut_ptr(),self.v_emb.as_mut_ptr(),self.v_c0.as_mut_ptr(),self.v_lsnr.as_mut_ptr()];
unsafe { enc_run(
self.state.as_mut_ptr().cast(),
self.weights.as_ptr().cast(),
inputs.as_ptr(), outputs.as_ptr()) };
}
}
struct ErbDec {
state: Vec<u64>,
weights: &'static [u8],
v_m: Vec<f32>,
}
impl ErbDec {
fn new(weights: &'static [u8]) -> Self {
let n = unsafe { erb_dec_size() };
let mut result = Self {
state: vec![0; (n+7)/8], weights,
v_m: vec![0.; 32],
};
unsafe { erb_dec_reset(result.state.as_mut_ptr().cast()) };
result
}
fn run(&mut self, v_emb: &[f32], v_e3: &[f32], v_e2: &[f32], v_e1: &[f32], v_e0: &[f32]) {
assert_eq!(v_emb.len(),512);
assert_eq!(v_e3.len(),512);
assert_eq!(v_e2.len(),512);
assert_eq!(v_e1.len(),1024);
assert_eq!(v_e0.len(),2048);
let inputs = [v_emb.as_ptr(),v_e3.as_ptr(),v_e2.as_ptr(),v_e1.as_ptr(),v_e0.as_ptr()];
let outputs = [self.v_m.as_mut_ptr()];
unsafe { erb_dec_run(
self.state.as_mut_ptr().cast(),
self.weights.as_ptr().cast(),
inputs.as_ptr(), outputs.as_ptr()) };
}
}
struct DfDec {
state: Vec<u64>,
weights: &'static [u8],
v_coefs: Vec<f32>,
v_302: Vec<f32>,
}
impl DfDec {
fn new(weights: &'static [u8]) -> Self {
let n = unsafe { df_dec_size() };
let mut result = Self {
state: vec![0; (n+7)/8], weights,
v_coefs: vec![0.; 960],
v_302: vec![0.; 1],
};
unsafe { df_dec_reset(result.state.as_mut_ptr().cast()) };
result
}
fn run(&mut self, v_emb: &[f32], v_c0: &[f32]) {
assert_eq!(v_emb.len(),512);
assert_eq!(v_c0.len(),6144);
let inputs = [v_emb.as_ptr(),v_c0.as_ptr()];
let outputs = [self.v_coefs.as_mut_ptr(),self.v_302.as_mut_ptr()];
unsafe { df_dec_run(
self.state.as_mut_ptr().cast(),
self.weights.as_ptr().cast(),
inputs.as_ptr(), outputs.as_ptr()) };
}
}
