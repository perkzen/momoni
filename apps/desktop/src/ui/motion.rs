use std::time::Instant;

// Retarget from the current value when a pointer reverses direction.
#[derive(Default)]
pub(crate) struct Motion {
    from: f32,
    pub(super) to: f32,
    started: Option<Instant>,
    duration: f32,
}
impl Motion {
    /// Already at its end, for something that starts on or off.
    pub(crate) fn resting(on: bool) -> Self {
        Self {
            to: f32::from(on),
            ..Self::default()
        }
    }
    pub(super) fn value(&self) -> f32 {
        let Some(start) = self.started else {
            return self.to;
        };
        let p = (start.elapsed().as_secs_f32() / self.duration).min(1.);
        self.to + (self.from - self.to) * (1. - p).powi(3)
    }
    pub(super) fn set(&mut self, on: bool, duration: f32) {
        self.target(if on { 1. } else { 0. }, duration);
    }
    pub(super) fn target(&mut self, target: f32, duration: f32) {
        self.from = self.value();
        self.to = target;
        self.started = (duration > 0.).then(Instant::now);
        self.duration = duration;
    }
    pub(super) fn running(&self) -> bool {
        self.started
            .is_some_and(|s| s.elapsed().as_secs_f32() < self.duration)
    }
}
