//! Drawing assist for pencil strokes, for a shaky hand. The stroke is evened out, runs between
//! sharp corners are pulled towards straight lines or round arcs when they are close to one, and
//! hooks at the ends are cut. Only the part near the pointer may change. A part further behind is
//! settled and stays as it is, also when the pen is lifted.

type Pt = (f64, f64);

// All lengths are screen px at strength 100 unless noted.
/// Spacing of the resampled stroke.
const STEP_PX: f64 = 2.0;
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
const CORNER_DEG: f64 = 63.0;
/// The angle is also measured this many times further out, where waves matter less.
const FAR_ARM: f64 = 1.8;
/// A corner's near angle is at least this share of its far angle.
const SHARPNESS: f64 = 0.75;
/// A point this far behind the pointer is settled, plus the second value at strength 100.
const SETTLE_PX: f64 = 40.0;
const SETTLE_MORE_PX: f64 = 260.0;
/// A corner this far behind the pointer is certain, and everything before it is settled.
const CORNER_SETTLED_PX: f64 = 70.0;
/// Over this length the changing part is eased into the settled one.
const EASE_PX: f64 = 40.0;
/// A line or arc is fitted to at most this much of a run.
const FIT_PX: f64 = 600.0;
/// The settled part grows in steps of this many resampled points.
const SETTLE_EVERY: usize = 4;
/// A stroke longer than this whose ends nearly meet is closed on release.
const CLOSE_PX: f64 = 200.0;
/// Runs shorter than this are never pulled into a line or an arc.
const SMALL_PX: f64 = 60.0;
/// A stroke counts as a circle when it strays from one by less than this share of the radius.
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

#[cfg(test)]
fn length(pts: &[Pt]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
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
            // Waves turn the near angles of a smooth curve and average out further off.
            (near + wide + turn(&soft, i, (3 * arm).min(room))) / 3.0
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

/// The nearest points of `run` on the straight line that fits `over` best.
fn line_fit(over: &[Pt], run: &[Pt]) -> Vec<Pt> {
    let n = over.len() as f64;
    let (cx, cy) = over.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for p in over {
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

/// The nearest points of `run` on the circle that fits `over` best, and its radius. None when
/// `over` is straight.
fn circle_fit(over: &[Pt], run: &[Pt]) -> Option<(Vec<Pt>, f64)> {
    let n = over.len() as f64;
    let (mx, my) = over.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let (mut uu, mut uv, mut vv, mut uz, mut vz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in over {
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

/// One stretch of a run between corners. `over` is the part of the run that lines and arcs are
/// fitted to, and `long` is the length of the run so far. The second value says how much of the
/// stretch is a straight line.
fn tidy(run: &[Pt], over: &[Pt], long: f64, gap: f64, strength: f64, unit: f64) -> (Vec<Pt>, f64) {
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
    if let Some((arc, r)) = circle_fit(over, run) {
        // A flat arc is left alone, since a single wave on a straight side looks like one.
        let turned = gap * (over.len() - 1) as f64 / r;
        let sweep = ((turned - ARC_FROM) / (ARC_FULL - ARC_FROM)).clamp(0.0, 1.0);
        let w = trust(run, &arc, wave / gap, tolerance, ARC_SHARE) * sweep;
        for (p, q) in out.iter_mut().zip(arc) {
            *p = lerp(*p, q, w);
        }
    }
    let line = line_fit(over, run);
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

/// Adds `p` unless it is a tiny step or a short step backwards. Cairo leaves nicks in a curve
/// through those.
fn push_forward(out: &mut Vec<Pt>, p: Pt, short: f64) {
    if out.last().is_some_and(|&b| dist(b, p) < short / 4.0) {
        return;
    }
    if let [.., a, b] = out[..] {
        let back = (b.0 - a.0) * (p.0 - b.0) + (b.1 - a.1) * (p.1 - b.1) < 0.0;
        if back && dist(b, p) < short {
            return;
        }
    }
    out.push(p);
}

/// A stroke being assisted. Points go in one at a time, and the work for each one is bounded, so
/// it does not grow with the stroke. The result depends only on the points, not on their timing.
#[derive(Clone, Debug, Default)]
pub struct Assist {
    strength: f64,
    unit: f64,
    gap: f64,
    /// The last point given, and how far along the stroke the last sample is behind it.
    at: Option<Pt>,
    carry: f64,
    /// Evenly spaced samples of the points given.
    samples: Vec<Pt>,
    /// Samples cut from the start as a hook. Decided once the stroke is long enough.
    head: Option<usize>,
    /// Where the run being drawn starts: the head, then each settled corner.
    run: usize,
    /// Settled results, one for each sample before it.
    done: Vec<Pt>,
    /// The settled results as painted.
    settled: Vec<Pt>,
}

impl Assist {
    /// `strength` is 1..=100. `unit` is the image px that cover one screen px.
    pub fn new(strength: i64, unit: f64) -> Assist {
        let strength = strength.clamp(0, 100) as f64 / 100.0;
        Assist { strength, unit, gap: STEP_PX * unit, ..Assist::default() }
    }

    pub fn push(&mut self, p: Pt) {
        let Some(mut a) = self.at else {
            self.at = Some(p);
            self.samples.push(p);
            return;
        };
        self.at = Some(p);
        let mut left = dist(a, p);
        while self.carry + left >= self.gap {
            let step = self.gap - self.carry;
            a = lerp(a, p, step / left);
            left -= step;
            self.carry = 0.0;
            self.samples.push(a);
            if self.samples.len().is_multiple_of(SETTLE_EVERY) {
                self.settle();
            }
        }
        self.carry += left;
    }

    /// The samples and the pointer itself.
    fn tip(&self) -> Option<Pt> {
        let last = *self.samples.last()?;
        self.at.filter(|&p| dist(p, last) > self.gap * 0.25)
    }

    fn hook(&self) -> f64 {
        HOOK_PX * self.strength * self.unit
    }

    /// The number of samples a point must be behind the pointer to be settled.
    fn behind(&self) -> usize {
        ((SETTLE_PX + SETTLE_MORE_PX * self.strength) * self.unit / self.gap).round() as usize
    }

    fn settle(&mut self) {
        let n = self.samples.len();
        if self.head.is_none() {
            let far = (self.hook() / self.gap).floor() as usize;
            if n < (6 * far).max(1) {
                return;
            }
            let head = cut_hook(&self.samples[..(6 * far).max(1)], self.gap, self.hook());
            self.head = Some(head);
            self.run = head;
        }
        let head = self.head.unwrap_or(0);
        if self.done.is_empty() {
            self.done.extend_from_slice(&self.samples[..head]);
        }
        let from = self.done.len();
        let behind = n.saturating_sub(self.behind());
        let (values, corners) = self.compute(&self.samples, from);
        let passed = (CORNER_SETTLED_PX * self.unit / self.gap) as usize;
        let corner = corners.iter().rfind(|&&c| c + passed < n).map_or(0, |&c| c + 1);
        let upto = behind.max(corner);
        if upto <= from {
            return;
        }
        let short = 2.0 * self.gap;
        for &p in &values[..upto - from] {
            self.done.push(p);
            push_forward(&mut self.settled, p, short);
        }
        if let Some(&c) = corners.iter().rfind(|&&c| c < upto) {
            self.run = self.run.max(c);
        }
    }

    /// The results for `all[from..]`, and the corners found there.
    fn compute(&self, all: &[Pt], from: usize) -> (Vec<Pt>, Vec<usize>) {
        let (gap, unit, s) = (self.gap, self.unit, self.strength);
        let n = all.len();
        let context = ((3.0 * WAVE_PX * s + 2.0 * ARM_PX) * unit / gap) as usize + 2;
        let base = from.saturating_sub(context).max(self.run).min(n - 1);
        let window = &all[base..];
        let found: Vec<usize> = if window.len() > 2 {
            corners(window, gap, unit).iter().map(|&i| i + base).filter(|&i| i > base && i + 1 < n).collect()
        } else {
            Vec::new()
        };
        // Corners behind the settled end are not looked at again.
        let found: Vec<usize> = found.into_iter().filter(|&i| i >= from).collect();
        let mut keep = vec![base];
        keep.extend(&found);
        keep.push(n - 1);
        keep.dedup();
        if keep.len() < 2 {
            return (all[from..].to_vec(), found);
        }
        let fit = (FIT_PX * unit / gap) as usize;
        let parts: Vec<(Vec<Pt>, f64)> = keep
            .windows(2)
            .enumerate()
            .map(|(k, w)| {
                let begin = if k == 0 { self.run.min(w[0]) } else { w[0] };
                let over = &all[w[1].saturating_sub(fit).max(begin)..=w[1]];
                tidy(&all[w[0]..=w[1]], over, gap * (w[1] - begin) as f64, gap, s, unit)
            })
            .collect();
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
            let last = part.len() - 1;
            let (a, b) = (joints[k], joints[k + 1]);
            let lead = (a.0 - part[0].0, a.1 - part[0].1);
            let trail = (b.0 - part[last].0, b.1 - part[last].1);
            for (i, p) in part.iter().enumerate().skip(1) {
                let t = i as f64 / last as f64;
                out.push((p.0 + lead.0 * (1.0 - t) + trail.0 * t, p.1 + lead.1 * (1.0 - t) + trail.1 * t));
            }
        }
        let mut values = out.split_off(from - base);
        // Ease out of the settled end, so the two parts meet without a step.
        if let (Some(&end), true) = (self.done.get(from.wrapping_sub(1)), from > base) {
            let was = out[from - base - 1];
            let off = (end.0 - was.0, end.1 - was.1);
            for (i, p) in values.iter_mut().enumerate() {
                let t = ((i + 1) as f64 * gap / (EASE_PX * unit)).min(1.0);
                let w = (1.0 - t) * (1.0 - t);
                *p = (p.0 + off.0 * w, p.1 + off.1 * w);
            }
        }
        (values, found)
    }

    /// The number of points at the start of `path` that will never change.
    pub fn settled(&self) -> usize {
        self.settled.len()
    }

    /// The assisted stroke. `ended` says the pen is up, which only changes the part near the end.
    pub fn path(&self, ended: bool) -> Vec<Pt> {
        let mut all = self.samples.clone();
        all.extend(self.tip());
        if all.len() < 3 {
            return all;
        }
        let short = 2.0 * self.gap;
        let from = self.done.len().max(self.head.unwrap_or(0));
        let head = match self.head {
            Some(h) => h,
            None => cut_hook(&all, self.gap, self.hook()),
        };
        if ended {
            let mut rev = all.clone();
            rev.reverse();
            let cut = cut_hook(&rev, self.gap, self.hook());
            all.truncate(all.len() - cut.min(all.len() - from.min(all.len()) - 1));
        }
        let from = from.max(head).min(all.len() - 1);
        let mut out = self.settled.clone();
        let values = self.compute(&all, from).0;
        let end = values.last().copied().unwrap_or(all[all.len() - 1]);
        for p in values {
            push_forward(&mut out, p, short);
        }
        // The path reaches its end even when the last step was a tiny one.
        if out.last() != Some(&end) && out.len() > self.settled.len().max(1) {
            out.pop();
            out.push(end);
        }
        // A long stroke whose ends nearly meet is closed, so a circle is not left with a hole.
        // Only the part that can still change bends towards the start.
        let round = |out: &[Pt]| {
            circle_fit(out, out).is_some_and(|(arc, r)| out.iter().zip(arc).all(|(&p, q)| dist(p, q) < ROUND_SHARE * r))
        };
        if ended && self.gap * all.len() as f64 > CLOSE_PX * self.unit && dist(out[0], end) < 2.0 * self.hook() && round(&out) {
            let last = out[out.len() - 1];
            let off = (out[0].0 - last.0, out[0].1 - last.1);
            let mut behind = 0.0;
            let mut next = last;
            for i in (self.settled.len().max(1)..out.len()).rev() {
                behind += dist(out[i], next);
                next = out[i];
                let t = (behind / (EASE_PX * self.unit)).min(1.0);
                let w = (1.0 - t) * (1.0 - t);
                out[i] = (out[i].0 + off.0 * w, out[i].1 + off.1 * w);
            }
        }
        out
    }
}

/// The whole of `pts` assisted, given in image px. `strength` is 0..=100 and 0 returns the input.
#[cfg(test)]
pub fn smooth(pts: &[Pt], strength: i64, unit: f64, ended: bool) -> Vec<Pt> {
    if strength <= 0 || pts.len() < 3 {
        return pts.to_vec();
    }
    let mut assist = Assist::new(strength, unit);
    for &p in pts {
        assist.push(p);
    }
    assist.path(ended)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const DEF: i64 = 60;

    /// Points spaced evenly along `pts`, with both ends kept. The second value is the spacing.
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
        assert!(dist(out[0], out[out.len() - 1]) < 0.5, "not closed");
        // The two ends stay where the hand put them, give or take the waves.
        let radii: Vec<f64> = out[12..out.len() - 12].iter().map(|&p| dist(p, (200.0, 200.0))).collect();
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
    fn a_still_pointer_adds_nothing() {
        let still = [(3.0, 3.0); 5];
        assert_eq!(smooth(&still, DEF, 1.0, true), vec![(3.0, 3.0)]);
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

    fn strokes() -> Vec<Vec<Pt>> {
        let oval: Vec<Pt> =
            (0..=90).map(|i| (300.0 + 220.0 * (i as f64 / 90.0 * TAU).cos(), 200.0 + 110.0 * (i as f64 / 90.0 * TAU).sin())).collect();
        let shapes: [&[Pt]; 5] = [
            &[(0.0, 100.0), (900.0, 150.0)],
            &[(0.0, 0.0), (200.0, 0.0), (200.0, 130.0), (0.0, 130.0), (0.0, 4.0)],
            &[(0.0, 0.0), (130.0, 0.0), (0.0, 120.0), (130.0, 120.0)],
            &circle((200.0, 200.0), 95.0),
            &oval,
        ];
        let mut all: Vec<Vec<Pt>> = shapes.iter().map(|s| shaky(s, 7.0, 2.0)).collect();
        // A fast hand, with events far apart.
        all.push(all[0].iter().copied().step_by(9).collect());
        all
    }

    fn same(a: &[Pt], b: &[Pt]) -> bool {
        a.len() <= b.len() && a.iter().zip(b).all(|(p, q)| (p.0.to_bits(), p.1.to_bits()) == (q.0.to_bits(), q.1.to_bits()))
    }

    /// The furthest any point of `old` from `from` on is from the path `new`.
    fn moved(old: &[Pt], from: usize, new: &[Pt]) -> f64 {
        old[from..].iter().map(|&p| to_path(new, p)).fold(0.0, f64::max)
    }

    #[test]
    fn a_settled_part_never_changes_and_the_rest_moves_little() {
        for raw in strokes() {
            for (strength, unit) in [(25, 1.0), (DEF, 1.0), (100, 1.0), (DEF, 0.25)] {
                // A line or arc may pull the open part as far as the tolerance allows.
                let most = (TOLERANCE_PX * strength as f64 / 100.0).max(20.0) * unit;
                let scaled: Vec<Pt> = raw.iter().map(|p| (p.0 * unit, p.1 * unit)).collect();
                let mut assist = Assist::new(strength, unit);
                let (mut settled, mut last): (Vec<Pt>, Vec<Pt>) = (Vec::new(), Vec::new());
                for &p in &scaled {
                    assist.push(p);
                    let path = assist.path(false);
                    assert!(same(&settled, &path), "the settled part changed at strength {strength}");
                    if last.len() > settled.len() + 1 {
                        let far = moved(&last, settled.len(), &path);
                        assert!(far < most, "the tail moved {far} at strength {strength}");
                    }
                    settled = path[..assist.settled()].to_vec();
                    last = path;
                }
                let released = assist.path(true);
                assert!(same(&settled, &released), "release changed the settled part at strength {strength}");
                let far = moved(&last, settled.len(), &released);
                assert!(far < most, "release moved the tail {far} at strength {strength}");
            }
        }
    }

    #[test]
    fn only_a_short_part_near_the_pointer_can_change() {
        let raw = shaky(&[(0.0, 100.0), (900.0, 150.0)], 7.0, 2.0);
        for (strength, most) in [(25, 140.0), (DEF, 240.0), (100, 350.0)] {
            let mut assist = Assist::new(strength, 1.0);
            for &p in &raw {
                assist.push(p);
            }
            let path = assist.path(false);
            assert!(assist.settled() > 0, "nothing settled");
            let open = length(&path[assist.settled() - 1..]);
            assert!(open < most, "{open} px can still change at strength {strength}");
        }
    }

    #[test]
    fn a_passed_corner_settles_what_came_before_it() {
        let raw = shaky(&[(0.0, 0.0), (150.0, 0.0), (150.0, 120.0)], 3.0, 1.0);
        let mut assist = Assist::new(DEF, 1.0);
        for &p in &raw {
            assist.push(p);
        }
        // The pointer is 120 px past the corner, less than the settling distance.
        let path = assist.path(false);
        assert!(assist.settled() > 0, "nothing settled");
        let far = path[..assist.settled()].iter().map(|p| p.0).fold(0.0, f64::max);
        assert!(far > 140.0, "settled only up to {far}");
    }

    #[test]
    fn the_end_of_a_straightened_line_lies_on_it() {
        // The pen is lifted at the top of a wave.
        let raw: Vec<Pt> = (0..=160).map(|i| (i as f64 * 3.0, 100.0 + 8.0 * (i as f64 * 3.0 / 90.0 * TAU).sin())).collect();
        let raw = &raw[..=158];
        assert!((raw[158].1 - 100.0).abs() > 5.0);
        for ended in [false, true] {
            let out = smooth(raw, DEF, 1.0, ended);
            let end = out[out.len() - 1];
            assert!((end.1 - 100.0).abs() < 4.0, "{end:?}");
        }
    }

    #[test]
    fn an_oval_whose_ends_nearly_meet_is_not_bent_into_a_point() {
        let mut oval: Vec<Pt> =
            (0..=90).map(|i| (220.0 * (i as f64 / 90.0 * TAU).cos(), 110.0 * (i as f64 / 90.0 * TAU).sin())).collect();
        oval.push((222.0, 16.0));
        let out = smooth(&oval, DEF, 1.0, true);
        let (first, last) = (out[0], out[out.len() - 1]);
        assert!(dist(first, last) > 8.0, "closed: {first:?} {last:?}");
    }
}
