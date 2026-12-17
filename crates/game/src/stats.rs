use crate::rng::Rng;

pub const STAT_BUDGET: u8 = 15;
pub const STAT_MIN: u8 = 1;
pub const STAT_MAX: u8 = 10;

/// A car's stat split between speed, cornering and grip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub speed: u8,
    pub cornering: u8,
    pub grip: u8,
}

#[derive(Debug, PartialEq)]
pub enum StatsError {
    OutOfRange,
    WrongTotal,
}

impl std::fmt::Display for StatsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StatsError::OutOfRange => write!(f, "each stat must be {STAT_MIN}..={STAT_MAX}"),
            StatsError::WrongTotal => write!(f, "stats must total {STAT_BUDGET}"),
        }
    }
}

impl std::error::Error for StatsError {}

/// Driving parameters derived from stats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handling {
    /// m/s
    pub top_speed: f32,
    /// m/s²
    pub accel: f32,
    /// rad/s
    pub turn_rate: f32,
    /// 1/s rate at which sideways velocity is damped
    pub grip: f32,
}

impl Stats {
    /// Validates a stat split against the range and budget rules.
    pub fn new(speed: u8, cornering: u8, grip: u8) -> Result<Stats, StatsError> {
        let all = [speed, cornering, grip];
        if all.iter().any(|v| !(STAT_MIN..=STAT_MAX).contains(v)) {
            return Err(StatsError::OutOfRange);
        }
        if all.iter().map(|&v| v as u32).sum::<u32>() != STAT_BUDGET as u32 {
            return Err(StatsError::WrongTotal);
        }
        Ok(Stats { speed, cornering, grip })
    }

    /// A random valid split, used for bots.
    pub fn random(rng: &mut Rng) -> Stats {
        let mut v = [STAT_MIN; 3];
        for _ in 0..(STAT_BUDGET - 3 * STAT_MIN) {
            loop {
                let i = rng.range_usize(0, 3);
                if v[i] < STAT_MAX {
                    v[i] += 1;
                    break;
                }
            }
        }
        Stats { speed: v[0], cornering: v[1], grip: v[2] }
    }

    /// Maps stats to the arcade drive model's parameters.
    pub fn handling(&self) -> Handling {
        let (s, c, g) = (self.speed as f32, self.cornering as f32, self.grip as f32);
        Handling {
            top_speed: 30.0 + 3.0 * s,
            accel: 14.0 + 1.6 * s,
            turn_rate: 1.3 + 0.17 * c,
            grip: 1.5 + 0.85 * g,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    #[test]
    fn stats_new_rejects_bad_budget() {
        assert!(Stats::new(5, 5, 6).is_err());
        assert!(Stats::new(0, 5, 10).is_err());
        assert!(Stats::new(11, 2, 2).is_err());
        assert!(Stats::new(5, 5, 5).is_ok());
    }

    #[test]
    fn stats_random_always_valid() {
        let mut rng = Rng::new(9);
        for _ in 0..1000 {
            let s = Stats::random(&mut rng);
            assert!(Stats::new(s.speed, s.cornering, s.grip).is_ok(), "{s:?}");
        }
    }

    #[test]
    fn handling_values() {
        let s = |a, b, c| Stats { speed: a, cornering: b, grip: c }.handling();
        assert_eq!(s(10, 1, 4).top_speed, 60.0);
        assert!((s(1, 10, 4).turn_rate - 3.0).abs() < 1e-5);
        assert!((s(1, 4, 10).grip - 10.0).abs() < 1e-5);
    }

    #[test]
    fn handling_monotonic() {
        let lo = Stats { speed: 3, cornering: 6, grip: 6 }.handling();
        let hi = Stats { speed: 7, cornering: 4, grip: 4 }.handling();
        assert!(hi.top_speed > lo.top_speed);
        assert!(hi.accel > lo.accel);
    }
}
