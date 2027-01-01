//! Drawing assist for pencil strokes, for a shaky hand. The stroke is evened out, runs between
//! sharp corners become straight lines or round arcs when they are close to one, and hooks at the
//! ends are cut. The result depends only on the points, so the live stroke and the saved stroke
//! differ only by the hook at the far end.

type Pt = (f64, f64);

// All lengths are screen px at strength 100 unless noted.
/// Spacing of the resampled stroke.
const STEP_PX: f64 = 2.0;
/// Upper limit of resampled points for one stroke.
const MAX_POINTS: f64 = 3000.0;
/// Radius that removes hand jitter.
const JITTER_PX: f64 = 8.0;
/// Radius that removes waviness.
const WAVE_PX: f64 = 45.0;
/// How far the result may leave the drawn path.
const TOLERANCE_PX: f64 = 32.0;
/// The tolerance is also at most this share of a run's length past `SMALL_PX`.
const TOLERANCE_SHARE: f64 = 0.2;
/// Longest hook that is cut from an end.
const HOOK_PX: f64 = 18.0;
/// Radius used only to find corners, at every strength.
const CORNER_RADIUS_PX: f64 = 7.0;
/// Each side of the corner angle test, at every strength.
const ARM_PX: f64 = 24.0;
/// A direction change above this is a corner.
const CORNER_DEG: f64 = 55.0;
/// The angle is also measured this many times further out, where waves matter less.
const FAR_ARM: f64 = 1.8;
/// A corner's near angle is at least this share of its far angle.
const SHARPNESS: f64 = 0.75;
/// Runs shorter than this are never pulled into a line or an arc.
const SMALL_PX: f64 = 60.0;
/// A whole stroke is a circle when it strays from one by less than this share of the radius.
const ROUND_SHARE: f64 = 0.16;
/// A line or arc is refused when the evened out stroke leaves it by this share of the tolerance.
const SOFT_SHARE: f64 = 0.35;
/// An arc is a stronger claim than a line, so it has to match closer.
const ARC_SHARE: f64 = 0.22;
/// A run counts as an arc from this many radians of turn, fully at the second value.
const ARC_FROM: f64 = 1.1;
const ARC_FULL: f64 = 1.5;

fn dist(a: Pt, b: Pt) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn lerp(a: Pt, b: Pt, t: f64) -> Pt {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn length(pts: &[Pt]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// Points spaced evenly along the stroke, with both ends kept. The second value is the spacing.
fn resample(pts: &[Pt], step: f64) -> (Vec<Pt>, f64) {
    let total = length(pts);
    let n = (total / step).ceil().max(1.0) as usize;
    let gap = total / n as f64;
    let mut out = vec![pts[0]];
    let (mut i, mut before) = (1, 0.0);
    for k in 1..n {
        let want = k as f64 * gap;
        while i < pts.len() - 1 && before + dist(pts[i - 1], pts[i]) < want {
            before += dist(pts[i - 1], pts[i]);
            i += 1;
        }
        let seg = dist(pts[i - 1], pts[i]).max(f64::EPSILON);
        out.push(lerp(pts[i - 1], pts[i], ((want - before) / seg).clamp(0.0, 1.0)));
    }
    out.push(pts[pts.len() - 1]);
    (out, gap)
}

/// Gaussian average of evenly spaced points. Past an end the run is mirrored through it, so the
/// ends stay put and a straight run stays straight.
fn blur(run: &[Pt], radius: f64) -> Vec<Pt> {
    let last = run.len() as isize - 1;
    let half = ((3.0 * radius) as isize).min(last);
    if half <= 0 {
        return run.to_vec();
    }
    let weights: Vec<f64> = (0..=half).map(|d| (-0.5 * (d as f64 / radius).powi(2)).exp()).collect();
    let total: f64 = weights[0] + 2.0 * weights[1..].iter().sum::<f64>();
    let get = |j: isize| {
        let (end, j) = if j < 0 {
            (run[0], -j)
        } else if j > last {
            (run[last as usize], 2 * last - j)
        } else {
            return run[j as usize];
        };
        let p = run[j as usize];
        (2.0 * end.0 - p.0, 2.0 * end.1 - p.1)
    };
    (0..=last)
        .map(|i| {
            let (mut x, mut y) = (0.0, 0.0);
            for d in -half..=half {
                let (p, w) = (get(i + d), weights[d.unsigned_abs()]);
                x += p.0 * w;
                y += p.1 * w;
            }
            (x / total, y / total)
        })
        .collect()
}

/// Direction change at `i`, measured `arm` points to each side, in degrees.
fn turn(pts: &[Pt], i: usize, arm: usize) -> f64 {
    let (a, p, b) = (pts[i - arm], pts[i], pts[i + arm]);
    let (u, v) = ((p.0 - a.0, p.1 - a.1), (b.0 - p.0, b.1 - p.1));
    (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1).abs().to_degrees()
}

/// Indexes that split the stroke: both ends and the point of every corner.
fn corners(pts: &[Pt], gap: f64, unit: f64) -> Vec<usize> {
    let n = pts.len();
    let arm = ((ARM_PX * unit).min(gap * (n - 1) as f64 / 8.0) / gap).round().max(2.0) as usize;
    let mut keep = vec![0, n - 1];
    if n <= 2 * arm {
        keep.dedup();
        return keep;
    }
    let soft = blur(pts, CORNER_RADIUS_PX * unit / gap);
    let turns: Vec<f64> = (0..n)
        .map(|i| {
            let room = i.min(n - 1 - i);
            if room < arm {
                return 0.0;
            }
            let far = ((arm as f64 * FAR_ARM) as usize).min(room);
            // A corner turns all at once. A bend turns more the further out it is measured.
            let (near, wide) = (turn(&soft, i, arm), turn(&soft, i, far));
            if near < SHARPNESS * wide {
                return 0.0;
            }
            (near + wide) / 2.0
        })
        .collect();
    let mut found: Vec<usize> = (0..n).filter(|&i| turns[i] > CORNER_DEG).collect();
    found.sort_by(|&a, &b| turns[b].total_cmp(&turns[a]));
    let mut taken: Vec<usize> = Vec::new();
    for i in found {
        if taken.iter().any(|&k| k.abs_diff(i) < arm) {
            continue;
        }
        taken.push(i);
        // The tip of the corner is the drawn point furthest from the line across it.
        let (a, b) = (pts[i - arm], pts[i + arm]);
        let off = |k: usize| ((b.0 - a.0) * (pts[k].1 - a.1) - (b.1 - a.1) * (pts[k].0 - a.0)).abs();
        let tip = (i - arm / 2..=i + arm / 2).max_by(|&j, &k| off(j).total_cmp(&off(k))).unwrap_or(i);
        keep.push(tip);
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// Removes a short flick before the stroke turns into its real direction.
fn cut_hook(pts: &[Pt], gap: f64, reach: f64) -> usize {
    let n = pts.len();
    let far = (reach / gap).floor() as usize;
    if far < 2 || (n as f64) < 6.0 * far as f64 {
        return 0;
    }
    let mut best = (70.0, 0);
    for i in 2..=far {
        let (a, p, b) = (pts[0], pts[i], pts[i + far]);
        let (u, v) = ((p.0 - a.0, p.1 - a.1), (b.0 - p.0, b.1 - p.1));
        let angle = (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1).abs().to_degrees();
        if angle > best.0 {
            best = (angle, i);
        }
    }
    best.1
}

/// The nearest point on the straight line that fits `run` best.
fn line_fit(run: &[Pt]) -> Vec<Pt> {
    let n = run.len() as f64;
    let (cx, cy) = run.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for p in run {
        let (x, y) = (p.0 - cx, p.1 - cy);
        xx += x * x;
        xy += x * y;
        yy += y * y;
    }
    let a = 0.5 * (2.0 * xy).atan2(xx - yy);
    let (dx, dy) = (a.cos(), a.sin());
    run.iter()
        .map(|p| {
            let t = (p.0 - cx) * dx + (p.1 - cy) * dy;
            (cx + t * dx, cy + t * dy)
        })
        .collect()
}

/// The nearest point on the circle that fits `run` best. None for a straight run.
fn circle_fit(run: &[Pt]) -> Option<(Vec<Pt>, f64)> {
    let n = run.len() as f64;
    let (mx, my) = run.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let (mut uu, mut uv, mut vv, mut uz, mut vz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in run {
        let (u, v) = (p.0 - mx, p.1 - my);
        let z = u * u + v * v;
        uu += u * u;
        uv += u * v;
        vv += v * v;
        uz += u * z;
        vz += v * z;
    }
    let det = uu * vv - uv * uv;
    if det <= 1e-9 * (uu + vv).powi(2) {
        return None;
    }
    let (a, b) = ((uz * vv - vz * uv) / (2.0 * det), (vz * uu - uz * uv) / (2.0 * det));
    let r = (a * a + b * b + (uu + vv) / n).sqrt();
    let c = (mx + a, my + b);
    let on = run
        .iter()
        .map(|&p| {
            let d = dist(p, c).max(f64::EPSILON);
            (c.0 + (p.0 - c.0) * r / d, c.1 + (p.1 - c.1) * r / d)
        })
        .collect();
    Some((on, r))
}

/// 1 inside the tolerance, falling to 0 at 1.3 times it, so a fit fades in and never pops.
fn fade(off: f64, tolerance: f64) -> f64 {
    ((1.3 * tolerance - off) / (0.3 * tolerance)).clamp(0.0, 1.0)
}

/// How much a fit is trusted. The drawn points may stray up to the tolerance, which covers the
/// waves. With the waves averaged out of both, they must stay much closer, or the shape is
/// something else. Averaging both the same way cancels the shrinking of curves.
fn trust(run: &[Pt], fit: &[Pt], radius: f64, tolerance: f64, share: f64) -> f64 {
    let most = |a: &[Pt], b: &[Pt]| a.iter().zip(b).map(|(&p, &q)| dist(p, q)).fold(0.0, f64::max);
    // The ends stay where they were drawn, so they are left out.
    let skip = (radius as usize).min(run.len() / 4);
    let inner = skip..run.len() - skip;
    let soft = most(&blur(run, radius)[inner.clone()], &blur(fit, radius)[inner]);
    fade(most(run, fit), tolerance) * fade(soft, share * tolerance)
}

/// Evens out a run as far as the tolerance allows at each place.
fn soften(run: &[Pt], gap: f64, jitter: f64, wave: f64, tolerance: f64) -> Vec<Pt> {
    let fine = blur(run, jitter / gap);
    let mut out = fine.clone();
    for radius in [wave / 4.0, wave / 2.0, wave] {
        if radius <= jitter {
            continue;
        }
        let wide = blur(run, radius / gap);
        let off: Vec<f64> = wide.iter().zip(&fine).map(|(&p, &q)| dist(p, q)).collect();
        let near = (radius / gap) as usize;
        let keep: Vec<f64> = (0..run.len())
            .map(|i| {
                let around = &off[i.saturating_sub(near)..(i + near + 1).min(off.len())];
                fade(around.iter().copied().fold(0.0, f64::max), tolerance)
            })
            .collect();
        let keep = blur(&keep.iter().map(|&k| (k, 0.0)).collect::<Vec<_>>(), radius / gap / 2.0);
        for i in 0..run.len() {
            out[i] = lerp(out[i], wide[i], keep[i].0.clamp(0.0, 1.0));
        }
    }
    out
}

/// One run between corners. The second value says how much of it is a straight line.
fn tidy(run: &[Pt], gap: f64, strength: f64, unit: f64) -> (Vec<Pt>, f64) {
    let long = gap * (run.len() - 1) as f64;
    let tolerance = (TOLERANCE_PX * strength * unit).min(TOLERANCE_SHARE * (long - SMALL_PX * unit));
    if run.len() < 4 {
        return (run.to_vec(), 0.0);
    }
    let jitter = (JITTER_PX * strength * unit).min(long / 16.0);
    let wave = (WAVE_PX * strength * unit).min(long / 8.0);
    if tolerance <= 0.0 {
        return (blur(run, jitter / gap), 0.0);
    }
    let mut out = soften(run, gap, jitter, wave, tolerance);
    if let Some((arc, r)) = circle_fit(run) {
        // A flat arc is left alone, since a single wave on a straight side looks like one.
        let sweep = ((long / r - ARC_FROM) / (ARC_FULL - ARC_FROM)).clamp(0.0, 1.0);
        let w = trust(run, &arc, wave / gap, tolerance, ARC_SHARE) * sweep;
        for (p, q) in out.iter_mut().zip(arc) {
            *p = lerp(*p, q, w);
        }
    }
    let line = line_fit(run);
    let straight = trust(run, &line, wave / gap, tolerance, SOFT_SHARE);
    for (p, q) in out.iter_mut().zip(line) {
        *p = lerp(*p, q, straight);
    }
    (out, straight)
}

/// Where the lines through two straight runs cross.
fn crossing(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<Pt> {
    let (r, s) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1));
    let det = r.0 * s.1 - r.1 * s.0;
    (det.abs() > 0.2 * r.0.hypot(r.1) * s.0.hypot(s.1))
        .then(|| lerp(a, b, ((c.0 - a.0) * s.1 - (c.1 - a.1) * s.0) / det))
}

/// Drops tiny steps and short steps that go backwards. Cairo leaves nicks in a curve through them.
fn forward(pts: Vec<Pt>, short: f64) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(pts.len());
    for &p in &pts {
        if out.last().is_some_and(|&b| dist(b, p) < short / 4.0) {
            continue;
        }
        if let [.., a, b] = out[..] {
            let back = (b.0 - a.0) * (p.0 - b.0) + (b.1 - a.1) * (p.1 - b.1) < 0.0;
            if back && dist(b, p) < short {
                continue;
            }
        }
        out.push(p);
    }
    let end = pts[pts.len() - 1];
    if out[out.len() - 1] != end {
        out.pop();
        out.push(end);
    }
    out
}

/// Tidies `pts`, given in image px. `strength` is 0..=100 and 0 returns the input. `unit` is the
/// image px that cover one screen px. `ended` says the pen is up, so the far end is final.
pub fn smooth(pts: &[Pt], strength: i64, unit: f64, ended: bool) -> Vec<Pt> {
    if strength <= 0 || pts.len() < 3 {
        return pts.to_vec();
    }
    let total = length(pts);
    if total <= 0.0 {
        return pts.to_vec();
    }
    let s = strength.min(100) as f64 / 100.0;
    let (mut run, gap) = resample(pts, (STEP_PX * unit).max(total / MAX_POINTS));
    let reach = HOOK_PX * s * unit;
    let head = cut_hook(&run, gap, reach);
    run.drain(..head);
    if ended {
        run.reverse();
        let tail = cut_hook(&run, gap, reach);
        run.drain(..tail);
        run.reverse();
    }
    // A stroke that is one circle has no corners, however much it waves.
    let round = circle_fit(&run).and_then(|(arc, r)| {
        let tolerance = (TOLERANCE_PX * s * unit).min(ROUND_SHARE * r);
        let w = trust(&run, &arc, WAVE_PX * s * unit / gap, tolerance, SOFT_SHARE);
        (w > 0.0 && gap * (run.len() - 1) as f64 > 1.5 * std::f64::consts::PI * r).then_some((arc, w))
    });
    if let Some((arc, w)) = &round {
        if *w >= 1.0 {
            let mut out = forward(arc.clone(), 2.0 * gap);
            // Ends that nearly meet are joined, so a circle is not left with a small hole.
            if dist(out[0], out[out.len() - 1]) < reach {
                out.push(out[0]);
            }
            return out;
        }
    }
    let keep = corners(&run, gap, unit);
    let parts: Vec<(Vec<Pt>, f64)> = keep.windows(2).map(|w| tidy(&run[w[0]..=w[1]], gap, s, unit)).collect();
    if parts.is_empty() {
        return run;
    }
    // Neighbouring runs must meet in one point.
    let mut joints: Vec<Pt> = vec![parts[0].0[0]];
    for pair in parts.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let (end, start) = (a.0[a.0.len() - 1], b.0[0]);
        let mut joint = lerp(end, start, 0.5);
        if a.1 >= 1.0 && b.1 >= 1.0 {
            if let Some(x) = crossing(a.0[0], end, start, b.0[b.0.len() - 1]) {
                if dist(x, joint) <= TOLERANCE_PX * s * unit {
                    joint = x;
                }
            }
        }
        joints.push(joint);
    }
    let tail = &parts[parts.len() - 1].0;
    joints.push(tail[tail.len() - 1]);
    let mut out = vec![joints[0]];
    for (k, (part, _)) in parts.iter().enumerate() {
        let n = part.len() - 1;
        let (from, to) = (joints[k], joints[k + 1]);
        let lead = (from.0 - part[0].0, from.1 - part[0].1);
        let trail = (to.0 - part[n].0, to.1 - part[n].1);
        for (i, p) in part.iter().enumerate().skip(1) {
            let t = i as f64 / n as f64;
            out.push((p.0 + lead.0 * (1.0 - t) + trail.0 * t, p.1 + lead.1 * (1.0 - t) + trail.1 * t));
        }
    }
    if let Some((arc, w)) = round {
        if arc.len() == out.len() {
            for (p, q) in out.iter_mut().zip(arc) {
                *p = lerp(*p, q, w);
            }
        }
    }
    forward(out, 2.0 * gap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const DEF: i64 = 60;

    /// Points along `path` with the faults of a shaky hand: slow waves, jitter and uneven speed.
    fn shaky(path: &[Pt], wave: f64, jitter: f64) -> Vec<Pt> {
        let (d, gap) = resample(path, 1.0);
        let (mut out, mut i, mut k) = (Vec::new(), 0usize, 0usize);
        loop {
            let (a, b) = (d[i.saturating_sub(3)], d[(i + 3).min(d.len() - 1)]);
            let n = dist(a, b).max(1e-9);
            let (nx, ny) = (-(b.1 - a.1) / n, (b.0 - a.0) / n);
            let s = i as f64 * gap;
            let off = wave * ((s / 90.0 * TAU).sin() + 0.35 * (s / 41.0 * TAU + 1.0).sin());
            let (jx, jy) = ([1.0, -0.4, -1.0, 0.7, 0.2, -0.8][k % 6], [-0.6, 0.9, 0.1, -1.0, 0.8, -0.2, 0.5][k % 7]);
            let end = i == 0 || i == d.len() - 1;
            let j = if end { 0.0 } else { jitter };
            out.push((d[i].0 + nx * off + jx * j, d[i].1 + ny * off + jy * j));
            if i == d.len() - 1 {
                return out;
            }
            i = (i + [2, 5, 9, 3, 12, 4, 7][k % 7]).min(d.len() - 1);
            k += 1;
        }
    }

    fn to_path(path: &[Pt], p: Pt) -> f64 {
        path.windows(2)
            .map(|w| {
                let (a, b) = (w[0], w[1]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
                dist(p, lerp(a, b, t))
            })
            .fold(f64::MAX, f64::min)
    }

    /// Mean distance from `ideal`, counted evenly along the stroke.
    fn error(pts: &[Pt], ideal: &[Pt]) -> f64 {
        let (d, _) = resample(pts, 1.0);
        d.iter().map(|&p| to_path(ideal, p)).sum::<f64>() / d.len() as f64
    }

    fn nearest(pts: &[Pt], q: Pt) -> f64 {
        to_path(pts, q)
    }

    fn circle(c: Pt, r: f64) -> Vec<Pt> {
        (0..=90).map(|i| (c.0 + r * (i as f64 / 90.0 * TAU).cos(), c.1 + r * (i as f64 / 90.0 * TAU).sin())).collect()
    }

    #[test]
    fn a_wavy_line_comes_out_straight() {
        let ideal = [(0.0, 100.0), (480.0, 130.0)];
        let raw = shaky(&ideal, 8.0, 2.0);
        let before = error(&raw, &ideal);
        assert!(before > 4.0, "{before}");
        let def = error(&smooth(&raw, DEF, 1.0, true), &ideal);
        assert!(def < before / 4.0, "default {def} of {before}");
        let max = error(&smooth(&raw, 100, 1.0, true), &ideal);
        assert!(max < before / 4.0, "max {max} of {before}");
    }

    #[test]
    fn a_straightened_line_never_steps_back() {
        let raw = shaky(&[(0.0, 100.0), (480.0, 130.0)], 9.0, 3.0);
        for strength in [DEF, 100] {
            let out = smooth(&raw, strength, 1.0, true);
            assert!(out.windows(2).all(|w| w[1].0 > w[0].0 && dist(w[0], w[1]) >= 0.5), "{strength}");
        }
    }

    #[test]
    fn a_wobbly_circle_comes_out_round() {
        let ideal = circle((200.0, 200.0), 95.0);
        let raw = shaky(&ideal, 7.0, 2.0);
        let before = error(&raw, &ideal);
        let out = smooth(&raw, DEF, 1.0, true);
        let after = error(&out, &ideal);
        assert!(after < before / 3.0, "{after} of {before}");
        let radii: Vec<f64> = out.iter().map(|&p| dist(p, (200.0, 200.0))).collect();
        let spread = radii.iter().fold(0.0f64, |m, &r| m.max(r)) - radii.iter().fold(f64::MAX, |m, &r| m.min(r));
        assert!(spread < 8.0, "{spread}");
    }

    #[test]
    fn a_closed_circle_stays_closed() {
        let mut raw = shaky(&circle((200.0, 200.0), 95.0), 5.0, 2.0);
        raw.truncate(raw.len() - 1);
        let out = smooth(&raw, 100, 1.0, true);
        assert!(dist(out[0], out[out.len() - 1]) < 0.5, "{}", dist(out[0], out[out.len() - 1]));
    }

    #[test]
    fn a_wavy_curve_that_is_no_line_or_arc_is_evened_out() {
        // An ellipse fits neither, so only the averaging works on it.
        let ideal: Vec<Pt> =
            (0..=90).map(|i| (300.0 + 220.0 * (i as f64 / 90.0 * TAU).cos(), 200.0 + 110.0 * (i as f64 / 90.0 * TAU).sin())).collect();
        let raw = shaky(&ideal, 7.0, 2.0);
        let (before, after) = (error(&raw, &ideal), error(&smooth(&raw, DEF, 1.0, true), &ideal));
        assert!(after < before * 0.6, "{after} of {before}");
    }

    #[test]
    fn corners_of_deliberate_shapes_stay() {
        let v: &[Pt] = &[(0.0, 0.0), (60.0, 140.0), (120.0, 0.0)];
        let z: &[Pt] = &[(0.0, 0.0), (130.0, 0.0), (0.0, 120.0), (130.0, 120.0)];
        let boxed: &[Pt] = &[(0.0, 0.0), (200.0, 0.0), (200.0, 130.0), (0.0, 130.0), (0.0, 4.0)];
        for shape in [v, z, boxed] {
            let raw = shaky(shape, 4.0, 1.5);
            let out = smooth(&raw, DEF, 1.0, true);
            for &c in &shape[1..shape.len() - 1] {
                assert!(nearest(&out, c) < 8.0, "{c:?} is {} away", nearest(&out, c));
            }
            let (before, after) = (error(&raw, shape), error(&out, shape));
            assert!(after < before * 0.7, "{after} of {before}");
        }
    }

    #[test]
    fn hooks_at_the_ends_are_cut() {
        let mut raw = vec![(6.0, 93.0), (3.0, 97.0)];
        raw.extend((0..=40).map(|i| (i as f64 * 8.0, 100.0)));
        raw.extend([(317.0, 104.0), (313.0, 107.0)]);
        let off = |pts: &[Pt]| pts.iter().map(|p| (p.1 - 100.0).abs()).fold(0.0, f64::max);
        let out = smooth(&raw, DEF, 1.0, true);
        assert!(off(&out) < 1.5, "{}", off(&out));
        // While the pen is down the far end is where the pointer is.
        let live = smooth(&raw, DEF, 1.0, false);
        assert!(off(&live[..live.len() / 2]) < 1.5);
        assert!(live[live.len() - 1].0 < 315.0 && out[out.len() - 1].0 > 317.0, "{:?}", live[live.len() - 1]);
    }

    #[test]
    fn small_writing_keeps_its_loops() {
        // Loops 24 px high, the size of handwriting, drawn with a little shake.
        let ideal: Vec<Pt> = (0..=300)
            .map(|i| {
                let t = i as f64 / 300.0 * 4.0 * TAU;
                (t * 5.0 - 9.0 * t.sin(), 100.0 - 12.0 * (1.0 - t.cos()))
            })
            .collect();
        let raw = shaky(&ideal, 0.8, 0.8);
        let out = smooth(&raw, DEF, 1.0, true);
        assert!(error(&out, &ideal) < 2.0, "{}", error(&out, &ideal));
        let top = out.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        assert!(top < 80.0, "loops shrank to {top}");
    }

    #[test]
    fn dots_and_ticks_are_not_lost() {
        assert_eq!(smooth(&[(5.0, 5.0)], 100, 1.0, true), vec![(5.0, 5.0)]);
        let pair = [(5.0, 5.0), (7.0, 6.0)];
        assert_eq!(smooth(&pair, 100, 1.0, true), pair.to_vec());
        let tick = [(0.0, 0.0), (4.0, 6.0), (10.0, -9.0)];
        let out = smooth(&tick, 100, 1.0, true);
        assert!(nearest(&out, tick[0]) < 1.5 && nearest(&out, tick[1]) < 2.5 && nearest(&out, tick[2]) < 1.5, "{out:?}");
    }

    #[test]
    fn strength_zero_returns_the_input() {
        let raw = shaky(&[(0.0, 0.0), (90.0, 40.0)], 5.0, 2.0);
        assert_eq!(smooth(&raw, 0, 1.0, true), raw);
    }

    #[test]
    fn point_count_is_bounded() {
        let raw = [(0.0, 0.0), (1e6, 0.0), (1e6, 1e6)];
        assert!(smooth(&raw, DEF, 1.0, true).len() <= MAX_POINTS as usize + 2);
        let still = [(3.0, 3.0); 5];
        assert_eq!(smooth(&still, DEF, 1.0, true), still.to_vec());
    }

    #[test]
    fn zoom_scales_the_effect() {
        let corner = [(0.0, 0.0), (300.0, 0.0), (300.0, 200.0)];
        let oval: Vec<Pt> =
            (0..=90).map(|i| (220.0 * (i as f64 / 90.0 * TAU).cos(), 110.0 * (i as f64 / 90.0 * TAU).sin())).collect();
        // A gentle S is too small to be fitted, so only the jitter radius acts on it.
        let small: Vec<Pt> = (0..=30).map(|i| (i as f64 * 2.0, 8.0 * (i as f64 / 30.0 * TAU).sin())).collect();
        for shape in [&corner[..], &oval, &small] {
            let raw = shaky(shape, 6.0, 2.0);
            let half: Vec<Pt> = raw.iter().map(|p| (p.0 / 2.0, p.1 / 2.0)).collect();
            let (a, b) = (smooth(&raw, DEF, 1.0, true), smooth(&half, DEF, 0.5, true));
            assert_eq!(a.len(), b.len());
            for (p, q) in a.iter().zip(&b) {
                assert!(dist(*p, (q.0 * 2.0, q.1 * 2.0)) < 1e-6);
            }
        }
    }
}
