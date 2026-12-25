/// How far a download has come, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

impl Progress {
    /// Between 0 and 1; zero while the size is unknown.
    pub fn fraction(self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.done as f64 / self.total as f64).min(1.0) as f32
    }

    /// Rounded down, so 100% only shows once every byte has arrived.
    pub fn percent(self) -> u32 {
        (self.done.min(self.total) * 100)
            .checked_div(self.total)
            .unwrap_or(0) as u32
    }

    pub fn size_text(self) -> String {
        let mb = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
        format!("{:.1} of {:.1} MB", mb(self.done), mb(self.total))
    }
}

#[cfg(test)]
mod tests {
    use super::Progress;

    #[test]
    fn reports_percent_and_size() {
        let half = Progress {
            done: 3 << 19,
            total: 3 << 20,
        };
        assert_eq!(half.percent(), 50);
        assert_eq!(half.size_text(), "1.5 of 3.0 MB");
        assert_eq!(Progress::default().percent(), 0);
        assert_eq!(
            Progress {
                done: 999,
                total: 1000
            }
            .percent(),
            99
        );
    }
}
