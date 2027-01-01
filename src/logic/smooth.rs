//! Smoothing of freehand strokes. The ends and sharp corners stay put. A point is averaged by
//! distance along the stroke, so it cannot move further than the radius. The result depends only
//! on the points, so the live stroke and the saved stroke are the same.

type Pt = (f64, f64);

/// Screen px of smoothing radius per strength step.
const PX_PER_STEP: f64 = 0.12;
/// Spacing of the added points, screen px.
const STEP_PX: f64 = 1.5;
/// Upper limit of added points for one stroke.
const MAX_ADDED: f64 = 4000.0;
/// Each side of the angle test, screen px along the stroke.
const ARM_PX: f64 = 10.0;
/// A direction change above this is a corner.
const CORNER_DEG: f64 = 65.0;

fn dist(a: Pt, b: Pt) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Keeps every input point and adds points so that no gap exceeds `step`.
fn densify(pts: &[Pt], step: f64) -> Vec<Pt> {
    let mut out = vec![pts[0]];
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = (dist(a, b) / step).ceil().max(1.0) as usize;
        for k in 1..n {
            let t = k as f64 / n as f64;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
        out.push(b);
    }
    out
}

/// The point at distance `d` along the stroke, clamped to its ends.
fn at(pts: &[Pt], len: &[f64], d: f64) -> Pt {
    let i = len.partition_point(|&l| l < d);
    if i == 0 {
        return pts[0];
    }
    if i >= pts.len() {
        return pts[pts.len() - 1];
    }
    let t = (d - len[i - 1]) / (len[i] - len[i - 1]).max(f64::EPSILON);
    let (a, b) = (pts[i - 1], pts[i]);
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// Indexes that must not move: both ends and the sharpest point of every corner.
fn anchors(pts: &[Pt], len: &[f64], arm: f64) -> Vec<usize> {
    let total = len[len.len() - 1];
    let turn: Vec<f64> = (0..pts.len())
        .map(|i| {
            if len[i] < arm || total - len[i] < arm {
                return 0.0;
            }
            let (a, p, b) = (at(pts, len, len[i] - arm), pts[i], at(pts, len, len[i] + arm));
            let (u, v) = ((p.0 - a.0, p.1 - a.1), (b.0 - p.0, b.1 - p.1));
            (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1).abs().to_degrees()
        })
        .collect();
    let mut cand: Vec<usize> = (0..pts.len()).filter(|&i| turn[i] > CORNER_DEG).collect();
    cand.sort_by(|&a, &b| turn[b].total_cmp(&turn[a]));
    let mut keep = vec![0, pts.len() - 1];
    for i in cand {
        if keep.iter().all(|&k| (len[k] - len[i]).abs() >= arm) {
            keep.push(i);
        }
    }
    keep.sort_unstable();
    keep
}

/// Smooths `pts`, given in image px. `strength` is 0..=100. `unit` is the image px that cover
/// one screen px, so the effect on the hand's jitter is the same at every zoom.
pub fn smooth(pts: &[Pt], strength: i64, unit: f64) -> Vec<Pt> {
    if strength <= 0 || pts.len() < 3 {
        return pts.to_vec();
    }
    let sigma = strength.min(100) as f64 * PX_PER_STEP * unit;
    let raw_len: f64 = pts.windows(2).map(|w| dist(w[0], w[1])).sum();
    if raw_len <= 0.0 {
        return pts.to_vec();
    }
    let dense = densify(pts, (STEP_PX * unit).max(raw_len / MAX_ADDED));
    let mut len = vec![0.0; dense.len()];
    for i in 1..dense.len() {
        len[i] = len[i - 1] + dist(dense[i - 1], dense[i]);
    }
    let keep = anchors(&dense, &len, ARM_PX * unit);
    let mut out = dense.clone();
    for seg in keep.windows(2) {
        let (a, b) = (seg[0], seg[1]);
        // A short run gets a small radius, so dots, ticks and small letters keep their shape.
        let radius = sigma.min((len[b] - len[a]) / 8.0);
        if radius <= 0.0 {
            continue;
        }
        for i in a + 1..b {
            let (lo, hi) = (len[i] - 3.0 * radius, len[i] + 3.0 * radius);
            let first = |d: f64| len.partition_point(|&l| l < d).clamp(a, b + 1);
            let past = |d: f64| len.partition_point(|&l| l <= d).clamp(a, b + 1);
            let (mut x, mut y, mut sum) = (0.0, 0.0, 0.0);
            let mut add = |j: usize, pos: f64, p: Pt| {
                // Each point weighs as much as the stretch of stroke it stands for.
                let span = (len[(j + 1).min(b)] - len[j.saturating_sub(1).max(a)]) / 2.0;
                let d = (pos - len[i]) / radius;
                let w = span * (-0.5 * d * d).exp();
                x += p.0 * w;
                y += p.1 * w;
                sum += w;
            };
            for j in first(lo)..past(hi) {
                add(j, len[j], dense[j]);
            }
            // Past a fixed point the stroke is mirrored through it, so a straight run stays straight.
            let mirror = |m: usize, p: Pt| (2.0 * dense[m].0 - p.0, 2.0 * dense[m].1 - p.1);
            for j in a..past(2.0 * len[a] - lo) {
                add(j, 2.0 * len[a] - len[j], mirror(a, dense[j]));
            }
            for j in first(2.0 * len[b] - hi)..b + 1 {
                add(j, 2.0 * len[b] - len[j], mirror(b, dense[j]));
            }
            if sum > 0.0 {
                out[i] = (x / sum, y / sum);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX: i64 = 100;
    const DEF: i64 = 50;

    /// A line sampled every `step` px with a deterministic jitter of up to `amp` px.
    fn jittery(a: Pt, b: Pt, step: f64, amp: f64) -> Vec<Pt> {
        let n = (dist(a, b) / step).round() as usize;
        let (ux, uy) = ((b.0 - a.0) / dist(a, b), (b.1 - a.1) / dist(a, b));
        (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                let off = if i == 0 || i == n { 0.0 } else { amp * [1.0, -0.4, -1.0, 0.7, 0.2, -0.8][i % 6] };
                (a.0 + (b.0 - a.0) * t - uy * off, a.1 + (b.1 - a.1) * t + ux * off)
            })
            .collect()
    }

    fn rms_from_y(pts: &[Pt], y: f64) -> f64 {
        (pts.iter().map(|p| (p.1 - y).powi(2)).sum::<f64>() / pts.len() as f64).sqrt()
    }

    fn nearest(pts: &[Pt], q: Pt) -> f64 {
        pts.iter().map(|&p| dist(p, q)).fold(f64::MAX, f64::min)
    }

    #[test]
    fn jittery_line_comes_out_straighter() {
        let raw = densify(&jittery((0.0, 100.0), (300.0, 100.0), 6.0, 3.0), 1.5);
        let before = rms_from_y(&raw, 100.0);
        let def = rms_from_y(&smooth(&raw, DEF, 1.0), 100.0);
        let max = rms_from_y(&smooth(&raw, MAX, 1.0), 100.0);
        assert!(def < before * 0.6, "default {def} of {before}");
        assert!(max < before * 0.35, "max {max} of {before}");
    }

    #[test]
    fn corners_stay_sharp() {
        let v = [(0.0, 0.0), (60.0, 120.0), (120.0, 0.0)];
        let z = [(0.0, 0.0), (100.0, 0.0), (0.0, 80.0), (100.0, 80.0)];
        for shape in [&v[..], &z[..]] {
            let mut raw = Vec::new();
            for w in shape.windows(2) {
                raw.extend(jittery(w[0], w[1], 6.0, 1.0));
            }
            raw.dedup();
            for strength in [DEF, MAX] {
                let out = smooth(&raw, strength, 1.0);
                for &c in shape {
                    assert!(nearest(&out, c) < 1.5, "{c:?} at {strength}: {}", nearest(&out, c));
                }
            }
        }
    }

    #[test]
    fn dots_and_ticks_are_not_lost() {
        assert_eq!(smooth(&[(5.0, 5.0)], MAX, 1.0), vec![(5.0, 5.0)]);
        let pair = [(5.0, 5.0), (7.0, 6.0)];
        assert_eq!(smooth(&pair, MAX, 1.0), pair.to_vec());
        let tick = [(0.0, 0.0), (2.0, 3.0), (4.0, 1.0)];
        let out = smooth(&tick, MAX, 1.0);
        assert_eq!((out[0], out[out.len() - 1]), (tick[0], tick[2]));
        assert!(nearest(&out, tick[1]) < 1.6, "{out:?}");
    }

    #[test]
    fn strength_zero_returns_the_input() {
        let raw = jittery((0.0, 0.0), (90.0, 40.0), 9.0, 3.0);
        assert_eq!(smooth(&raw, 0, 1.0), raw);
    }

    #[test]
    fn no_point_strays_past_the_radius_and_ends_stay() {
        let raw = densify(&jittery((0.0, 0.0), (200.0, 50.0), 6.0, 6.0), STEP_PX);
        for strength in [10, DEF, MAX] {
            let out = smooth(&raw, strength, 1.0);
            let radius = strength as f64 * PX_PER_STEP;
            assert_eq!(out.len(), raw.len());
            for (&p, &q) in out.iter().zip(&raw) {
                assert!(dist(p, q) <= radius, "{strength}: {}", dist(p, q));
            }
            assert_eq!((out[0], out[out.len() - 1]), (raw[0], raw[raw.len() - 1]));
        }
    }

    #[test]
    fn point_count_is_bounded() {
        let raw = [(0.0, 0.0), (1e6, 0.0), (1e6, 1e6)];
        assert!(smooth(&raw, DEF, 1.0).len() <= raw.len() + MAX_ADDED as usize);
        let still = [(3.0, 3.0); 5];
        assert_eq!(smooth(&still, DEF, 1.0), still.to_vec());
    }

    #[test]
    fn zoom_scales_the_effect() {
        let raw = jittery((0.0, 0.0), (120.0, 0.0), 6.0, 2.0);
        let half: Vec<Pt> = raw.iter().map(|p| (p.0 / 2.0, p.1 / 2.0)).collect();
        let (a, b) = (smooth(&raw, DEF, 1.0), smooth(&half, DEF, 0.5));
        assert_eq!(a.len(), b.len());
        for (p, q) in a.iter().zip(&b) {
            assert!(dist(*p, (q.0 * 2.0, q.1 * 2.0)) < 1e-6);
        }
    }
}
