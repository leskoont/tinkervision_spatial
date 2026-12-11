#[path = "../hand_duplicates.rs"]
mod hand_duplicates;
#[path = "../landmark_outputs.rs"]
mod landmark_outputs;
#[path = "../preprocess.rs"]
mod preprocess;
#[path = "../temporal_confirmation.rs"]
mod temporal_confirmation;
// Edge TPU worker with optional C++ preprocessing.
use serde_json::{json, Value};
use std::{
    ffi::{c_char, c_int, c_void, CString},
    io::{Read, Write},
    net::TcpStream,
    ptr, thread,
    time::Duration,
};
#[repr(C)]
struct Device {
    kind: c_int,
    path: *const c_char,
}
#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}
#[link(name = "tensorflowlite_c")]
#[link(name = "dl")]
extern "C" {
    fn TfLiteModelCreateFromFile(p: *const c_char) -> *mut c_void;
    fn TfLiteModelDelete(p: *mut c_void);
    fn TfLiteInterpreterOptionsCreate() -> *mut c_void;
    fn TfLiteInterpreterOptionsDelete(p: *mut c_void);
    fn TfLiteInterpreterOptionsAddDelegate(p: *mut c_void, d: *mut c_void);
    fn TfLiteInterpreterCreate(m: *const c_void, o: *const c_void) -> *mut c_void;
    fn TfLiteInterpreterDelete(p: *mut c_void);
    fn TfLiteInterpreterAllocateTensors(p: *mut c_void) -> c_int;
    fn TfLiteInterpreterInvoke(p: *mut c_void) -> c_int;
    fn TfLiteInterpreterGetInputTensor(p: *mut c_void, i: c_int) -> *mut c_void;
    fn TfLiteInterpreterGetOutputTensorCount(p: *const c_void) -> c_int;
    fn TfLiteInterpreterGetOutputTensor(p: *const c_void, i: c_int) -> *const c_void;
    fn TfLiteTensorByteSize(p: *const c_void) -> usize;
    fn TfLiteTensorCopyFromBuffer(p: *mut c_void, d: *const c_void, n: usize) -> c_int;
    fn TfLiteTensorCopyToBuffer(p: *const c_void, d: *mut c_void, n: usize) -> c_int;
    fn dlopen(n: *const c_char, f: c_int) -> *mut c_void;
    fn dlsym(h: *mut c_void, n: *const c_char) -> *mut c_void;
    fn clock_gettime(id: c_int, t: *mut Timespec) -> c_int;
}
unsafe fn sym(h: *mut c_void, n: &str) -> *mut c_void {
    let n = CString::new(n).unwrap();
    let p = dlsym(h, n.as_ptr());
    assert!(!p.is_null());
    p
}
fn now() -> f64 {
    let mut t = Timespec { sec: 0, nsec: 0 };
    unsafe { assert_eq!(clock_gettime(1, &mut t), 0) };
    t.sec as f64 + t.nsec as f64 / 1e9
}
struct Model {
    model: *mut c_void,
    options: *mut c_void,
    interpreter: *mut c_void,
    delegate: *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
}
impl Model {
    fn new(path: &str) -> Self {
        unsafe {
            let h = dlopen(CString::new("libedgetpu.so.1").unwrap().as_ptr(), 2);
            assert!(!h.is_null());
            let list: unsafe extern "C" fn(*mut usize) -> *mut Device =
                std::mem::transmute(sym(h, "edgetpu_list_devices"));
            let free_devices: unsafe extern "C" fn(*mut Device) =
                std::mem::transmute(sym(h, "edgetpu_free_devices"));
            let create: unsafe extern "C" fn(
                c_int,
                *const c_char,
                *const c_void,
                usize,
            ) -> *mut c_void = std::mem::transmute(sym(h, "edgetpu_create_delegate"));
            let free = std::mem::transmute::<_, unsafe extern "C" fn(*mut c_void)>(sym(
                h,
                "edgetpu_free_delegate",
            ));
            let mut count = 0;
            let dev = list(&mut count);
            assert!(count > 0 && !dev.is_null(), "no TPU");
            let delegate = create((*dev).kind, (*dev).path, ptr::null(), 0);
            free_devices(dev);
            assert!(!delegate.is_null());
            let model = TfLiteModelCreateFromFile(CString::new(path).unwrap().as_ptr());
            assert!(!model.is_null(), "model {path}");
            let options = TfLiteInterpreterOptionsCreate();
            TfLiteInterpreterOptionsAddDelegate(options, delegate);
            let interpreter = TfLiteInterpreterCreate(model, options);
            assert!(!interpreter.is_null());
            assert_eq!(TfLiteInterpreterAllocateTensors(interpreter), 0);
            Self {
                model,
                options,
                interpreter,
                delegate,
                free,
            }
        }
    }
    fn run(&mut self, input: &[f32]) -> Vec<Vec<f32>> {
        unsafe {
            let start = now();
            let t = TfLiteInterpreterGetInputTensor(self.interpreter, 0);
            let bytes = input.len() * 4;
            assert_eq!(bytes, TfLiteTensorByteSize(t));
            assert_eq!(
                TfLiteTensorCopyFromBuffer(t, input.as_ptr().cast(), bytes),
                0
            );
            assert_eq!(TfLiteInterpreterInvoke(self.interpreter), 0);
            if std::env::var_os("JARVIS_PROFILE").is_some() {
                eprintln!(
                    "inference input={} ms={:.3}",
                    input.len(),
                    (now() - start) * 1000.
                )
            }
            (0..TfLiteInterpreterGetOutputTensorCount(self.interpreter))
                .map(|i| {
                    let t = TfLiteInterpreterGetOutputTensor(self.interpreter, i);
                    let size = TfLiteTensorByteSize(t);
                    assert_eq!(size % 4, 0);
                    let mut v = vec![0f32; size / 4];
                    assert_eq!(TfLiteTensorCopyToBuffer(t, v.as_mut_ptr().cast(), size), 0);
                    v
                })
                .collect()
        }
    }
}
impl Drop for Model {
    fn drop(&mut self) {
        unsafe {
            TfLiteInterpreterDelete(self.interpreter);
            TfLiteInterpreterOptionsDelete(self.options);
            TfLiteModelDelete(self.model);
            (self.free)(self.delegate)
        }
    }
}
struct Image {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
    source_id: u64,
    captured_at: f64,
}
impl Image {
    fn decode(buf: &[u8]) -> Result<Self, String> {
        if std::env::var_os("JARVIS_RUST_JPEG").is_none() {
            return Self::decode_turbo(buf);
        }
        let mut d = jpeg_decoder::Decoder::new(std::io::Cursor::new(buf));
        d.scale(320, 240).map_err(|e| e.to_string())?;
        let rgb = d.decode().map_err(|e| e.to_string())?;
        let info = d.info().ok_or("no JPEG info")?;
        if info.pixel_format != jpeg_decoder::PixelFormat::RGB24 {
            return Err("expected RGB JPEG".into());
        }
        Ok(Self {
            w: info.width as usize,
            h: info.height as usize,
            rgb,
            source_id: 0,
            captured_at: 0.,
        })
    }
    fn decode_turbo(buf: &[u8]) -> Result<Self, String> {
        unsafe {
            static LIB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
            let lib = *LIB.get_or_init(|| {
                let path = std::env::var("JARVIS_TURBO_LIBRARY").unwrap_or_else(|_| {
                    std::env::var("HOME").unwrap()
                        + "/jarvis-spatial/toolchains/turbo-3.2.1/libturbojpeg.so.0"
                });
                dlopen(CString::new(path).unwrap().as_ptr(), 2) as usize
            }) as *mut c_void;
            if lib.is_null() {
                return Err("cannot load libturbojpeg".into());
            }
            let init: unsafe extern "C" fn() -> *mut c_void =
                std::mem::transmute(sym(lib, "tjInitDecompress"));
            let destroy: unsafe extern "C" fn(*mut c_void) -> c_int =
                std::mem::transmute(sym(lib, "tjDestroy"));
            let header: unsafe extern "C" fn(
                *mut c_void,
                *const u8,
                usize,
                *mut c_int,
                *mut c_int,
                *mut c_int,
                *mut c_int,
            ) -> c_int = std::mem::transmute(sym(lib, "tjDecompressHeader3"));
            let decode: unsafe extern "C" fn(
                *mut c_void,
                *const u8,
                usize,
                *mut u8,
                c_int,
                c_int,
                c_int,
                c_int,
                c_int,
            ) -> c_int = std::mem::transmute(sym(lib, "tjDecompress2"));
            let handle = init();
            if handle.is_null() {
                return Err("JPEG init failed".into());
            }
            let (mut w, mut h, mut subsampling, mut colorspace) = (0, 0, 0, 0);
            if header(
                handle,
                buf.as_ptr(),
                buf.len(),
                &mut w,
                &mut h,
                &mut subsampling,
                &mut colorspace,
            ) != 0
                || w <= 0
                || h <= 0
                || w > 2048
                || h > 2048
            {
                destroy(handle);
                return Err("invalid JPEG header".into());
            }
            w = (w * 3 + 3) / 4;
            h = (h * 3 + 3) / 4;
            let mut rgb = vec![0u8; w as usize * h as usize * 3];
            let status = decode(
                handle,
                buf.as_ptr(),
                buf.len(),
                rgb.as_mut_ptr(),
                w,
                0,
                h,
                0,
                0,
            );
            let error: unsafe extern "C" fn() -> *const c_char =
                std::mem::transmute(sym(lib, "tjGetErrorStr"));
            let context_error = dlsym(lib, b"tjGetErrorStr2\0".as_ptr().cast());
            let error_pointer = if context_error.is_null() {
                error()
            } else {
                let function: unsafe extern "C" fn(*mut c_void) -> *const c_char =
                    std::mem::transmute(context_error);
                function(handle)
            };
            let message = std::ffi::CStr::from_ptr(error_pointer)
                .to_string_lossy()
                .into_owned();
            destroy(handle);
            // This camera inserts padding before restart markers. libjpeg completes the
            // decode but reports that specific recoverable warning as -1 in API 1.5.
            let padding_warning = message.starts_with("Corrupt JPEG data:")
                && message.contains("extraneous bytes before marker 0xd");
            if status != 0 && !padding_warning {
                return Err(format!("JPEG decode failed: {message}"));
            }
            Ok(Self {
                w: w as usize,
                h: h as usize,
                rgb,
                source_id: 0,
                captured_at: 0.,
            })
        }
    }
    fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        if x < 0.0 || y < 0.0 || x >= self.w as f32 || y >= self.h as f32 {
            return [0.; 3];
        }
        let x = x.clamp(0., (self.w - 1) as f32);
        let y = y.clamp(0., (self.h - 1) as f32);
        let x0 = x as usize;
        let y0 = y as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let dx = x - x0 as f32;
        let dy = y - y0 as f32;
        let mut p = [0.; 3];
        for c in 0..3 {
            let a = self.rgb[(y0 * self.w + x0) * 3 + c] as f32;
            let b = self.rgb[(y0 * self.w + x1) * 3 + c] as f32;
            let d = self.rgb[(y1 * self.w + x0) * 3 + c] as f32;
            let e = self.rgb[(y1 * self.w + x1) * 3 + c] as f32;
            p[c] = ((a * (1. - dx) + b * dx) * (1. - dy) + (d * (1. - dx) + e * dx) * dy)
                * (1.0 / 255.0);
        }
        p
    }
    fn transform(&self, m: [f32; 6], n: usize) -> Vec<f32> {
        if let Some(v) = preprocess::warp(&self.rgb, self.w, self.h, m, n) {
            return v;
        }
        self.transform_rust(m, n)
    }
    fn transform_rust(&self, m: [f32; 6], n: usize) -> Vec<f32> {
        let mut v = Vec::with_capacity(n * n * 3);
        for y in 0..n {
            for x in 0..n {
                let x = x as f32;
                let y = y as f32;
                v.extend_from_slice(
                    &self.sample(m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5]),
                );
            }
        }
        v
    }
}
#[derive(Clone)]
struct Palm {
    score: f32,
    rect: [f32; 4],
    kp: [[f32; 2]; 7],
}
struct Side {
    id: u64,
    x: f32,
    y: f32,
    at: f64,
    seen: f64,
    right: bool,
    score: f32,
    presence: f32,
}
// Compare corresponding palm joints in the SAME crop, independently of ROI scale.
// Confidence alone can be high on background objects in both landmark models.

// Keep the assigned side through ambiguous refreshes. The raw score is retained
// separately for diagnostics; a strong opposite observation can correct it.

struct TpuVerifier {
    next_id: u64,
    confirmation: temporal_confirmation::Confirmer,
}
impl TpuVerifier {
    fn new() -> Self {
        Self {
            next_id: 1,
            confirmation: Default::default(),
        }
    }
}
// Anatomical side is part of confirmed track identity. Crop rotation and
// overlap can change classifier output without changing the physical hand.
fn update_tpu_track(
    track: &mut Side,
    wrist: [f32; 2],
    presence: f32,
    raw_side: f32,
    current: f64,
) -> bool {
    if presence < 0.5 {
        return false;
    }
    track.x = wrist[0];
    track.y = wrist[1];
    track.seen = current;
    track.presence = presence;
    track.score = raw_side;
    if presence >= 0.9 {
        track.at = current;
    }
    true
}

fn valid_tpu_geometry(pts: &[f32]) -> bool {
    if pts.len() != 63 || !pts.iter().all(|x| x.is_finite()) {
        return false;
    }
    ((pts[0] - pts[27]).powi(2) + (pts[1] - pts[28]).powi(2)).sqrt() / 224. >= 0.04
}
fn iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.);
    let i = w * h;
    i / (((a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - i).max(1e-9))
}
fn assign(
    wrists: &[[f32; 2]],
    tracks: &[Side],
    gate: f32,
    current: f64,
    recovery: &[bool],
) -> [Option<usize>; 2] {
    // A missed match costs more than the sum of two admissible distances.
    let missing = 3. * gate * gate;
    let choices = |slot: usize| {
        let mut options = vec![(None, missing)];
        if let Some(w) = wrists.get(slot) {
            for (i, t) in tracks.iter().enumerate() {
                let d = (t.x - w[0]).powi(2) + (t.y - w[1]).powi(2);
                let dormant = current - t.seen >= 0.25;
                // Expand only live tracks with disjoint 0.16-radius neighborhoods.
                // Dormant reacquisition keeps its original smaller gate.
                let isolated = tracks.len() == 2
                    && tracks.iter().enumerate().all(|(j, other)| {
                        i == j
                            || (t.x - other.x).powi(2) + (t.y - other.y).powi(2) > 0.32f32.powi(2)
                    });
                let limit = if dormant {
                    0.065
                } else if isolated {
                    gate.max(0.16)
                } else {
                    gate
                };
                if d < limit * limit && (!dormant || recovery[slot]) {
                    options.push((Some(i), d));
                }
            }
        }
        options
    };
    let second = choices(1);
    let mut best = [None, None];
    let mut cost = f32::INFINITY;
    for (a, x) in choices(0) {
        for &(b, y) in &second {
            if a.is_some() && a == b {
                continue;
            }
            if x + y < cost {
                cost = x + y;
                best = [a, b];
            }
        }
    }
    best
}
#[cfg(test)]
#[test]
fn assignment_preserves_both_tracks_when_nearest_choices_collide() {
    let track = |x| Side {
        id: 0,
        x,
        y: 0.,
        seen: 0.,
        at: 0.,
        right: true,
        score: 1.,
        presence: 1.,
    };
    let tracks = [track(0.3), track(0.4)];
    assert_eq!(
        assign(
            &[[0.34, 0.], [0.31, 0.]],
            &tracks,
            0.08,
            0.,
            &[false, false]
        ),
        [Some(1), Some(0)]
    );
    assert_eq!(
        assign(
            &[[0.31, 0.], [0.34, 0.]],
            &tracks,
            0.08,
            0.,
            &[false, false]
        ),
        [Some(0), Some(1)]
    );
}

fn anchors() -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    for (n, count) in [(32, 2), (16, 2), (8, 6)] {
        for y in 0..n {
            for x in 0..n {
                for _ in 0..count {
                    out.push([(x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32]);
                }
            }
        }
    }
    out
}
#[derive(Default)]
struct PalmTracker {
    palms: Vec<Palm>,
    at: f64,
    reuse: u8,
}
#[derive(Default, Clone, Copy)]
struct ReplayStages {
    palms: usize,
    landmarks: usize,
    matches: usize,
}
thread_local! {static STAGES:std::cell::Cell<ReplayStages>=Default::default();}
fn detect(
    img: &Image,
    det: &mut Model,
    land: &mut Model,
    side_model: &mut TpuVerifier,
    cache: &mut Vec<Side>,
    tracker: &mut PalmTracker,
) -> Vec<Value> {
    let frame_time = landmark_outputs::frame_time(img.captured_at, now());
    let scale = 256. / img.w.max(img.h) as f32;
    let nw = (img.w as f32 * scale).round();
    let nh = (img.h as f32 * scale).round();
    let left = ((256. - nw) / 2.).floor();
    let top = ((256. - nh) / 2.).floor();
    let reused = tracker.reuse > 0 && !tracker.palms.is_empty() && frame_time - tracker.at < 0.27;
    let selected = if reused {
        tracker.reuse -= 1;
        tracker.palms.clone()
    } else {
        let input = img.transform(
            [1. / scale, 0., -left / scale, 0., 1. / scale, -top / scale],
            256,
        );
        let outputs = det.run(&input);
        let scores = outputs.iter().find(|v| v.len() == 2944).unwrap();
        let regress = outputs.iter().find(|v| v.len() == 2944 * 18).unwrap();
        let mut candidates = Vec::new();
        for (i, a) in anchors().iter().enumerate() {
            if scores[i] < -0.2006707 {
                continue;
            }
            let score = 1. / (1. + (-scores[i].clamp(-80., 80.)).exp());
            if score < 0.45 {
                continue;
            }
            let r = &regress[i * 18..i * 18 + 18];
            let cx = r[0] / 256. + a[0];
            let cy = r[1] / 256. + a[1];
            let w = r[2] / 256.;
            let h = r[3] / 256.;
            if !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0. || w > 2. || h > 2. {
                continue;
            }
            let mut kp = [[0.; 2]; 7];
            for j in 0..7 {
                kp[j] = [r[4 + j * 2] / 256. + a[0], r[5 + j * 2] / 256. + a[1]]
            }
            candidates.push(Palm {
                score,
                rect: [cx - w / 2., cy - h / 2., cx + w / 2., cy + h / 2.],
                kp,
            });
        }
        // Admit weak proposals alongside a strong palm, or near a recently verified
        // wrist. An isolated weak background proposal should not invoke landmarks.
        if !candidates.iter().any(|p| p.score >= 0.7) {
            let stamp = frame_time;
            candidates.retain(|p| {
                let x = (p.kp[0][0] * 256. - left) / (scale * img.w as f32);
                let y = (p.kp[0][1] * 256. - top) / (scale * img.h as f32);
                cache.iter().any(|c| {
                    stamp - c.seen < 0.2 && (c.x - x).powi(2) + (c.y - y).powi(2) < 0.12f32.powi(2)
                })
            });
        }
        candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut selected: Vec<Palm> = Vec::new();
        // Blend overlapping palm predictions instead of selecting a single noisy anchor.
        while !candidates.is_empty() && selected.len() < 2 {
            let first = candidates.remove(0);
            let mut merged = first.clone();
            let mut weight = first.score;
            for v in &mut merged.rect {
                *v *= weight
            }
            for pt in &mut merged.kp {
                for v in pt {
                    *v *= weight
                }
            }
            candidates.retain(|p| {
                if iou(first.rect, p.rect) <= 0.3 {
                    return true;
                }
                weight += p.score;
                for j in 0..4 {
                    merged.rect[j] += p.rect[j] * p.score
                }
                for j in 0..7 {
                    for k in 0..2 {
                        merged.kp[j][k] += p.kp[j][k] * p.score
                    }
                }
                false
            });
            for v in &mut merged.rect {
                *v /= weight
            }
            for pt in &mut merged.kp {
                for v in pt {
                    *v /= weight
                }
            }
            selected.push(merged);
        }
        tracker.palms = selected.clone();
        tracker.at = frame_time;
        tracker.reuse = if selected.len() == 1 && cache.len() > 1 {
            1
        } else if selected.len() == 2 {
            4
        } else {
            3
        };
        selected
    };
    let expected = selected.len();
    let mut observations = Vec::new();
    for p in selected {
        let [x1, y1, x2, y2] = p.rect;
        let mut cx = ((x1 + x2) / 2. * 256. - left) / scale;
        let mut cy = ((y1 + y2) / 2. * 256. - top) / scale;
        let mut side = ((x2 - x1).max(y2 - y1)) * 256. / scale;
        if side < 10. || side > img.w.max(img.h) as f32 * 3. {
            continue;
        }
        let a = p.kp[0];
        let b = p.kp[2];
        let theta = std::f32::consts::FRAC_PI_2 - (-(b[1] - a[1])).atan2(b[0] - a[0]);
        let (sn, cs) = theta.sin_cos();
        cx += 0.5 * side * sn;
        cy -= 0.5 * side * cs;
        side *= 2.6;
        let f = side / 224.;
        let m = [
            f * cs,
            -f * sn,
            cx - side * cs / 2. + side * sn / 2.,
            f * sn,
            f * cs,
            cy - side * sn / 2. - side * cs / 2.,
        ];
        let out = land.run(&img.transform(m, 224));
        let (pts, display_pts) = landmark_outputs::split(&out);
        let presence = out[1][0];
        let side_score = out[2][0];
        if !presence.is_finite()
            || presence < 0.05
            || !side_score.is_finite()
            || !(0.0..=1.0).contains(&side_score)
            || !valid_tpu_geometry(pts)
        {
            continue;
        }
        let mut xy = [[0f32; 2]; 21];
        for j in 0..21 {
            let x = pts[j * 3];
            let y = pts[j * 3 + 1];
            xy[j] = [
                (m[0] * x + m[1] * y + m[2]) / img.w as f32,
                (m[3] * x + m[4] * y + m[5]) / img.h as f32,
            ];
        }
        let mut display_xy = [[0f32; 2]; 21];
        for j in 0..21 {
            let x = display_pts[j * 3];
            let y = display_pts[j * 3 + 1];
            display_xy[j] = [
                (m[0] * x + m[1] * y + m[2]) / img.w as f32,
                (m[3] * x + m[4] * y + m[5]) / img.h as f32,
            ];
        }
        if !display_xy
            .iter()
            .flatten()
            .all(|v| v.is_finite() && v.abs() < 3.)
        {
            continue;
        }
        if !xy.iter().flatten().all(|v| v.is_finite() && v.abs() < 3.) {
            continue;
        }
        let dist = |i: usize, j: usize| {
            (((display_xy[i][0] - display_xy[j][0]) * img.w as f32).powi(2)
                + ((display_xy[i][1] - display_xy[j][1]) * img.h as f32).powi(2))
            .sqrt()
        };
        let palm = dist(0, 9).max(1.);
        let pinch = (1. - dist(4, 8) / palm / 1.5).clamp(0., 1.);
        // Calibrated on visible open thumbs. Preserve raw pinch calibration near contact.
        let thumb_weight = 0.;
        {
            for axis in 0..2 {
                xy[4][axis] += 0.25 * thumb_weight * (xy[4][axis] - xy[3][axis]);
            }
        }
        observations.push((xy, pinch, presence, p.score, side_score, display_xy));
    }
    let current = frame_time;
    cache.retain(|c| current - c.at < 2.5 && current - c.seen < 0.55);
    let wrists: Vec<_> = observations.iter().map(|o| o.0[0]).collect();
    let gate = if expected == 1 && cache.len() == 1 {
        0.16
    } else {
        0.12
    };
    let recovery: Vec<_> = observations
        .iter()
        .map(|(_, _, presence, palm_score, _, _)| {
            !reused && *presence >= 0.15 && *palm_score >= 0.8
        })
        .collect();
    let matches = assign(&wrists, cache, gate, current, &recovery);
    if reused && (observations.len() != expected || matches[..observations.len()].contains(&None)) {
        tracker.reuse = 0;
        return detect(img, det, land, side_model, cache, tracker);
    }
    STAGES.with(|s| {
        s.set(ReplayStages {
            palms: expected,
            landmarks: observations.len(),
            matches: matches.iter().flatten().count(),
        })
    });
    let mut hands = Vec::new();
    let candidates: Vec<_> = observations
        .iter()
        .zip(matches)
        .map(|(o, found)| {
            if found.is_none() && o.2 >= 0.9 && (o.4 <= 0.2 || o.4 >= 0.8) {
                Some(temporal_confirmation::Candidate {
                    wrist: o.0[0],
                    right: o.4 >= 0.5,
                })
            } else {
                None
            }
        })
        .collect();
    let confirmed = side_model
        .confirmation
        .observe(img.source_id, current, &candidates);
    for (slot, ((xy, pinch, presence, palm_score, side_score, display_xy), found)) in
        observations.into_iter().zip(matches).enumerate()
    {
        let [nx, ny] = xy[0];
        if presence < 0.5 {
            continue;
        }
        let idx = if let Some(i) = found {
            if !update_tpu_track(&mut cache[i], [nx, ny], presence, side_score, current) {
                continue;
            }
            i
        } else if confirmed[slot] {
            let id = side_model.next_id;
            side_model.next_id += 1;
            cache.push(Side {
                id,
                x: nx,
                y: ny,
                at: current,
                seen: current,
                right: side_score >= 0.5,
                score: side_score,
                presence,
            });
            cache.len() - 1
        } else {
            continue;
        };
        let c = &cache[idx];
        let hand = if c.right { "right" } else { "left" };
        let center = [0usize, 5, 9, 13, 17]
            .iter()
            .fold([0f32; 2], |mut sum, &i| {
                sum[0] += display_xy[i][0] / 5.;
                sum[1] += display_xy[i][1] / 5.;
                sum
            });
        hands.push(json!({"confirmation":"tpu_temporal","landmark_model":"mediapipe_int8_224","track_id":c.id,"side":hand,"x":center[0],"y":center[1],"pinch":pinch,"confidence":c.presence,"tpu_presence":presence,"verification_age_ms":(current-c.at)*1000.,"palm_score":palm_score,"landmarks":xy,"_display_landmarks":display_xy,"handedness_score":c.score}));
    }
    if hands.len() < expected {
        tracker.reuse = 0;
        tracker.palms.clear();
        if reused {
            return detect(img, det, land, side_model, cache, tracker);
        }
    }
    let mut hands = hand_duplicates::suppress(hands);
    for hand in &mut hands {
        let object = hand.as_object_mut().unwrap();
        let points = object.remove("_display_landmarks").unwrap();
        object.insert("landmarks".into(), points);
    }
    hands
}
fn request(method: &str, path: &str, body: &[u8]) -> Result<(String, Vec<u8>), String> {
    let mut s =
        TcpStream::connect_timeout(&"127.0.0.1:8765".parse().unwrap(), Duration::from_secs(2))
            .map_err(|e| e.to_string())?;
    s.set_nodelay(true).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(4)))
        .map_err(|e| e.to_string())?;
    write!(s,"{method} {path} HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).map_err(|e|e.to_string())?;
    s.write_all(body).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    s.take(2_200_000)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    let sep = buf
        .windows(4)
        .position(|x| x == b"\r\n\r\n")
        .ok_or("bad HTTP")?;
    let head = String::from_utf8_lossy(&buf[..sep]).to_string();
    if !head.starts_with("HTTP/1.0 200") && !head.starts_with("HTTP/1.1 200") {
        return Err(format!("bad status: {head}"));
    }
    Ok((head, buf[sep + 4..].to_vec()))
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = std::env::var("HOME").unwrap() + "/jarvis-spatial/models/modern-quant/float-heads/";
    let mut det =
        Model::new(&(root.clone() + "palm_detection_builtin_256_integer_quant_edgetpu.tflite"));
    let mut land = Model::new(&(root + "landmark_float_heads_edgetpu.tflite"));
    let mut side_model = TpuVerifier::new();
    let mut cache = Vec::new();
    let mut tracker = PalmTracker::default();
    // Replay timestamped original JPEGs with the same tracker and latest-frame scheduling.
    if args.get(1).map(String::as_str) == Some("--replay") {
        let all_frames = args.get(3).map(String::as_str) == Some("--all");
        let directory = std::path::Path::new(&args[2]);
        let manifest = std::fs::read_to_string(directory.join("pts.txt")).unwrap();
        let times: Vec<f64> = manifest
            .lines()
            .map(|line| line.parse::<f64>().unwrap())
            .collect();
        // Load before starting the replay clock. SD-card reads can stall for hundreds
        // of milliseconds after a frame has already been selected.
        let frames: Vec<Vec<u8>> = (1..=times.len())
            .map(|frame| std::fs::read(directory.join(format!("{frame:06}.jpg"))).unwrap())
            .collect();
        let start = now();
        let mut i = 0;
        while i < times.len() {
            let due = start + times[i] - times[0];
            if !all_frames && now() < due {
                thread::sleep(Duration::from_secs_f64((due - now()).max(0.0)));
            }
            while !all_frames && i + 1 < times.len() && start + times[i + 1] - times[0] <= now() {
                i += 1;
            }
            let data = &frames[i];
            let begin = now();
            let mut img = Image::decode(&data).unwrap();
            img.source_id = (i + 1) as u64;
            img.captured_at = start + times[i] - times[0];
            let hands = detect(
                &img,
                &mut det,
                &mut land,
                &mut side_model,
                &mut cache,
                &mut tracker,
            );
            let completed_pts = now() - start + times[0];
            let stages = STAGES.with(|s| s.get());
            println!(
                "{}",
                json!({"hands":hands,"completed_pts":completed_pts,"started_pts":begin-start+times[0],"palms":stages.palms,"landmarks":stages.landmarks,"matches":stages.matches,"wrists":hands.iter().map(|h|&h["landmarks"][0]).collect::<Vec<_>>(),"frame":i+1,"pts":times[i],"ms":(now()-begin)*1000.,"sides":hands.iter().map(|h|&h["side"]).collect::<Vec<_>>()})
            );
            i += 1;
        }
        return;
    }
    if args.len() > 1 {
        let data = std::fs::read(&args[1]).unwrap();
        let img = Image::decode(&data).unwrap();
        let t = now();
        let mut h = Vec::new();
        for _ in 0..30 {
            h = detect(
                &img,
                &mut det,
                &mut land,
                &mut side_model,
                &mut cache,
                &mut tracker,
            );
            if !h.is_empty() || args.get(2).map(|v| v == "--once").unwrap_or(false) {
                break;
            }
            thread::sleep(Duration::from_millis(30));
        }
        println!("{}", json!({"elapsed_ms":(now()-t)*1000.,"hands":h}));
        return;
    }
    eprintln!("experimental TPU worker started");
    let mut last_capture = 0.0;
    loop {
        let result = (|| -> Result<(), String> {
            let (_, d) = request("GET", "/internal/hands-demand", b"")?;
            let d: Value = serde_json::from_slice(&d).map_err(|e| e.to_string())?;
            if d["requested"] != true {
                thread::sleep(Duration::from_millis(500));
                return Ok(());
            }
            let (head, jpeg) = request("GET", &format!("/frame.jpg?after={}", now()), b"")?;
            let captured = head
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    if k.eq_ignore_ascii_case("X-Captured-Monotonic") {
                        v.trim().parse::<f64>().ok()
                    } else {
                        None
                    }
                })
                .ok_or("no capture timestamp")?;
            if !(0.0..1.0).contains(&(now() - captured)) {
                return Err("stale frame".into());
            }
            if captured <= last_capture {
                thread::sleep(Duration::from_millis(10));
                return Ok(());
            }
            let mut img = Image::decode(&jpeg)?;
            img.source_id = captured.to_bits();
            img.captured_at = captured;
            let hands = detect(
                &img,
                &mut det,
                &mut land,
                &mut side_model,
                &mut cache,
                &mut tracker,
            );
            let elapsed = (now() - captured) * 1000.;
            if elapsed >= 1000. {
                return Err("processing produced stale frame".into());
            }
            let body =
                json!({"captured_at":captured,"elapsed_ms":elapsed,"hands":hands}).to_string();
            request("POST", "/internal/hands", body.as_bytes())?;
            last_capture = captured;
            Ok(())
        })();
        if let Err(e) = result {
            eprintln!("hands worker: {e}");
            thread::sleep(Duration::from_secs(1));
        }
    }
}

#[cfg(test)]
#[test]
fn dormant_track_needs_fresh_evidence_and_a_close_wrist() {
    let track = Side {
        id: 1,
        x: 0.4,
        y: 0.5,
        at: 0.,
        seen: 0.,
        right: true,
        score: 1.,
        presence: 1.,
    };
    let tracks = [track];
    let nearby = [[0.44, 0.5]];
    let far = [[0.50, 0.5]];
    assert_eq!(assign(&nearby, &tracks, 0.12, 0.24, &[false])[0], Some(0));
    assert_eq!(assign(&nearby, &tracks, 0.12, 0.30, &[false])[0], None);
    assert_eq!(assign(&nearby, &tracks, 0.12, 0.30, &[true])[0], Some(0));
    assert_eq!(assign(&far, &tracks, 0.12, 0.30, &[true])[0], None);
}

#[cfg(test)]
#[test]
fn isolated_gate_expands_only_live_and_separated_tracks() {
    let make = |x: f32, gap: f64| Side {
        id: 1,
        x,
        y: 0.,
        at: 0.,
        seen: -gap,
        right: true,
        score: 1.,
        presence: 1.,
    };
    assert_eq!(
        assign(
            &[[0.44, 0.], [0.8, 0.]],
            &[make(0.3, 0.05), make(0.8, 0.05)],
            0.12,
            0.,
            &[false, false]
        ),
        [Some(0), Some(1)]
    );
    assert_eq!(
        assign(
            &[[0.15, 0.], [0.5, 0.]],
            &[make(0.3, 0.05), make(0.5, 0.05)],
            0.12,
            0.,
            &[false, false]
        ),
        [None, Some(1)]
    );
    assert_eq!(
        assign(
            &[[0.44, 0.], [0.8, 0.]],
            &[make(0.3, 0.3), make(0.8, 0.05)],
            0.12,
            0.,
            &[true, true]
        ),
        [None, Some(1)]
    );
}

#[cfg(test)]
#[test]
fn tpu_geometry_rejects_nonfinite_and_degenerate_outputs() {
    let mut p = vec![0.; 63];
    assert!(!valid_tpu_geometry(&p));
    p[28] = 80.;
    assert!(valid_tpu_geometry(&p));
    p[62] = f32::NAN;
    assert!(!valid_tpu_geometry(&p));
    assert!(!valid_tpu_geometry(&[]));
}

#[cfg(test)]
#[test]
fn confirmed_side_is_preserved_across_score_fluctuations() {
    let mut c = Side {
        id: 1,
        x: 0.2,
        y: 0.3,
        at: 1.,
        seen: 1.,
        right: true,
        score: 0.99,
        presence: 0.99,
    };
    for score in [0.95, 0.153, 0.624, 0.853, 0.104, 0.829, 0.067, 0.986] {
        assert!(update_tpu_track(&mut c, [0.4, 0.5], 0.99, score, 2.));
        assert!(c.right);
        assert_eq!(c.score, score);
    }
    assert_eq!((c.x, c.y, c.seen, c.at), (0.4, 0.5, 2., 2.));
    c.right = false;
    update_tpu_track(&mut c, [0.5, 0.5], 0.99, 0.99, 3.);
    assert!(!c.right);
}
#[cfg(test)]
#[test]
fn weak_evidence_cannot_extend_confirmation_and_low_evidence_cannot_move_track() {
    let mut c = Side {
        id: 1,
        x: 0.2,
        y: 0.3,
        at: 1.,
        seen: 1.,
        right: true,
        score: 0.99,
        presence: 0.99,
    };
    assert!(update_tpu_track(&mut c, [0.3, 0.4], 0.7, 0.6, 2.));
    assert_eq!(c.at, 1.);
    assert_eq!(c.seen, 2.);
    assert!(!update_tpu_track(&mut c, [0.8, 0.9], 0.4, 0.1, 3.));
    assert_eq!((c.x, c.y, c.at, c.seen), (0.3, 0.4, 1., 2.));
}
