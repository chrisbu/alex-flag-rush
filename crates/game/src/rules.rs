pub const MATCH_SECONDS: f32 = 180.0;

/// Match clock and per-car scores.
#[derive(Clone, Debug)]
pub struct Match {
    pub time_left: f32,
    pub scores: Vec<u32>,
}

impl Match {
    /// A fresh match for `cars` cars.
    pub fn new(cars: usize) -> Match {
        Match { time_left: MATCH_SECONDS, scores: vec![0; cars] }
    }

    /// Advances the clock; true only on the tick the match ends.
    pub fn tick(&mut self, dt: f32) -> bool {
        if self.is_over() {
            return false;
        }
        self.time_left = (self.time_left - dt).max(0.0);
        self.is_over()
    }

    /// Credits `car` with one flag.
    pub fn award(&mut self, car: usize) {
        self.scores[car] += 1;
    }

    /// Whether time has run out.
    pub fn is_over(&self) -> bool {
        self.time_left <= 0.0
    }

    /// Every car tied on the top score.
    pub fn winners(&self) -> Vec<usize> {
        let top = self.scores.iter().copied().max().unwrap_or(0);
        (0..self.scores.len()).filter(|&i| self.scores[i] == top).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_ends_once() {
        let mut m = Match::new(6);
        assert!(!m.tick(179.9));
        assert!(m.tick(0.2));
        assert!(!m.tick(0.2));
        assert!(m.is_over());
        assert_eq!(m.time_left, 0.0);
    }

    #[test]
    fn winners_ties() {
        let mut m = Match::new(4);
        m.scores = vec![3, 5, 5, 1];
        assert_eq!(m.winners(), vec![1, 2]);
    }

    #[test]
    fn award_increments() {
        let mut m = Match::new(2);
        m.award(1);
        assert_eq!(m.scores, vec![0, 1]);
    }
}
