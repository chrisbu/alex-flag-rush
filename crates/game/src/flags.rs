use crate::map::{Map, V2};
use crate::rng::Rng;

pub const FLAG_COUNT: usize = 8;
pub const PICKUP_RADIUS: f32 = 4.0;
pub const FLAG_RESPAWN: f32 = 10.0;
pub const FLAG_SPREAD: f32 = 40.0;
const SPREAD_TRIES: usize = 50;

/// A flag on the road; inactive while waiting to respawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flag {
    pub pos: V2,
    pub respawn_in: f32,
}

impl Flag {
    /// Whether the flag can currently be collected.
    pub fn is_active(&self) -> bool {
        self.respawn_in <= 0.0
    }
}

/// A flag collected by a car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pickup {
    pub flag: usize,
    pub car: usize,
}

/// All flags in a match.
#[derive(Clone, Debug)]
pub struct Flags {
    pub list: Vec<Flag>,
}

/// A road point at least `FLAG_SPREAD` from every point in `avoid`, or the
/// best of `SPREAD_TRIES` candidates when the map is too crowded for that.
pub fn spread_point(map: &Map, rng: &mut Rng, avoid: &[V2]) -> V2 {
    let mut best = (f32::NEG_INFINITY, V2::default());
    for _ in 0..SPREAD_TRIES {
        let p = map.random_road_point(rng);
        let gap = avoid.iter().map(|a| a.dist(p)).fold(f32::INFINITY, f32::min);
        if gap >= FLAG_SPREAD {
            return p;
        }
        if gap > best.0 {
            best = (gap, p);
        }
    }
    best.1
}

impl Flags {
    /// Places `FLAG_COUNT` active flags spread across the map.
    pub fn new(map: &Map, rng: &mut Rng) -> Flags {
        let mut placed: Vec<V2> = Vec::new();
        for _ in 0..FLAG_COUNT {
            placed.push(spread_point(map, rng, &placed));
        }
        Flags { list: placed.into_iter().map(|pos| Flag { pos, respawn_in: 0.0 }).collect() }
    }

    /// Advances respawn timers, then awards each active flag to the closest
    /// live car within `PICKUP_RADIUS`.
    pub fn update(&mut self, dt: f32, cars: &[Option<V2>], map: &Map, rng: &mut Rng) -> Vec<Pickup> {
        for i in 0..self.list.len() {
            if self.list[i].is_active() {
                continue;
            }
            self.list[i].respawn_in -= dt;
            if self.list[i].is_active() {
                let avoid: Vec<V2> = self.list.iter().filter(|f| f.is_active()).map(|f| f.pos).collect();
                self.list[i] = Flag { pos: spread_point(map, rng, &avoid), respawn_in: 0.0 };
            }
        }
        let mut picks = Vec::new();
        for (fi, flag) in self.list.iter_mut().enumerate() {
            if !flag.is_active() {
                continue;
            }
            let closest = cars
                .iter()
                .enumerate()
                .filter_map(|(ci, p)| p.map(|p| (ci, p.dist(flag.pos))))
                .filter(|&(_, d)| d <= PICKUP_RADIUS)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((car, _)) = closest {
                flag.respawn_in = FLAG_RESPAWN;
                picks.push(Pickup { flag: fi, car });
            }
        }
        picks
    }

    /// Positions of up to `n` active flags, nearest to `from` first.
    pub fn nearest_active(&self, from: V2, n: usize) -> Vec<V2> {
        let mut v: Vec<V2> = self.list.iter().filter(|f| f.is_active()).map(|f| f.pos).collect();
        v.sort_by(|a, b| a.dist(from).total_cmp(&b.dist(from)));
        v.truncate(n);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::Map;
    use crate::rng::Rng;

    fn setup() -> (Map, Rng, Flags) {
        let map = Map::generate(42);
        let mut rng = Rng::new(1);
        let flags = Flags::new(&map, &mut rng);
        (map, rng, flags)
    }

    #[test]
    fn pickup_inside_radius() {
        let (map, mut rng, mut f) = setup();
        let p = f.list[2].pos;
        let picks = f.update(0.016, &[None, Some(p)], &map, &mut rng);
        assert_eq!(picks.len(), 1);
        assert_eq!((picks[0].flag, picks[0].car), (2, 1));
        assert!(!f.list[2].is_active());
        assert_eq!(f.list[2].respawn_in, 10.0);
    }

    #[test]
    fn no_pickup_outside_radius() {
        let (map, mut rng, mut f) = setup();
        let p = f.list[0].pos.add(V2::new(4.5, 0.0));
        assert!(f.update(0.016, &[Some(p)], &map, &mut rng).is_empty());
    }

    #[test]
    fn dead_car_cannot_pickup() {
        let (map, mut rng, mut f) = setup();
        assert!(f.update(0.016, &[None, None], &map, &mut rng).is_empty());
    }

    #[test]
    fn contested_flag_goes_to_closest() {
        let (map, mut rng, mut f) = setup();
        let p = f.list[0].pos;
        let picks = f.update(0.016, &[Some(p.add(V2::new(3.0, 0.0))), Some(p.add(V2::new(1.0, 0.0)))], &map, &mut rng);
        assert_eq!(picks.len(), 1);
        assert_eq!(picks[0].car, 1);
    }

    #[test]
    fn flag_respawns_after_10s_elsewhere() {
        let (map, mut rng, mut f) = setup();
        let old = f.list[0].pos;
        f.update(0.0, &[Some(old)], &map, &mut rng);
        for _ in 0..99 {
            f.update(0.1, &[], &map, &mut rng);
        }
        assert!(!f.list[0].is_active());
        f.update(0.2, &[], &map, &mut rng);
        assert!(f.list[0].is_active());
        assert_ne!(f.list[0].pos, old);
        assert!(map.is_on_road(f.list[0].pos));
    }

    #[test]
    fn initial_flags_spread() {
        let (_, _, f) = setup();
        assert_eq!(f.list.len(), FLAG_COUNT);
        for i in 0..f.list.len() {
            for j in i + 1..f.list.len() {
                assert!(f.list[i].pos.dist(f.list[j].pos) >= FLAG_SPREAD);
            }
        }
    }

    #[test]
    fn spread_point_terminates_when_impossible() {
        let (map, mut rng, _) = setup();
        let avoid: Vec<V2> = (0..500).map(|_| map.random_road_point(&mut rng)).collect();
        let p = spread_point(&map, &mut rng, &avoid);
        assert!(map.is_on_road(p));
    }

    #[test]
    fn nearest_active_sorted_and_capped() {
        let (map, mut rng, mut f) = setup();
        let taken = f.list[0].pos;
        f.update(0.0, &[Some(taken)], &map, &mut rng);
        let near = f.nearest_active(taken, 3);
        assert_eq!(near.len(), 3);
        assert!(!near.contains(&taken));
        assert!(near[0].dist(taken) <= near[1].dist(taken) && near[1].dist(taken) <= near[2].dist(taken));
        assert_eq!(f.nearest_active(taken, 20).len(), FLAG_COUNT - 1);
    }
}
