//! Line tool maths: soft snapping to axes and diagonals, and clipping an infinite line to a rectangle.

/// Angle tolerance in degrees for soft snapping.
pub const SNAP_TOL_DEG: f64 = 4.0;
/// Drags shorter than this many screen px are not soft-snapped, because the angle is noise.
pub const SNAP_MIN_PX: f64 = 8.0;

/// Snaps the end point `p` of a line starting at `p0` to the nearest multiple of 45 degrees.
/// Returns the new end point, or `None` when the angle is outside `tol_deg` or the drag is
/// shorter than `min_len`. The pointer is projected onto the axis. Horizontal and vertical results
/// have exactly equal coordinates. Diagonal offsets are equal up to float rounding of the sum.
pub fn soft_snap(p0: (f64, f64), p: (f64, f64), min_len: f64, tol_deg: f64) -> Option<(f64, f64)> {
    let (dx, dy) = (p.0 - p0.0, p.1 - p0.1);
    if dx.hypot(dy) < min_len || dx.hypot(dy) == 0.0 {
        return None;
    }
    let ang = dy.atan2(dx).to_degrees();
    let k = (ang / 45.0).round();
    if (ang - k * 45.0).abs() > tol_deg {
        return None;
    }
    let k = (k as i32).rem_euclid(8);
    Some(match k {
        0 | 4 => (p.0, p0.1),
        2 | 6 => (p0.0, p.1),
        _ => {
            let d = (dx.abs() + dy.abs()) / 2.0;
            (p0.0 + d.copysign(dx), p0.1 + d.copysign(dy))
        }
    })
}

/// True when the segment is horizontal, vertical or a 45 degree diagonal, within float noise.
pub fn on_axis(p0: (f64, f64), p1: (f64, f64)) -> bool {
    let (dx, dy) = ((p1.0 - p0.0).abs(), (p1.1 - p0.1).abs());
    let eps = 1e-9 * dx.max(dy);
    dx.max(dy) > 0.0 && (dx <= eps || dy <= eps || (dx - dy).abs() <= eps)
}

/// Clips the infinite line through `a` and `b` to the rectangle `(x, y, w, h)`.
/// Returns `None` for coincident points or a line that misses the rectangle.
pub fn clip_line(a: (f64, f64), b: (f64, f64), r: (f64, f64, f64, f64)) -> Option<((f64, f64), (f64, f64))> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    if dx == 0.0 && dy == 0.0 {
        return None;
    }
    let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
    let sides = [(-dx, a.0 - r.0), (dx, r.0 + r.2 - a.0), (-dy, a.1 - r.1), (dy, r.1 + r.3 - a.1)];
    for (pp, q) in sides {
        if pp == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / pp;
            if pp < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    if t0 > t1 {
        return None;
    }
    Some(((a.0 + t0 * dx, a.1 + t0 * dy), (a.0 + t1 * dx, a.1 + t1 * dy)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const O: (f64, f64) = (100.0, 100.0);

    fn at(deg: f64, len: f64) -> (f64, f64) {
        let r = deg.to_radians();
        (O.0 + len * r.cos(), O.1 + len * r.sin())
    }

    fn snap(p: (f64, f64)) -> Option<(f64, f64)> {
        soft_snap(O, p, 8.0, SNAP_TOL_DEG)
    }

    #[test]
    fn eight_directions_snap_exactly() {
        let want = [
            (0.0, (150.0, 100.0)),
            (90.0, (100.0, 150.0)),
            (180.0, (50.0, 100.0)),
            (-90.0, (100.0, 50.0)),
        ];
        for (deg, w) in want {
            let q = snap(at(deg + 2.0, 50.0)).expect("snap");
            // Axis snaps keep the pointer coordinate along the axis and the start on the other.
            if deg == 0.0 || deg == 180.0 {
                assert_eq!(q.1, w.1, "{deg}");
                assert_eq!(q.0, at(deg + 2.0, 50.0).0);
            } else {
                assert_eq!(q.0, w.0, "{deg}");
                assert_eq!(q.1, at(deg + 2.0, 50.0).1);
            }
        }
        for (deg, sx, sy) in [(45.0, 1.0, 1.0), (135.0, -1.0, 1.0), (-45.0, 1.0, -1.0), (-135.0, -1.0, -1.0)] {
            let p = at(deg + 3.0, 60.0);
            let q = snap(p).expect("snap");
            let (dx, dy) = (q.0 - O.0, q.1 - O.1);
            assert_eq!(dx.signum(), sx, "{deg}");
            assert_eq!(dy.signum(), sy, "{deg}");
            assert!((dx.abs() - dy.abs()).abs() < 1e-9, "{deg}");
        }
    }

    #[test]
    fn horizontal_and_vertical_have_no_residue() {
        assert_eq!(snap((230.7, 103.1)).expect("h").1, 100.0);
        assert_eq!(snap((97.3, 231.9)).expect("v").0, 100.0);
        assert_eq!(snap((-30.2, 98.0)).expect("h").1, 100.0);
        assert_eq!(snap((101.0, -80.0)).expect("v").0, 100.0);
    }

    #[test]
    fn tolerance_edges() {
        for base in [0.0, 45.0, 90.0, 135.0, 180.0, -45.0, -90.0, -135.0] {
            for sign in [-1.0, 1.0] {
                assert!(snap(at(base + sign * 3.9, 80.0)).is_some(), "inside {base} {sign}");
                assert!(snap(at(base + sign * 4.1, 80.0)).is_none(), "outside {base} {sign}");
            }
        }
    }

    #[test]
    fn short_drags_are_free() {
        assert!(snap(at(1.0, 7.9)).is_none());
        assert!(snap(at(1.0, 8.1)).is_some());
        assert!(soft_snap(O, O, 0.0, SNAP_TOL_DEG).is_none());
    }

    #[test]
    fn on_axis_detects_snapped_lines() {
        assert!(on_axis(O, (150.0, 100.0)));
        assert!(on_axis(O, (100.0, 20.0)));
        assert!(on_axis(O, (140.0, 60.0)));
        assert!(!on_axis(O, (150.0, 101.0)));
        assert!(!on_axis(O, O));
    }

    const R: (f64, f64, f64, f64) = (0.0, 0.0, 200.0, 100.0);

    #[test]
    fn clip_horizontal() {
        assert_eq!(clip_line((50.0, 40.0), (60.0, 40.0), R), Some(((0.0, 40.0), (200.0, 40.0))));
    }

    #[test]
    fn clip_vertical() {
        assert_eq!(clip_line((50.0, 40.0), (50.0, 10.0), R), Some(((50.0, 100.0), (50.0, 0.0))));
    }

    #[test]
    fn clip_diagonal() {
        let (a, b) = clip_line((10.0, 10.0), (20.0, 20.0), R).expect("hit");
        assert_eq!(a, (0.0, 0.0));
        assert_eq!(b, (100.0, 100.0));
    }

    #[test]
    fn clip_misses() {
        assert_eq!(clip_line((0.0, 150.0), (10.0, 150.0), R), None);
        assert_eq!(clip_line((300.0, 0.0), (300.0, 10.0), R), None);
        assert_eq!(clip_line((300.0, 0.0), (310.0, 10.0), R), None);
        assert_eq!(clip_line((5.0, 5.0), (5.0, 5.0), R), None);
    }
}
