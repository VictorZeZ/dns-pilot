//! How good a server is. The same two numbers are shown, coloured and ranked,
//! so the order on screen always agrees with what the user reads.
use super::Stats;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quality {
    /// None when nothing answered.
    pub ping_ms: Option<f32>,
    pub loss_percent: f32,
}

#[derive(Debug, PartialEq)]
pub enum Grade {
    Good,
    Fair,
    Poor,
}

impl From<&Stats> for Quality {
    fn from(stats: &Stats) -> Self {
        Self {
            ping_ms: (stats.received > 0).then_some(stats.average_ms),
            loss_percent: stats.loss_percent(),
        }
    }
}

fn score(ping_ms: f32, loss_percent: f32) -> f32 {
    // Loss is raised to a power because a dropped lookup stalls a page far
    // longer than a few extra milliseconds.
    (1.0 - loss_percent / 100.0).powi(4) * 1000.0 / (50.0 + ping_ms)
}

impl Quality {
    /// Internal ranking value; zero when nothing answered.
    pub fn score(&self) -> f32 {
        self.ping_ms
            .map_or(0.0, |ping| score(ping, self.loss_percent))
    }

    /// Colour bands cut the score itself, so colours never contradict ranks.
    pub fn grade(&self) -> Grade {
        match self.score() {
            s if s >= score(60.0, 0.0) => Grade::Good,
            s if s >= score(150.0, 0.0) => Grade::Fair,
            _ => Grade::Poor,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quality(ping: f32, loss_percent: f32) -> Quality {
        Quality {
            ping_ms: Some(ping),
            loss_percent,
        }
    }

    #[test]
    fn heavy_loss_outweighs_a_low_ping() {
        let slow = quality(186.0, 35.0);
        let lossy = quality(21.0, 70.0);
        assert!(slow.score() > lossy.score());
        assert_eq!(lossy.grade(), Grade::Poor);
        assert_eq!(quality(20.0, 0.0).grade(), Grade::Good);
    }
}
