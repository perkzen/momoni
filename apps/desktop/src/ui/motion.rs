use gpui::{Div, Styled, px};
use std::time::Instant;

// Retarget from the current value when a pointer reverses direction.
#[derive(Clone, Copy, Default)]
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
        self.late(0.)
    }
    /// The value of something that sets off `delay` seconds later and is there
    /// at the same time.
    pub(super) fn late(&self, delay: f32) -> f32 {
        let Some(start) = self.started else {
            return self.to;
        };
        let p = (start.elapsed().as_secs_f32() - delay) / (self.duration - delay);
        let p = p.clamp(0., 1.);
        // Most of the way at once, then a soft landing.
        self.to + (self.from - self.to) * (1. - p).powi(4)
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
    /// Jump to one and ease back to zero, for what is still missing of something new.
    pub(super) fn arrive(&mut self, duration: f32) {
        self.target(1., 0.);
        self.target(0., duration);
    }
    pub(super) fn running(&self) -> bool {
        self.started
            .is_some_and(|s| s.elapsed().as_secs_f32() < self.duration)
    }
}

/// Where a page comes from.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Origin {
    #[default]
    Below,
    Left,
    Right,
}

/// The last change of page.
#[derive(Default)]
pub(crate) struct Arrival {
    left: Motion,
    from: Origin,
}
impl Arrival {
    pub(super) fn start(&mut self, from: Origin, animate: bool) {
        self.from = from;
        self.left.arrive(if animate { 0.22 } else { 0. });
    }
    pub(super) fn running(&self) -> bool {
        self.left.running()
    }
    #[cfg(test)]
    pub(super) fn from(&self) -> Origin {
        self.from
    }
    /// How much of the page is there.
    pub(super) fn shown(&self) -> f32 {
        1. - self.left.value() * 0.8
    }
    pub(super) fn apply(&self, page: Div) -> Div {
        let left = self.left.value();
        let (x, y) = match self.from {
            Origin::Below => (0., 8.),
            Origin::Left => (-18., 0.),
            Origin::Right => (18., 0.),
        };
        page.relative()
            .left(px(x * left))
            .top(px(y * left))
            .opacity(self.shown())
    }
}

/// A menu or dialog above the page. It stays for a moment to fade out, but
/// from the moment it closes nothing can be read from it or changed in it.
pub(crate) struct Layer<T> {
    item: Option<T>,
    shown: Motion,
}
impl<T> Default for Layer<T> {
    fn default() -> Self {
        Self {
            item: None,
            shown: Motion::default(),
        }
    }
}
impl<T> Layer<T> {
    pub(super) fn open(&mut self, item: T, animate: bool) {
        self.item = Some(item);
        self.shown.target(0., 0.);
        self.shown.set(true, if animate { 0.18 } else { 0. });
    }
    /// False when nothing was open.
    pub(super) fn close(&mut self, animate: bool) -> bool {
        let open = self.is_open();
        if !animate {
            *self = Self::default();
        } else if open {
            self.shown.set(false, 0.1);
        }
        open
    }
    pub(super) fn is_open(&self) -> bool {
        self.shown.to == 1.
    }
    pub(super) fn get(&self) -> Option<&T> {
        self.item.as_ref().filter(|_| self.is_open())
    }
    pub(super) fn get_mut(&mut self) -> Option<&mut T> {
        let open = self.is_open();
        self.item.as_mut().filter(|_| open)
    }
    /// What to draw, also while it fades out.
    pub(super) fn drawn(&self) -> Option<&T> {
        self.item.as_ref()
    }
    pub(super) fn progress(&self) -> f32 {
        self.shown.value()
    }
    /// Whether it still moves. One that has faded out is removed.
    pub(super) fn moves(&mut self) -> bool {
        let moves = self.shown.running();
        if !moves && !self.is_open() {
            self.item = None;
        }
        moves
    }
}

#[cfg(test)]
mod tests {
    use super::{Layer, Motion};
    use std::time::{Duration, Instant};

    #[test]
    fn a_closing_layer_is_drawn_but_not_used() {
        let mut layer = Layer::default();
        assert!(!layer.close(true) && !layer.moves());
        layer.open(7, true);
        assert!(layer.moves() && layer.progress() < 1.);
        assert_eq!(layer.get(), Some(&7));
        assert!(layer.close(true));
        assert!(layer.get().is_none() && layer.get_mut().is_none());
        assert_eq!(layer.drawn(), Some(&7));
        assert!(!layer.close(true), "a second click changes nothing");
        assert!(layer.moves());
        layer.shown.started = Instant::now().checked_sub(Duration::from_secs(1));
        assert!(!layer.moves() && layer.drawn().is_none());
    }

    #[test]
    fn keys_open_and_close_at_once() {
        let mut layer = Layer::default();
        layer.open(7, false);
        assert!(!layer.moves() && layer.progress() == 1.);
        layer.close(true);
        assert!(!layer.close(false), "already closing");
        assert!(layer.drawn().is_none() && !layer.moves());
    }

    #[test]
    fn an_arrival_ends_at_rest() {
        let mut hidden = Motion::default();
        assert_eq!(hidden.value(), 0.);
        hidden.arrive(0.2);
        assert!(hidden.running() && hidden.value() > 0.9);
        hidden.arrive(0.);
        assert!(!hidden.running() && hidden.value() == 0.);
    }
}
