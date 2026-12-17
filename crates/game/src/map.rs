use crate::physics::Static;
use crate::rng::Rng;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

/// Number of road lines per axis (9×9 intersections, 8×8 blocks).
pub const GRID: usize = 9;
const PITCH: f32 = 48.0;
const JITTER: f32 = 6.0;
const ROAD_WIDTH: f32 = 14.0;
const INSET: f32 = 3.0;
const REMOVE_CHANCE: f32 = 0.14;
pub const TREE_RADIUS: f32 = 0.6;
pub const TREE_SPACING: f32 = 9.0;
const TREE_HEIGHT: f32 = 4.0;
const TREE_VERGE_OFFSET: f32 = 1.5;
const TREE_STEP: f32 = 10.0;
const TREE_JUNCTION_CLEAR: f32 = 4.0;
const TREE_CHANCE: f32 = 0.25;

pub type NodeId = usize;

/// A point on the ground plane.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct V2 {
    pub x: f32,
    pub z: f32,
}

impl V2 {
    /// Constructs a point.
    pub fn new(x: f32, z: f32) -> V2 {
        V2 { x, z }
    }
    /// Euclidean distance to `o`.
    pub fn dist(self, o: V2) -> f32 {
        self.sub(o).len()
    }
    /// Component-wise difference.
    pub fn sub(self, o: V2) -> V2 {
        V2::new(self.x - o.x, self.z - o.z)
    }
    /// Component-wise sum.
    pub fn add(self, o: V2) -> V2 {
        V2::new(self.x + o.x, self.z + o.z)
    }
    /// Scales by `k`.
    pub fn scale(self, k: f32) -> V2 {
        V2::new(self.x * k, self.z * k)
    }
    /// Length.
    pub fn len(self) -> f32 {
        self.x.hypot(self.z)
    }
    /// Linear interpolation toward `o`.
    pub fn lerp(self, o: V2, t: f32) -> V2 {
        self.add(o.sub(self).scale(t))
    }
}

/// An axis-aligned solid box standing on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Building {
    pub center: V2,
    pub half: V2,
    pub height: f32,
}

/// A seeded city: road grid graph plus the solid boxes between roads.
#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub xs: Vec<f32>,
    pub zs: Vec<f32>,
    pub edges: Vec<(NodeId, NodeId)>,
    pub buildings: Vec<Building>,
    pub walls: Vec<Building>,
    pub trees: Vec<V2>,
    pub road_width: f32,
}

fn line_positions(rng: &mut Rng) -> Vec<f32> {
    let mid = (GRID - 1) as f32 / 2.0;
    (0..GRID)
        .map(|i| {
            let base = (i as f32 - mid) * PITCH;
            if i == 0 || i == GRID - 1 { base } else { base + rng.range_f32(-JITTER, JITTER) }
        })
        .collect()
}

fn is_border_edge(a: NodeId, b: NodeId) -> bool {
    let (ra, ca, rb, cb) = (a / GRID, a % GRID, b / GRID, b % GRID);
    let last = GRID - 1;
    (ra == rb && (ra == 0 || ra == last)) || (ca == cb && (ca == 0 || ca == last))
}

fn connected(edges: &[(NodeId, NodeId)]) -> bool {
    let mut adj = vec![Vec::new(); GRID * GRID];
    for &(a, b) in edges {
        adj[a].push(b);
        adj[b].push(a);
    }
    let mut seen = vec![false; GRID * GRID];
    let mut q = VecDeque::from([0]);
    seen[0] = true;
    while let Some(n) = q.pop_front() {
        for &m in &adj[n] {
            if !seen[m] {
                seen[m] = true;
                q.push_back(m);
            }
        }
    }
    seen.iter().all(|&s| s)
}

fn closest_on_segment(p: V2, a: V2, b: V2) -> V2 {
    let ab = b.sub(a);
    let t = ((p.x - a.x) * ab.x + (p.z - a.z) * ab.z) / (ab.x * ab.x + ab.z * ab.z);
    a.lerp(b, t.clamp(0.0, 1.0))
}

#[derive(PartialEq)]
struct Open(f32, NodeId);
impl Eq for Open {}
impl Ord for Open {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0)
    }
}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Map {
    /// Generates a deterministic city for `seed`.
    pub fn generate(seed: u32) -> Map {
        let mut rng = Rng::new(seed as u64 ^ 0x5EED_C17E);
        let xs = line_positions(&mut rng);
        let zs = line_positions(&mut rng);

        let mut edges = Vec::new();
        for r in 0..GRID {
            for c in 0..GRID {
                let n = r * GRID + c;
                if c + 1 < GRID {
                    edges.push((n, n + 1));
                }
                if r + 1 < GRID {
                    edges.push((n, n + GRID));
                }
            }
        }
        let mut order: Vec<usize> = (0..edges.len()).filter(|&i| !is_border_edge(edges[i].0, edges[i].1)).collect();
        for i in (1..order.len()).rev() {
            order.swap(i, rng.range_usize(0, i + 1));
        }
        let mut removed = Vec::new();
        for i in order {
            if rng.f32() >= REMOVE_CHANCE {
                continue;
            }
            let e = edges[i];
            let trial: Vec<_> = edges.iter().copied().filter(|&x| x != e).filter(|x| !removed.contains(x)).collect();
            if connected(&trial) {
                removed.push(e);
            }
        }
        edges.retain(|e| !removed.contains(e));

        let rw = ROAD_WIDTH;
        let gap = rw / 2.0 + INSET;
        let mut heights = vec![0.0; (GRID - 1) * (GRID - 1)];
        let mut buildings = Vec::new();
        for r in 0..GRID - 1 {
            for c in 0..GRID - 1 {
                let h = rng.range_f32(12.0, 40.0);
                heights[r * (GRID - 1) + c] = h;
                let (x0, x1, z0, z1) = (xs[c] + gap, xs[c + 1] - gap, zs[r] + gap, zs[r + 1] - gap);
                buildings.push(Building {
                    center: V2::new((x0 + x1) / 2.0, (z0 + z1) / 2.0),
                    half: V2::new((x1 - x0) / 2.0, (z1 - z0) / 2.0),
                    height: h,
                });
            }
        }
        for &(a, b) in &removed {
            let (r, c) = (a / GRID, a % GRID);
            let (center, half, h) = if b == a + 1 {
                let x0 = xs[c] + gap;
                let x1 = xs[c + 1] - gap;
                let h = (heights[(r - 1) * (GRID - 1) + c] + heights[r * (GRID - 1) + c]) / 2.0;
                (V2::new((x0 + x1) / 2.0, zs[r]), V2::new((x1 - x0) / 2.0, gap), h)
            } else {
                let z0 = zs[r] + gap;
                let z1 = zs[r + 1] - gap;
                let h = (heights[r * (GRID - 1) + c - 1] + heights[r * (GRID - 1) + c]) / 2.0;
                (V2::new(xs[c], (z0 + z1) / 2.0), V2::new(gap, (z1 - z0) / 2.0), h)
            };
            buildings.push(Building { center, half, height: h });
        }

        let (minx, maxx, minz, maxz) = (xs[0] - rw / 2.0, xs[GRID - 1] + rw / 2.0, zs[0] - rw / 2.0, zs[GRID - 1] + rw / 2.0);
        let span_x = (maxx - minx) / 2.0 + 2.0;
        let span_z = (maxz - minz) / 2.0 + 2.0;
        let wall = |center, half| Building { center, half, height: 6.0 };
        let walls = vec![
            wall(V2::new(minx - 1.0, 0.0), V2::new(1.0, span_z)),
            wall(V2::new(maxx + 1.0, 0.0), V2::new(1.0, span_z)),
            wall(V2::new(0.0, minz - 1.0), V2::new(span_x, 1.0)),
            wall(V2::new(0.0, maxz + 1.0), V2::new(span_x, 1.0)),
        ];

        let mut map = Map { xs, zs, edges, buildings, walls, trees: Vec::new(), road_width: rw };
        map.trees = map.place_trees(&mut Rng::new(seed as u64 ^ 0x7EE5));
        map
    }

    fn place_trees(&self, rng: &mut Rng) -> Vec<V2> {
        let offset = self.road_width / 2.0 + TREE_VERGE_OFFSET;
        let clear = self.road_width / 2.0 + TREE_JUNCTION_CLEAR;
        let blocked = |p: V2| {
            self.buildings.iter().chain(self.walls.iter()).any(|b| {
                (p.x - b.center.x).abs() < b.half.x + TREE_RADIUS && (p.z - b.center.z).abs() < b.half.z + TREE_RADIUS
            })
        };
        let mut trees: Vec<V2> = Vec::new();
        for &(a, b) in &self.edges {
            let (pa, pb) = (self.node_pos(a), self.node_pos(b));
            let len = pa.dist(pb);
            let dir = pb.sub(pa).scale(1.0 / len);
            let side = V2::new(-dir.z, dir.x);
            for sign in [-1.0, 1.0] {
                let mut d = clear;
                while d <= len - clear {
                    let p = pa.add(dir.scale(d)).add(side.scale(sign * offset));
                    d += TREE_STEP;
                    if rng.f32() >= TREE_CHANCE || blocked(p) {
                        continue;
                    }
                    if self.edge_dist(self.nearest_edge(p), p) < self.road_width / 2.0 + TREE_RADIUS {
                        continue;
                    }
                    if (0..GRID * GRID).any(|n| self.node_pos(n).dist(p) <= clear) {
                        continue;
                    }
                    if trees.iter().all(|t| t.dist(p) >= TREE_SPACING) {
                        trees.push(p);
                    }
                }
            }
        }
        trees
    }

    /// Buildings, walls and trees as physics statics, in that order.
    pub fn statics(&self) -> Vec<Static> {
        let boxes = self.buildings.iter().chain(self.walls.iter()).map(|b| Static::Box { center: b.center, half: b.half, yaw: 0.0, height: b.height });
        let trees = self.trees.iter().map(|&t| Static::Cylinder { center: t, radius: TREE_RADIUS, height: TREE_HEIGHT });
        boxes.chain(trees).collect()
    }

    /// World position of an intersection.
    pub fn node_pos(&self, id: NodeId) -> V2 {
        V2::new(self.xs[id % GRID], self.zs[id / GRID])
    }

    /// Intersections joined to `id` by a road.
    pub fn neighbors(&self, id: NodeId) -> Vec<NodeId> {
        self.edges
            .iter()
            .filter_map(|&(a, b)| if a == id { Some(b) } else if b == id { Some(a) } else { None })
            .collect()
    }

    /// A random point on a road, away from intersections and kerbs.
    pub fn random_road_point(&self, rng: &mut Rng) -> V2 {
        let (a, b) = self.edges[rng.range_usize(0, self.edges.len())];
        let (pa, pb) = (self.node_pos(a), self.node_pos(b));
        let along = pa.lerp(pb, rng.range_f32(0.15, 0.85));
        let off = rng.range_f32(-(self.road_width / 2.0 - 2.0), self.road_width / 2.0 - 2.0);
        if pa.z == pb.z { V2::new(along.x, along.z + off) } else { V2::new(along.x + off, along.z) }
    }

    /// Index of the road edge whose centreline is closest to `p`.
    pub fn nearest_edge(&self, p: V2) -> usize {
        (0..self.edges.len())
            .min_by(|&i, &j| self.edge_dist(i, p).total_cmp(&self.edge_dist(j, p)))
            .unwrap()
    }

    fn edge_dist(&self, i: usize, p: V2) -> f32 {
        let (a, b) = self.edges[i];
        closest_on_segment(p, self.node_pos(a), self.node_pos(b)).dist(p)
    }

    /// Closest point on any road centreline.
    pub fn nearest_road_point(&self, p: V2) -> V2 {
        let (a, b) = self.edges[self.nearest_edge(p)];
        closest_on_segment(p, self.node_pos(a), self.node_pos(b))
    }

    /// Whether `p` lies on the road surface.
    pub fn is_on_road(&self, p: V2) -> bool {
        self.edge_dist(self.nearest_edge(p), p) <= self.road_width / 2.0
    }

    fn astar(&self, from: NodeId, to: NodeId) -> (f32, Vec<NodeId>) {
        let goal = self.node_pos(to);
        let mut best = vec![f32::INFINITY; GRID * GRID];
        let mut prev = vec![usize::MAX; GRID * GRID];
        let mut open = BinaryHeap::from([Open(self.node_pos(from).dist(goal), from)]);
        best[from] = 0.0;
        while let Some(Open(_, n)) = open.pop() {
            if n == to {
                break;
            }
            for m in self.neighbors(n) {
                let g = best[n] + self.node_pos(n).dist(self.node_pos(m));
                if g < best[m] {
                    best[m] = g;
                    prev[m] = n;
                    open.push(Open(g + self.node_pos(m).dist(goal), m));
                }
            }
        }
        let mut path = vec![to];
        while *path.last().unwrap() != from {
            path.push(prev[*path.last().unwrap()]);
        }
        path.reverse();
        (best[to], path)
    }

    /// Waypoints along roads from `from` to `to`; the last waypoint is `to`.
    pub fn route(&self, from: V2, to: V2) -> Vec<V2> {
        let (ef, et) = (self.nearest_edge(from), self.nearest_edge(to));
        if ef == et {
            return vec![to];
        }
        let (fa, fb) = self.edges[ef];
        let (ta, tb) = self.edges[et];
        let mut best: Option<(f32, Vec<NodeId>)> = None;
        for s in [fa, fb] {
            for e in [ta, tb] {
                let (d, path) = self.astar(s, e);
                let total = from.dist(self.node_pos(s)) + d + self.node_pos(e).dist(to);
                if best.as_ref().is_none_or(|(b, _)| total < *b) {
                    best = Some((total, path));
                }
            }
        }
        let mut out: Vec<V2> = best.unwrap().1.into_iter().map(|n| self.node_pos(n)).collect();
        out.push(to);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use std::collections::VecDeque;

    fn inside(b: &Building, p: V2) -> bool {
        (p.x - b.center.x).abs() < b.half.x && (p.z - b.center.z).abs() < b.half.z
    }

    fn has_edge(m: &Map, a: NodeId, b: NodeId) -> bool {
        m.edges.iter().any(|&(x, y)| (x, y) == (a, b) || (x, y) == (b, a))
    }

    #[test]
    fn generate_is_deterministic() {
        let a = Map::generate(42);
        let b = Map::generate(42);
        let c = Map::generate(7);
        assert_eq!(a.edges, b.edges);
        assert_eq!(a.buildings, b.buildings);
        assert!(a.edges != c.edges || a.buildings != c.buildings);
    }

    #[test]
    fn graph_is_connected() {
        for seed in 0..50 {
            let m = Map::generate(seed);
            let mut seen = vec![false; GRID * GRID];
            let mut q = VecDeque::from([0]);
            seen[0] = true;
            while let Some(n) = q.pop_front() {
                for nb in m.neighbors(n) {
                    if !seen[nb] {
                        seen[nb] = true;
                        q.push_back(nb);
                    }
                }
            }
            assert!(seen.iter().all(|&s| s), "seed {seed} disconnected");
        }
    }

    #[test]
    fn perimeter_edges_kept() {
        let m = Map::generate(42);
        let last = GRID - 1;
        for i in 0..last {
            assert!(has_edge(&m, i, i + 1));
            assert!(has_edge(&m, last * GRID + i, last * GRID + i + 1));
            assert!(has_edge(&m, i * GRID, (i + 1) * GRID));
            assert!(has_edge(&m, i * GRID + last, (i + 1) * GRID + last));
        }
    }

    #[test]
    fn some_interior_edges_removed() {
        let full = 2 * GRID * (GRID - 1);
        let removed: usize = (0..20).map(|s| full - Map::generate(s).edges.len()).sum();
        assert!(removed as f32 / 20.0 >= 5.0, "avg removed {}", removed as f32 / 20.0);
    }

    #[test]
    fn road_points_never_in_buildings() {
        let m = Map::generate(42);
        let mut rng = Rng::new(3);
        for _ in 0..2000 {
            let p = m.random_road_point(&mut rng);
            assert!(m.is_on_road(p), "{p:?} off road");
            for b in m.buildings.iter().chain(m.walls.iter()) {
                assert!(!inside(b, p), "{p:?} inside {b:?}");
            }
        }
    }

    #[test]
    fn route_follows_edges() {
        let m = Map::generate(42);
        let mut rng = Rng::new(5);
        for _ in 0..200 {
            let from = m.random_road_point(&mut rng);
            let to = m.random_road_point(&mut rng);
            let r = m.route(from, to);
            assert_eq!(*r.last().unwrap(), to);
            let (a, b) = m.edges[m.nearest_edge(from)];
            if m.nearest_edge(from) == m.nearest_edge(to) {
                continue;
            }
            let nodes: Vec<NodeId> = r[..r.len() - 1]
                .iter()
                .map(|p| (0..GRID * GRID).find(|&n| m.node_pos(n) == *p).expect("waypoint is a node"))
                .collect();
            assert!(nodes[0] == a || nodes[0] == b);
            for w in nodes.windows(2) {
                assert!(has_edge(&m, w[0], w[1]), "{w:?} not an edge");
            }
        }
    }

    #[test]
    fn trees_deterministic() {
        let a = Map::generate(42);
        assert!(!a.trees.is_empty());
        assert_eq!(a.trees, Map::generate(42).trees);
    }

    #[test]
    fn trees_off_road_and_out_of_buildings() {
        for seed in 0..50 {
            let m = Map::generate(seed);
            for &t in &m.trees {
                assert!(m.edge_dist(m.nearest_edge(t), t) >= m.road_width / 2.0 + TREE_RADIUS, "seed {seed} tree {t:?} on road");
                for b in m.buildings.iter().chain(m.walls.iter()) {
                    let grown = Building { center: b.center, half: V2::new(b.half.x + TREE_RADIUS, b.half.z + TREE_RADIUS), height: b.height };
                    assert!(!inside(&grown, t), "seed {seed} tree {t:?} in {b:?}");
                }
                for n in 0..GRID * GRID {
                    assert!(m.node_pos(n).dist(t) > m.road_width / 2.0 + 4.0, "seed {seed} tree {t:?} at junction");
                }
            }
        }
    }

    #[test]
    fn trees_spaced() {
        let m = Map::generate(42);
        for i in 0..m.trees.len() {
            for j in i + 1..m.trees.len() {
                assert!(m.trees[i].dist(m.trees[j]) >= TREE_SPACING);
            }
        }
    }

    #[test]
    fn tree_count_reasonable() {
        let n = Map::generate(42).trees.len();
        assert!((20..=200).contains(&n), "{n}");
    }

    #[test]
    fn nearest_road_point_is_on_road() {
        let m = Map::generate(42);
        let p = m.nearest_road_point(V2 { x: 3.0, z: 1000.0 });
        assert!(m.is_on_road(p));
    }
}
