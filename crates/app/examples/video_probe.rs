//! Measures live video in a real Rune window, then prints one line and exits.
//!
//! `video_probe synthetic`: 1920x1080 NV12 frames from memory at 60 a second, as a decoder gives.
//! `video_probe capture`: this computer's first display, captured at up to 60 a second. The window
//! shows itself, so the picture never stands still.

use rune::native_surface::{ByteFrame, synthetic};
use rune::{
    AppSpec, Cx, El, NativeSurface, ScreenCapture, ScreenCaptureConfig, ScreenListOptions,
    ScreenSource, ScreenTarget, SurfaceFit, Waker, el,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const WARM_UP: Duration = Duration::from_secs(3);
const MEASURE: Duration = Duration::from_secs(15);
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);

#[derive(Default)]
struct Seen {
    pushed: HashMap<u64, Instant>,
    /// First time each source frame was finished by the graphics card.
    shown: HashMap<u64, Instant>,
    gpu_ms: Vec<f64>,
}

struct Probe {
    surface: NativeSurface,
    capture: Option<ScreenCapture>,
    seen: Arc<Mutex<Seen>>,
}

fn capturing() -> bool {
    match std::env::args().nth(1).as_deref() {
        Some("capture") => true,
        Some("synthetic") => false,
        _ => {
            eprintln!("usage: video_probe synthetic|capture");
            std::process::exit(2);
        }
    }
}

fn start() -> Probe {
    let capture = capturing().then(|| {
        let (send, receive) = mpsc::channel();
        ScreenSource::list(
            ScreenListOptions::new().include_windows(false),
            move |found| {
                send.send(found).ok();
            },
        );
        let displays = receive
            .recv_timeout(Duration::from_secs(5))
            .expect("list of displays");
        let display = displays.first().expect("a display");
        println!("display {:?} {:?}", display.title(), display.size_px());
        let config = ScreenCaptureConfig::new().fps(60).exclude_self(false);
        ScreenCapture::start(ScreenTarget::source(display.id()), config).expect("capture starts")
    });
    let surface = capture
        .as_ref()
        .map_or_else(NativeSurface::new, |c| c.surface().clone());
    Probe {
        surface,
        capture,
        seen: Arc::default(),
    }
}

fn setup(probe: &mut Probe, wake: Waker) {
    probe.surface.set_waker(wake);
    let seen = probe.seen.clone();
    probe.surface.set_observer(Arc::new(move |t| {
        if t.completed_at.is_none() {
            return;
        }
        let mut seen = seen.lock().unwrap();
        seen.shown.entry(t.frame_id).or_insert_with(Instant::now);
        if let (Some(a), Some(b)) = (t.gpu_start_seconds, t.gpu_end_seconds) {
            seen.gpu_ms.push((b - a) * 1000.0);
        }
    }));
    let (surface, seen) = (probe.surface.clone(), probe.seen.clone());
    let capture = probe.capture.clone();
    std::thread::spawn(move || {
        let begin = Instant::now();
        if capture.is_some() {
            std::thread::sleep(WARM_UP + MEASURE);
        } else {
            produce(&surface, &seen, begin);
        }
        report(
            &surface,
            capture.as_ref(),
            &seen.lock().unwrap(),
            begin + WARM_UP,
        );
    });
}

fn produce(surface: &NativeSurface, seen: &Mutex<Seen>, begin: Instant) {
    let frames: Vec<ByteFrame> = (0..4).map(|i| synthetic(1920, 1080, i)).collect();
    let mut due = Instant::now();
    for id in 1.. {
        if begin.elapsed() >= WARM_UP + MEASURE {
            return;
        }
        let f = &frames[id as usize % frames.len()];
        let copy = ByteFrame::new(f.width, f.height, f.format, f.color, f.planes.clone());
        seen.lock().unwrap().pushed.insert(id, Instant::now());
        surface.push_bytes(copy, id).expect("a valid frame");
        due += FRAME;
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
    }
}

fn percentile(mut values: Vec<f64>, p: f64) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    values
        .get((values.len() as f64 * p) as usize)
        .copied()
        .unwrap_or(f64::NAN)
}

fn report(surface: &NativeSurface, capture: Option<&ScreenCapture>, seen: &Seen, from: Instant) {
    let mut shown: Vec<_> = seen.shown.iter().filter(|(_, at)| **at >= from).collect();
    shown.sort_unstable_by_key(|(_, at)| **at);
    let gaps: Vec<f64> = shown
        .windows(2)
        .map(|w| (*w[1].1 - *w[0].1).as_secs_f64() * 1000.0)
        .collect();
    let delay: Vec<f64> = shown
        .iter()
        .filter_map(|(id, at)| Some((**at - *seen.pushed.get(id)?).as_secs_f64() * 1000.0))
        .collect();
    let pushed = seen.pushed.values().filter(|at| **at >= from).count();
    println!(
        "distinct frames drawn {} ({:.1}/s), pushed {pushed}",
        shown.len(),
        shown.len() as f64 / MEASURE.as_secs_f64()
    );
    println!(
        "gap ms p50 {:.1} p95 {:.1} max {:.1}",
        percentile(gaps.clone(), 0.5),
        percentile(gaps.clone(), 0.95),
        percentile(gaps, 0.9999)
    );
    println!(
        "push to drawn ms p50 {:.1} p95 {:.1}",
        percentile(delay.clone(), 0.5),
        percentile(delay, 0.95)
    );
    println!(
        "gpu ms p50 {:.2} p95 {:.2} samples {}",
        percentile(seen.gpu_ms.clone(), 0.5),
        percentile(seen.gpu_ms.clone(), 0.95),
        seen.gpu_ms.len()
    );
    println!(
        "surface error {:?}, capture error {:?}",
        surface.last_error(),
        capture.and_then(ScreenCapture::last_error)
    );
    std::process::exit(i32::from(shown.is_empty()));
}

fn view(probe: &Probe, _: &mut Cx<Probe>) -> El {
    el().key("video")
        .w_full()
        .h_full()
        .native_surface(&probe.surface, SurfaceFit::Fit)
}

fn main() {
    rune::run(AppSpec {
        setup: Some(setup),
        ..AppSpec::new("Video probe", (960.0, 540.0), start, view)
    });
}
