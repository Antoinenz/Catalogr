//! A clock that never goes back, so an edit made after seeing another one is always the later of the
//! two, even on a computer whose own clock is behind.
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default, Debug)]
pub struct Clock {
    millis: u64,
    count: u16,
}

impl Clock {
    /// The next moment, as text that sorts by time.
    pub fn now(&mut self) -> String {
        let wall = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64);
        self.tick(wall)
    }

    fn tick(&mut self, wall: u64) -> String {
        if wall > self.millis {
            (self.millis, self.count) = (wall, 0);
        } else if self.count == u16::MAX {
            (self.millis, self.count) = (self.millis + 1, 0);
        } else {
            self.count += 1;
        }
        format!("{:012x}{:04x}", self.millis, self.count)
    }

    /// Takes note of a moment from another device or from an earlier run.
    pub fn saw(&mut self, time: &str) {
        let parts = (time.get(..12).and_then(|t| u64::from_str_radix(t, 16).ok()), time.get(12..).and_then(|t| u16::from_str_radix(t, 16).ok()));
        if let (Some(millis), Some(count)) = parts
            && (millis, count) > (self.millis, self.count)
        {
            (self.millis, self.count) = (millis, count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_never_goes_back() {
        let mut clock = Clock::default();
        let first = clock.tick(1000);
        let same_moment = clock.tick(1000);
        let clock_set_back = clock.tick(10);
        assert!(first < same_moment && same_moment < clock_set_back);

        clock.saw("0000ffffffff0003");
        assert_eq!(clock.tick(1000), "0000ffffffff0004");
        clock.saw("nonsense");
        assert_eq!(clock.tick(1000), "0000ffffffff0005");
    }
}
