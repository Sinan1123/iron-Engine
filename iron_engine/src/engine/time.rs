use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Time {
    startup_instant: Instant,
    last_frame_instant: Instant,
    delta_time: Duration,
    elapsed_time: Duration,
    frame_index: u64,
}

impl Time {
    pub fn new() -> Self {
        let now = Instant::now();

        Self {
            startup_instant: now,
            last_frame_instant: now,
            delta_time: Duration::ZERO,
            elapsed_time: Duration::ZERO,
            frame_index: 0,
        }
    }

    pub fn tick(&mut self) {
        let now = Instant::now();

        self.delta_time = now.saturating_duration_since(self.last_frame_instant);
        self.elapsed_time = now.saturating_duration_since(self.startup_instant);
        self.last_frame_instant = now;
        self.frame_index += 1;
    }

    pub fn delta_seconds(&self) -> f32 {
        self.delta_time.as_secs_f32()
    }

    pub fn elapsed_seconds(&self) -> f32 {
        self.elapsed_time.as_secs_f32()
    }

    pub fn frame_index(&self) -> u64 {
        self.frame_index
    }
}

impl Default for Time {
    fn default() -> Self {
        Self::new()
    }
}