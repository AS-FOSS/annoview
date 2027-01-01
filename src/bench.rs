//! Timing probes for the scripted self-test, built only with the `selftest` feature.

use std::cell::RefCell;
use std::time::Instant;

#[derive(Default)]
pub struct Frames {
    /// Events that no finished frame shows yet, by the time each was due.
    pub due: Vec<Instant>,
    /// Events the frame being drawn shows.
    drawn: Vec<Instant>,
    draw_start: Option<Instant>,
    draw_end: Option<Instant>,
    pub latency: Vec<f64>,
    pub smooth: Vec<f64>,
    pub snapshot: Vec<f64>,
    pub render: Vec<f64>,
    pub wait: Vec<f64>,
    pub upload: Vec<f64>,
    pub overlay: Vec<f64>,
    pub painted: u32,
}

thread_local! {
    pub static FRAMES: RefCell<Frames> = RefCell::new(Frames::default());
}

fn ms(a: Instant, b: Instant) -> f64 {
    b.saturating_duration_since(a).as_secs_f64() * 1000.0
}

pub fn draw_begins() {
    FRAMES.with(|f| {
        let f = &mut *f.borrow_mut();
        let now = Instant::now();
        f.draw_start = Some(now);
        f.drawn.append(&mut f.due);
        f.wait.extend(f.drawn.iter().map(|&t| ms(t, now)));
    });
}

pub fn smoothing_took(since: Instant) {
    FRAMES.with(|f| f.borrow_mut().smooth.push(ms(since, Instant::now())));
}

pub fn uploaded(since: Instant) {
    FRAMES.with(|f| f.borrow_mut().upload.push(ms(since, Instant::now())));
}

pub fn overlay_took(since: Instant) {
    FRAMES.with(|f| f.borrow_mut().overlay.push(ms(since, Instant::now())));
}

pub fn draw_ends() {
    FRAMES.with(|f| {
        let f = &mut *f.borrow_mut();
        let now = Instant::now();
        if let Some(s) = f.draw_start {
            f.snapshot.push(ms(s, now));
        }
        f.draw_end = Some(now);
    });
}

/// Called after the frame clock painted: the frame with the drawn events is submitted.
pub fn painted() {
    FRAMES.with(|f| {
        let f = &mut *f.borrow_mut();
        let now = Instant::now();
        let Some(end) = f.draw_end.take() else { return };
        f.painted += 1;
        f.render.push(ms(end, now));
        let shown = std::mem::take(&mut f.drawn);
        f.latency.extend(shown.iter().map(|&t| ms(t, now)));
    });
}

pub fn reset() {
    FRAMES.with(|f| *f.borrow_mut() = Frames::default());
}

pub fn stat(v: &[f64]) -> String {
    if v.is_empty() {
        return "none".into();
    }
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    format!("median {:.1} p95 {:.1} max {:.1}", v[v.len() / 2], v[v.len() * 95 / 100], v[v.len() - 1])
}

/// Resident memory now and at its peak, in MB.
pub fn memory() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let get = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
            .map_or(0, |kb| kb / 1024)
    };
    (get("VmRSS:"), get("VmHWM:"))
}
