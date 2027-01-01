//! Scripted self-test driver, built only with the `selftest` feature.

use gtk::prelude::*;
use crate::bench;
use crate::logic::palette::parse_hex;
use crate::paint::Tool;
use crate::window::{dump_window, Win};
use gtk::{gdk, glib};
use std::rc::Rc;
use std::time::{Duration, Instant};

fn parse_pts(args: &[&str]) -> Vec<(f64, f64)> {
    args.iter()
        .filter_map(|a| {
            let (x, y) = a.split_once(',')?;
            Some((x.parse().ok()?, y.parse().ok()?))
        })
        .collect()
}

fn key_state(spec: &str) -> (gdk::Key, gdk::ModifierType) {
    let mut st = gdk::ModifierType::empty();
    let mut name = spec;
    while let Some((m, rest)) = name.split_once('+') {
        match m {
            "ctrl" => st |= gdk::ModifierType::CONTROL_MASK,
            "shift" => st |= gdk::ModifierType::SHIFT_MASK,
            _ => break,
        }
        name = rest;
    }
    (gdk::Key::from_name(name).unwrap_or_else(|| panic!("unknown key {name}")), st)
}

thread_local! {
    static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn watch_frames(win: &Rc<Win>) {
    thread_local! {
        static WATCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if !WATCHING.replace(true) {
        if let Some(clock) = win.canvas.frame_clock() {
            clock.connect_after_paint(|_| bench::painted());
        }
    }
}

/// Feeds a stroke at `hz` events per second and reports how long each takes to reach a frame.
fn play(win: &Rc<Win>, name: String, hz: f64, pts: Vec<(f64, f64)>) {
    watch_frames(win);
    bench::reset();
    BUSY.set(true);
    let start = Instant::now();
    let c = win.canvas.clone();
    let i = std::cell::Cell::new(0usize);
    c.test_event(0, pts[0], pts[0]);
    // Set when the pen was lifted and the frame that shows the result is awaited.
    let released = std::cell::Cell::new(None::<Instant>);
    glib::timeout_add_local(Duration::from_millis(1), move || {
        if let Some(t) = released.get() {
            let shown = bench::FRAMES.with(|f| f.borrow().latency.first().copied());
            if shown.is_none() && t.elapsed() < Duration::from_secs(5) {
                return glib::ControlFlow::Continue;
            }
            eprintln!("bench: {name} release_frame {:.1}", shown.unwrap_or(f64::NAN));
            BUSY.set(false);
            return glib::ControlFlow::Break;
        }
        let due = |k: usize| start + Duration::from_secs_f64(k as f64 / hz);
        // Events that came due while a frame was being drawn arrive together, as with real input.
        let mut k = i.get();
        while k + 1 < pts.len() && due(k + 1) <= Instant::now() {
            k += 1;
            bench::FRAMES.with(|f| f.borrow_mut().due.push(due(k)));
            c.test_event(1, pts[k], pts[0]);
        }
        i.set(k);
        if k + 1 < pts.len() {
            return glib::ControlFlow::Continue;
        }
        if bench::FRAMES.with(|f| f.borrow().latency.len()) + 1 < pts.len() {
            return glib::ControlFlow::Continue;
        }
        bench::FRAMES.with(|f| {
            let f = f.borrow();
            eprintln!("bench: {name} events {} frames {}", pts.len(), f.painted);
            for (what, v) in [
                ("latency", &f.latency),
                ("wait", &f.wait),
                ("smoothing", &f.smooth),
                ("overlay", &f.overlay),
                ("snapshot", &f.snapshot),
                ("render", &f.render),
            ] {
                eprintln!("bench: {name} {what} {}", bench::stat(v));
            }
        });
        bench::reset();
        let t = Instant::now();
        bench::FRAMES.with(|f| f.borrow_mut().due.push(t));
        c.test_event(2, pts[k], pts[0]);
        eprintln!("bench: {name} release_call {:.1}", t.elapsed().as_secs_f64() * 1000.0);
        released.set(Some(t));
        glib::ControlFlow::Continue
    });
}

/// Runs `step` before each of `n` frames and reports the time from the change to the painted frame.
fn sweep(win: &Rc<Win>, name: String, n: u32, step: impl Fn(&Rc<Win>, u32) + 'static) {
    watch_frames(win);
    bench::reset();
    BUSY.set(true);
    let w = win.clone();
    let done = std::cell::Cell::new(0u32);
    let first = std::cell::Cell::new(0.0);
    let worker = std::cell::Cell::new(Instant::now());
    glib::timeout_add_local(Duration::from_millis(1), move || {
        let painted = bench::FRAMES.with(|f| f.borrow().painted);
        if painted < done.get() && worker.get().elapsed() < Duration::from_secs(5) {
            return glib::ControlFlow::Continue;
        }
        if done.get() < n {
            let t = Instant::now();
            bench::FRAMES.with(|f| f.borrow_mut().due.push(t));
            step(&w, done.get());
            if done.get() == 0 {
                first.set(t.elapsed().as_secs_f64() * 1000.0);
            }
            worker.set(t);
            done.set(done.get() + 1);
            w.canvas.queue_draw();
            return glib::ControlFlow::Continue;
        }
        bench::FRAMES.with(|f| {
            let f = f.borrow();
            for (what, v) in [("frame", &f.latency), ("snapshot", &f.snapshot), ("upload", &f.upload), ("render", &f.render)] {
                eprintln!("bench: {name} {what} {}", bench::stat(v));
            }
        });
        BUSY.set(false);
        glib::ControlFlow::Break
    });
}

fn exec(win: &Rc<Win>, line: &str) -> u64 {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let c = &win.canvas;
    match parts.first().copied() {
        Some("wait") => return parts[1].parse().unwrap_or(0),
        Some("tool") => {
            let t = match parts[1] {
                "pen" => Tool::Pen,
                "hl" => Tool::Hl,
                "text" => Tool::Text,
                "select" => Tool::Select,
                "line" => Tool::Line,
                "ellipse" => Tool::Ellipse,
                "tri" => Tool::Tri,
                "pick" => Tool::Pick,
                _ => Tool::Rect,
            };
            win.choose_tool(t);
        }
        Some("drag") => {
            let ctrl = parts.contains(&"ctrl");
            let shift = parts.contains(&"shift");
            c.test_drag(&parse_pts(&parts[1..]), ctrl, shift);
        }
        Some("hold") => {
            let ctrl = parts.contains(&"ctrl");
            let shift = parts.contains(&"shift");
            c.test_drag_hold(&parse_pts(&parts[1..]), ctrl, shift);
        }
        Some("nav") => win.navigate(parts[1].parse().unwrap_or(1)),
        Some("where") => {
            let p = win.path.borrow().clone().unwrap_or_default();
            eprintln!("selftest: open {}", p.file_name().unwrap_or_default().to_string_lossy());
        }
        Some("listorder") => {
            let cur = win.path.borrow().clone().unwrap_or_default();
            let t = std::time::Instant::now();
            let l = crate::dirorder::list_images(&cur);
            eprintln!("selftest: list {} files in {:?}", l.len(), t.elapsed());
            if parts.contains(&"names") {
                let n: Vec<_> = l.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
                eprintln!("selftest: order {}", n.join(" | "));
            }
        }
        Some("release") => c.test_release(),
        // play <name> <events per second> x,y ...
        Some("play") => play(win, parts[1].into(), parts[2].parse().unwrap_or(125.0), parse_pts(&parts[3..])),
        // pan <name> <scale> <frames>
        Some("pan") => {
            let scale: f64 = parts[2].parse().unwrap_or(0.0);
            win.canvas.test_view(scale, 0.0, 0.0);
            sweep(win, parts[1].into(), parts[3].parse().unwrap_or(30), |w, i| {
                let d = if (i / 10) % 2 == 0 { -37.0 } else { 37.0 };
                w.canvas.test_view(-1.0, d, d);
            });
        }
        // zoom <name> <from> <to> <frames>
        Some("zoom") => {
            let (a, b): (f64, f64) = (parts[2].parse().unwrap_or(0.25), parts[3].parse().unwrap_or(4.0));
            let n: u32 = parts[4].parse().unwrap_or(30);
            sweep(win, parts[1].into(), n, move |w, i| {
                w.canvas.test_view(a * (b / a).powf(i as f64 / (n - 1) as f64), 0.0, 0.0);
            });
        }
        // op <name> <undo|redo|next|prev>: time of the call, then of the frame that shows it
        Some("op") => {
            let what = parts[2].to_string();
            let name = parts[1].to_string();
            sweep(win, name.clone(), 1, move |w, _| {
                let t = Instant::now();
                match what.as_str() {
                    "undo" => w.canvas.do_undo(),
                    "redo" => w.canvas.do_redo(),
                    "prev" => w.navigate(-1),
                    _ => w.navigate(1),
                }
                eprintln!("bench: {name} call {:.1}", t.elapsed().as_secs_f64() * 1000.0);
            });
        }
        Some("savetime") => {
            let t = Instant::now();
            win.save_if_changed();
            eprintln!("bench: {} save {:.1}", parts[1], t.elapsed().as_secs_f64() * 1000.0);
        }
        Some("mem") => {
            let (now, peak) = bench::memory();
            eprintln!("bench: {} memory now {now} MB peak {peak} MB", parts[1]);
        }
        Some("text") => {
            let p = parse_pts(&parts[1..2])[0];
            c.test_text(p, &parts[2..].join(" ").replace("\\n", "\n"));
        }
        Some("key") => {
            let (k, st) = key_state(parts[1]);
            win.on_key(k, st);
        }
        Some("color") => {
            if let Some(rgb) = parse_hex(parts[1]) {
                win.set_color(rgb);
            }
        }
        Some("size") => {
            let v: i64 = parts[2].parse().unwrap_or(5);
            win.set_size(parts[1], v);
        }
        Some("gshot") => {
            let _ = std::process::Command::new("grim").arg(parts[1]).status();
        }
        Some("shot") => dump_window(&win.window, parts[1]),
        Some("exec") => {
            let cmd = line.trim_start().strip_prefix("exec").unwrap_or("").trim();
            match std::process::Command::new("sh").args(["-c", &format!("{{ {cmd}\n}} 1>&2")]).status() {
                Ok(st) => eprintln!("selftest: exec exit {}", st.code().unwrap_or(-1)),
                Err(e) => eprintln!("selftest: exec failed {e}"),
            }
        }
        Some("save") => win.save_if_changed(),
        Some("savedialog") => {
            win.save(None);
        }
        Some("copy") => win.copy_image(),
        Some("click") => win.test_click(parts[1]),
        Some("focus") => win.test_focus(),
        Some("state") => win.test_state(),
        Some("style") => {
            let m = if parts[1] == "dark" { adw::ColorScheme::ForceDark } else { adw::ColorScheme::ForceLight };
            adw::StyleManager::default().set_color_scheme(m);
        }
        Some("edges") => win.test_edges(),
        Some("wheel") => win.test_palette_wheel(parts[1].parse().unwrap_or(1.0)),
        Some("popover") => win.test_popover(parts[1]),
        Some("trash") => win.trash(),
        Some("commit") => c.commit_text(),
        Some("quit") => std::process::exit(0),
        _ => eprintln!("selftest: unknown command {line}"),
    }
    0
}

pub fn run(win: Rc<Win>, script: String) {
    let cmds: Rc<Vec<String>> =
        Rc::new(script.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect());
    step(win, cmds, 0);
}

fn step(win: Rc<Win>, cmds: Rc<Vec<String>>, i: usize) {
    if BUSY.get() {
        glib::timeout_add_local_once(Duration::from_millis(50), move || step(win, cmds, i));
        return;
    }
    if i >= cmds.len() {
        return;
    }
    let extra = exec(&win, &cmds[i]);
    glib::timeout_add_local_once(Duration::from_millis(250 + extra), move || step(win, cmds, i + 1));
}
