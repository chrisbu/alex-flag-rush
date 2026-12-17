use crate::map::V2;
use crate::physics::Static;
use crate::rng::Rng;

pub const SAMPLE_STEP: f32 = 2.0;
pub const CHECKPOINTS: usize = 8;
pub const GRID_SLOTS: usize = 6;
const BARRIER_HALF_THICK: f32 = 0.3;
const BARRIER_HEIGHT: f32 = 1.2;
const BARRIER_GAP: f32 = 0.6;
const GRID_GAP: f32 = 8.0;
const GRID_LATERAL: f32 = 3.0;
const GRID_BACK: f32 = 10.0;
const BUILDING_EVERY: f32 = 14.0;
const BUILDING_SETBACK: f32 = 1.0;
const SUBSTEPS: usize = 60;
const SEARCH_WINDOW: usize = 40;

/// One point on the sampled centreline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackSample {
    pub pos: V2,
    pub dir: V2,
    pub half_width: f32,
    pub runoff: f32,
    pub s: f32,
    pub street: bool,
}

/// A closed circuit: centreline samples plus barriers, buildings and race markers.
#[derive(Clone, Debug)]
pub struct Track {
    pub samples: Vec<TrackSample>,
    pub length: f32,
    /// Left then right barrier polylines, each closed (last joins first).
    pub barriers: [Vec<V2>; 2],
    pub buildings: Vec<Static>,
    pub tunnel: (f32, f32),
    pub checkpoints: [f32; CHECKPOINTS],
    /// Grid slot position and yaw, pole first.
    pub grid: [(V2, f32); GRID_SLOTS],
}

/// A hand-placed control point in map coordinates (east, north).
struct Cp {
    e: f32,
    n: f32,
    half_width: f32,
    runoff: f32,
    street: bool,
    tunnel: bool,
}

const fn open(e: f32, n: f32) -> Cp {
    Cp { e, n, half_width: 7.0, runoff: 12.0, street: false, tunnel: false }
}

const fn street(e: f32, n: f32, tunnel: bool) -> Cp {
    Cp { e, n, half_width: 5.5, runoff: 0.0, street: true, tunnel }
}

/// Harbour Ring control points, clockwise from the start line, in map coordinates (east, north).
const HARBOUR_RING: &[Cp] = &[
    open(120.0, 0.0),
    open(-60.0, 0.0),
    open(-300.0, 0.0),
    open(-380.0, 30.0),
    open(-420.0, 110.0),
    open(-410.0, 200.0),
    open(-370.0, 270.0),
    open(-300.0, 310.0),
    open(-200.0, 330.0),
    open(-60.0, 338.0),
    open(40.0, 324.0),
    open(150.0, 330.0),
    street(230.0, 310.0, false),
    street(268.0, 255.0, true),
    street(280.0, 180.0, true),
    street(280.0, 120.0, false),
    street(292.0, 85.0, false),
    street(280.0, 60.0, false),
    street(280.0, 20.0, false),
    street(284.0, -35.0, false),
    street(284.0, -60.0, false),
    street(278.7, -72.7, false),
    street(266.0, -78.0, false),
    street(253.3, -72.7, false),
    street(248.0, -60.0, false),
    street(248.0, -28.0, false),
    open(239.8, -8.2),
    open(220.0, 0.0),
];

/// Map coordinates to world: the chase camera sees +x on the left, so east is −x.
fn world(e: f32, n: f32) -> V2 {
    V2::new(-e, n)
}

/// Right of travel for a unit direction, matching `car::drive`.
pub fn right_of(dir: V2) -> V2 {
    V2::new(-dir.z, dir.x)
}

fn dot(a: V2, b: V2) -> f32 {
    a.x * b.x + a.z * b.z
}

/// Centripetal Catmull-Rom point between p1 and p2.
fn catmull(p0: V2, p1: V2, p2: V2, p3: V2, t: f32) -> V2 {
    let knot = |a: V2, b: V2| a.dist(b).max(1e-3).sqrt();
    let (t0, t1) = (0.0, knot(p0, p1));
    let t2 = t1 + knot(p1, p2);
    let t3 = t2 + knot(p2, p3);
    let tt = t1 + (t2 - t1) * t;
    let lerp = |a: V2, b: V2, ta: f32, tb: f32| a.scale((tb - tt) / (tb - ta)).add(b.scale((tt - ta) / (tb - ta)));
    let a1 = lerp(p0, p1, t0, t1);
    let a2 = lerp(p1, p2, t1, t2);
    let a3 = lerp(p2, p3, t2, t3);
    let b1 = lerp(a1, a2, t0, t2);
    let b2 = lerp(a2, a3, t1, t3);
    lerp(b1, b2, t1, t2)
}

/// Distance from `p` to an oriented box footprint (0 inside).
fn dist_to_box(p: V2, center: V2, half: V2, yaw: f32) -> f32 {
    let d = p.sub(center);
    let (s, c) = yaw.sin_cos();
    let lx = d.x * c - d.z * s;
    let lz = d.x * s + d.z * c;
    let ox = (lx.abs() - half.x).max(0.0);
    let oz = (lz.abs() - half.z).max(0.0);
    (ox * ox + oz * oz).sqrt()
}

impl Track {
    /// The game's one circuit.
    pub fn harbour_ring() -> Track {
        Track::build(HARBOUR_RING)
    }

    fn build(cps: &[Cp]) -> Track {
        let n = cps.len();
        let pts: Vec<V2> = cps.iter().map(|c| world(c.e, c.n)).collect();
        let mut dense: Vec<(V2, f32, f32, bool)> = Vec::new();
        let mut cp_dense = Vec::with_capacity(n);
        for i in 0..n {
            cp_dense.push(dense.len());
            let (a, b) = (&cps[i], &cps[(i + 1) % n]);
            for k in 0..SUBSTEPS {
                let t = k as f32 / SUBSTEPS as f32;
                let p = catmull(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n], pts[(i + 2) % n], t);
                let hw = a.half_width + (b.half_width - a.half_width) * t;
                let ro = a.runoff + (b.runoff - a.runoff) * t;
                dense.push((p, hw, ro, a.street && (b.street || t < 0.5)));
            }
        }
        let mut cum = vec![0.0f32; dense.len() + 1];
        for i in 0..dense.len() {
            cum[i + 1] = cum[i] + dense[i].0.dist(dense[(i + 1) % dense.len()].0);
        }
        let length = cum[dense.len()];
        let count = (length / SAMPLE_STEP).round() as usize;
        let step = length / count as f32;
        let mut samples = Vec::with_capacity(count);
        let mut j = 0;
        for k in 0..count {
            let s = k as f32 * step;
            while cum[j + 1] < s {
                j += 1;
            }
            let f = (s - cum[j]) / (cum[j + 1] - cum[j]).max(1e-6);
            let (a, b) = (dense[j], dense[(j + 1) % dense.len()]);
            samples.push(TrackSample { pos: a.0.lerp(b.0, f), dir: V2::new(0.0, 1.0), half_width: a.1 + (b.1 - a.1) * f, runoff: a.2 + (b.2 - a.2) * f, s, street: a.3 });
        }
        for i in 0..count {
            let d = samples[(i + 1) % count].pos.sub(samples[(i + count - 1) % count].pos);
            samples[i].dir = d.scale(1.0 / d.len());
        }
        let cp_s: Vec<f32> = cp_dense.iter().map(|&d| cum[d]).collect();
        let t0 = cps.iter().position(|c| c.tunnel).unwrap();
        let t1 = t0 + cps[t0..].iter().take_while(|c| c.tunnel).count();
        let mut track = Track {
            samples,
            length,
            barriers: [Vec::new(), Vec::new()],
            buildings: Vec::new(),
            tunnel: (cp_s[t0], cp_s[t1 % n]),
            checkpoints: std::array::from_fn(|k| k as f32 * length / CHECKPOINTS as f32),
            grid: [(V2::new(0.0, 0.0), 0.0); GRID_SLOTS],
        };
        track.barriers = [track.barrier(-1.0), track.barrier(1.0)];
        track.buildings = track.street_buildings();
        track.grid = std::array::from_fn(|k| {
            let s = length - GRID_BACK - GRID_GAP * k as f32;
            let (p, dir) = track.point_at(s);
            let side = if k % 2 == 0 { -GRID_LATERAL } else { GRID_LATERAL };
            (p.add(right_of(dir).scale(side)), dir.x.atan2(dir.z))
        });
        track
    }

    /// Distance from `p` to the nearest centreline sample, and that sample's index.
    fn nearest(&self, p: V2) -> (usize, f32) {
        self.samples.iter().enumerate().map(|(i, s)| (i, s.pos.dist(p))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap()
    }

    /// One side's barrier, dropping vertices that fold back toward the track on tight insides.
    fn barrier(&self, side: f32) -> Vec<V2> {
        self.samples
            .iter()
            .map(|s| s.pos.add(right_of(s.dir).scale(side * (s.half_width + s.runoff + BARRIER_GAP))))
            .zip(self.samples.iter())
            .filter(|(p, s)| {
                let (i, d) = self.nearest(*p);
                d >= s.half_width + s.runoff + BARRIER_GAP - 0.5 && d >= self.samples[i].half_width + 0.3
            })
            .map(|(p, _)| p)
            .collect()
    }

    /// Toy-town blocks lining the street half, kept clear of every part of the track.
    fn street_buildings(&self) -> Vec<Static> {
        let mut rng = Rng::new(0x4A2B_0042);
        let mut out = Vec::new();
        let mut next = 0.0;
        for s in &self.samples {
            if !s.street || s.s < next {
                continue;
            }
            next = s.s + BUILDING_EVERY;
            for side in [-1.0, 1.0] {
                let depth = rng.range_f32(8.0, 16.0);
                let half = V2::new(depth / 2.0, BUILDING_EVERY / 2.0 - 0.5);
                let off = s.half_width + s.runoff + BARRIER_GAP + BARRIER_HALF_THICK + BUILDING_SETBACK + depth / 2.0;
                let center = s.pos.add(right_of(s.dir).scale(side * off));
                let yaw = s.dir.x.atan2(s.dir.z);
                let clear = self.samples.iter().all(|t| dist_to_box(t.pos, center, half, yaw) >= t.half_width + 1.0);
                if clear {
                    out.push(Static::Box { center, half, yaw, height: rng.range_f32(10.0, 30.0) });
                }
            }
        }
        out
    }

    /// Nearest sample to `p`, searching around `hint` first: (index, s, lateral; + = right of travel).
    pub fn project(&self, p: V2, hint: usize) -> (usize, f32, f32) {
        let n = self.samples.len();
        let local = (0..=2 * SEARCH_WINDOW)
            .map(|k| (hint % n + n - SEARCH_WINDOW + k) % n)
            .map(|i| (i, self.samples[i].pos.dist(p)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let i = if local.1 > self.samples[local.0].half_width + self.samples[local.0].runoff + 5.0 { self.nearest(p).0 } else { local.0 };
        let s = &self.samples[i];
        let rel = p.sub(s.pos);
        (i, (s.s + dot(rel, s.dir)).rem_euclid(self.length), dot(rel, right_of(s.dir)))
    }

    /// Centreline point and direction at arc length `s` (wraps).
    pub fn point_at(&self, s: f32) -> (V2, V2) {
        let n = self.samples.len();
        let s = s.rem_euclid(self.length);
        let step = self.length / n as f32;
        let i = ((s / step) as usize).min(n - 1);
        let f = (s - self.samples[i].s) / step;
        let (a, b) = (&self.samples[i], &self.samples[(i + 1) % n]);
        let d = a.dir.add(b.dir.sub(a.dir).scale(f));
        (a.pos.lerp(b.pos, f), d.scale(1.0 / d.len()))
    }

    /// Unsigned curvature (1/m) at arc length `s`.
    pub fn curvature_at(&self, s: f32) -> f32 {
        let n = self.samples.len();
        let step = self.length / n as f32;
        let i = ((s.rem_euclid(self.length) / step) as usize).min(n - 1);
        let (a, b) = (self.samples[(i + n - 1) % n].dir, self.samples[(i + 1) % n].dir);
        let cross = a.x * b.z - a.z * b.x;
        cross.atan2(dot(a, b)).abs() / (2.0 * step)
    }

    /// Whether a car `lateral` metres from sample `i`'s centreline is on the asphalt.
    pub fn on_track(&self, i: usize, lateral: f32) -> bool {
        lateral.abs() <= self.samples[i].half_width
    }

    /// Barrier segments as thin boxes, plus the street buildings.
    pub fn statics(&self) -> Vec<Static> {
        let mut out = Vec::new();
        for side in &self.barriers {
            for k in 0..side.len() {
                let (a, b) = (side[k], side[(k + 1) % side.len()]);
                let d = b.sub(a);
                let len = d.len();
                if len < 1e-3 {
                    continue;
                }
                out.push(Static::Box {
                    center: a.lerp(b, 0.5),
                    half: V2::new(BARRIER_HALF_THICK, len / 2.0 + BARRIER_HALF_THICK),
                    yaw: d.x.atan2(d.z),
                    height: BARRIER_HEIGHT,
                });
            }
        }
        out.extend(self.buildings.iter().copied());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> Track {
        Track::harbour_ring()
    }

    #[test]
    fn lap_length_in_range() {
        let l = t().length;
        assert!((1800.0..2200.0).contains(&l), "length {l}");
    }

    #[test]
    fn is_clockwise_right_hand_turns() {
        let tr = t();
        let n = tr.samples.len();
        let area: f32 = (0..n).map(|i| {
            let (a, b) = (tr.samples[i].pos, tr.samples[(i + 1) % n].pos);
            a.x * b.z - b.x * a.z
        }).sum();
        assert!(area > 0.0, "area {area}");
    }

    #[test]
    fn min_radius() {
        let tr = t();
        for s in &tr.samples {
            let k = tr.curvature_at(s.s);
            assert!(k <= 1.0 / 13.0, "radius {} at s={}", 1.0 / k, s.s);
        }
    }

    #[test]
    fn street_half_narrow_open_half_wide() {
        let tr = t();
        let (mut street, mut open) = (0, 0);
        for s in &tr.samples {
            let near_cp = tr.samples.iter().any(|o| o.street != s.street && o.pos.dist(s.pos) < 100.0);
            if near_cp {
                continue;
            }
            if s.street {
                street += 1;
                assert!((s.half_width - 5.5).abs() < 0.1 && s.runoff == 0.0, "{s:?}");
            } else {
                open += 1;
                assert!((s.half_width - 7.0).abs() < 0.1 && s.runoff >= 10.0, "{s:?}");
            }
        }
        assert!(street > 50 && open > 300, "street {street} open {open}");
    }

    #[test]
    fn project_roundtrip() {
        let tr = t();
        for i in (0..tr.samples.len()).step_by(10) {
            let s = tr.samples[i].s;
            let (p, d) = tr.point_at(s);
            let q = p.add(right_of(d).scale(2.0));
            let (_, ps, lat) = tr.project(q, i);
            let ds = (ps - s).abs().min(tr.length - (ps - s).abs());
            assert!(ds < 2.0 && (lat - 2.0).abs() < 0.3, "s={s} got s={ps} lat={lat}");
        }
    }

    #[test]
    fn barriers_clear_of_track() {
        let tr = t();
        for side in &tr.barriers {
            for &p in side {
                let (i, d) = tr.nearest(p);
                assert!(d >= tr.samples[i].half_width + 0.3, "barrier on road at {p:?}");
            }
        }
    }

    #[test]
    fn barriers_closed() {
        let tr = t();
        for side in &tr.barriers {
            for k in 0..side.len() {
                let (a, b) = (side[k], side[(k + 1) % side.len()]);
                assert!(a.dist(b) <= 6.0, "gap {} at {a:?}", a.dist(b));
                let (i, d) = tr.nearest(a.lerp(b, 0.5));
                assert!(d >= tr.samples[i].half_width + 0.3, "segment crosses road at {a:?}");
            }
        }
    }

    #[test]
    fn buildings_off_track() {
        let tr = t();
        assert!(tr.buildings.len() > 20, "{}", tr.buildings.len());
        for b in &tr.buildings {
            let Static::Box { center, half, yaw, .. } = *b else { panic!() };
            for s in &tr.samples {
                assert!(dist_to_box(s.pos, center, half, yaw) >= s.half_width + 0.5, "building {center:?} over track at s={}", s.s);
            }
        }
    }

    #[test]
    fn grid_behind_line_on_track() {
        let tr = t();
        for (k, &(p, _)) in tr.grid.iter().enumerate() {
            let (i, s, lat) = tr.project(p, tr.samples.len() - 1);
            assert!(s > tr.length - 60.0 && s < tr.length, "slot {k} s={s}");
            assert!(tr.on_track(i, lat), "slot {k} off track");
            for &(q, _) in &tr.grid[k + 1..] {
                assert!(p.dist(q) >= 7.0);
            }
        }
    }

    #[test]
    fn checkpoints_ordered() {
        let tr = t();
        assert_eq!(tr.checkpoints[0], 0.0);
        for w in tr.checkpoints.windows(2) {
            assert!(w[1] > w[0] && w[1] < tr.length);
        }
    }

    #[test]
    fn tunnel_in_street_half() {
        let tr = t();
        let (a, b) = tr.tunnel;
        assert!(b - a > 80.0, "tunnel {a}..{b}");
        for s in tr.samples.iter().filter(|s| s.s >= a && s.s <= b) {
            assert!(s.street);
        }
    }

    #[test]
    #[ignore]
    fn dump_svg() {
        let tr = t();
        let path = std::env::var("TRACK_SVG").unwrap_or_else(|_| "track.svg".into());
        let poly = |pts: &[V2], close: bool| {
            let d: Vec<String> = pts.iter().map(|p| format!("{:.1},{:.1}", -p.x, -p.z)).collect();
            format!("<poly{} points=\"{}\" fill=\"none\" stroke=\"%C\" stroke-width=\"%W\"/>", if close { "gon" } else { "line" }, d.join(" "))
        };
        let center: Vec<V2> = tr.samples.iter().map(|s| s.pos).collect();
        let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"-480 -380 820 520\" style=\"background:#7cc35a\">");
        svg += &poly(&center, true).replace("%C", "#4a4e57").replace("%W", "12");
        for b in &tr.barriers {
            svg += &poly(b, true).replace("%C", "#c00").replace("%W", "1");
        }
        for b in &tr.buildings {
            let Static::Box { center, half, yaw, .. } = *b else { continue };
            let (s, c) = yaw.sin_cos();
            let corner = |sx: f32, sz: f32| V2::new(center.x + sx * half.x * c + sz * half.z * s, center.z - sx * half.x * s + sz * half.z * c);
            svg += &poly(&[corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)], true).replace("%C", "#ffc8dd").replace("%W", "1");
        }
        for &(p, _) in &tr.grid {
            svg += &format!("<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"2\" fill=\"white\"/>", -p.x, -p.z);
        }
        let (a, _) = tr.point_at(tr.tunnel.0);
        let (b, _) = tr.point_at(tr.tunnel.1);
        svg += &format!("<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"black\" stroke-width=\"4\"/>", -a.x, -a.z, -b.x, -b.z);
        svg += "</svg>";
        std::fs::write(path, svg).unwrap();
    }
}
