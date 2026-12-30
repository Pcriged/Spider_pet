//! Turns raw pointer reports into acts, using only input that software injected.
//! Remote control arrives flagged as injected; a hand on the mouse does not.
use crate::mind::{Act, Button, Mind};
use crate::vec2::{v, V};

#[derive(Clone, Copy, Debug)]
pub enum Pointer {
    Move,
    Down(Button),
    Up(Button),
    Wheel(f32),
}
#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub what: Pointer,
    pub at: V,
    pub injected: bool,
}

#[derive(Default)]
pub struct Watcher {
    pressed: Option<(Button, V)>,
    gripping: bool,
    agent_has_pointer: bool,
    since_agent: f32,
    seen: V,
}

/// Tells a person's input from software's, to know whether anybody is there.
pub struct Presence {
    /// Seconds since a person last did something.
    pub away: f32,
    since_software: f32,
    left_at: V,
}
impl Default for Presence {
    fn default() -> Self {
        Presence { away: 0.0, since_software: 1e6, left_at: v(-1e6, -1e6) }
    }
}
impl Presence {
    pub fn tick(&mut self, dt: f32) {
        self.away += dt;
        self.since_software += dt;
    }
    pub fn pointer(&mut self, r: Report) {
        if r.injected {
            self.since_software = 0.0;
            self.left_at = r.at;
        } else if !matches!(r.what, Pointer::Move) || r.at.dist(self.left_at) >= 3.0 {
            self.away = 0.0;
        }
    }
    /// Keys carry no sign of who pressed them, so near software's own clicks they count as software's.
    pub fn keystroke(&mut self) {
        if self.since_software > 10.0 {
            self.away = 0.0;
        } else {
            self.since_software = 0.0;
        }
    }
}

const DRAG_SLOP: f32 = 12.0;
const AGENT_MEMORY_SECS: f32 = 45.0;

impl Watcher {
    pub fn agent_active(&self) -> bool {
        self.agent_has_pointer && self.since_agent < AGENT_MEMORY_SECS
    }
    pub fn human_has_pointer(&self) -> bool {
        !self.agent_active()
    }
    pub fn tick(&mut self, dt: f32) {
        self.since_agent += dt;
    }

    pub fn notice(&mut self, r: Report, mind: &mut Mind) {
        if !r.injected {
            // Injected moves can echo back unflagged at the same spot; only real motion means a person.
            if matches!(r.what, Pointer::Move) && self.seen.dist(r.at) < 3.0 {
                return;
            }
            self.agent_has_pointer = false;
            self.pressed = None;
            if std::mem::take(&mut self.gripping) {
                mind.let_go();
            }
            return;
        }
        self.agent_has_pointer = true;
        self.since_agent = 0.0;
        match r.what {
            Pointer::Move => match self.pressed {
                Some((_, start)) if !self.gripping && start.dist(r.at) > DRAG_SLOP => {
                    self.gripping = true;
                    mind.push(Act::Grip { from: start, at: r.at });
                }
                Some(_) if self.gripping => mind.grip_moved(r.at),
                Some(_) => {}
                None if self.seen.dist(r.at) > 6.0 => mind.push(Act::Goto(r.at)),
                None => {}
            },
            Pointer::Down(b) => self.pressed = Some((b, r.at)),
            Pointer::Up(b) => {
                let start = self.pressed.take().map_or(r.at, |(_, p)| p);
                if std::mem::take(&mut self.gripping) {
                    mind.grip_moved(r.at);
                    mind.let_go();
                } else if start.dist(r.at) > DRAG_SLOP {
                    mind.push(Act::Drag { from: start, to: r.at });
                } else {
                    mind.push(Act::Click { at: r.at, times: 1, button: b });
                }
            }
            Pointer::Wheel(down) => mind.push(Act::Scroll { at: Some(r.at), down }),
        }
        self.seen = r.at;
    }

    /// Input that did not come from the pointer. Which key it was is neither known nor asked.
    pub fn notice_keystroke(&mut self, mind: &mut Mind) {
        if self.agent_active() {
            self.since_agent = 0.0;
            mind.keep_typing();
        }
    }
    pub fn forget(&mut self) {
        *self = Watcher { seen: v(-1e6, -1e6), ..Watcher::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mind::{Rect, Senses};

    fn sensing(pointer: V, human: bool) -> Senses {
        Senses { pointer, human, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None }
    }

    fn scene() -> (Mind, Watcher) {
        let mut mind = Mind::new(Rect { min: v(0.0, 0.0), max: v(1600.0, 900.0) }, 1.0, 9);
        for _ in 0..500 {
            mind.tick(0.016, sensing(v(0.0, 0.0), false));
        }
        mind.stop();
        let mut w = Watcher::default();
        w.forget();
        (mind, w)
    }
    fn send(w: &mut Watcher, m: &mut Mind, what: Pointer, x: f32, y: f32, injected: bool) {
        w.notice(Report { what, at: v(x, y), injected }, m);
        m.tick(0.016, sensing(v(x, y), !injected));
    }

    #[test]
    fn ignores_a_person_but_follows_injected_input() {
        let (mut m, mut w) = scene();
        send(&mut w, &mut m, Pointer::Move, 300.0, 300.0, false);
        send(&mut w, &mut m, Pointer::Down(Button::Left), 300.0, 300.0, false);
        send(&mut w, &mut m, Pointer::Up(Button::Left), 300.0, 300.0, false);
        w.notice_keystroke(&mut m);
        assert_ne!(m.doing(), "click");
        assert!(!w.agent_active());
        send(&mut w, &mut m, Pointer::Down(Button::Left), 300.0, 300.0, true);
        send(&mut w, &mut m, Pointer::Up(Button::Left), 300.0, 300.0, true);
        send(&mut w, &mut m, Pointer::Move, 301.0, 300.0, false);
        assert_eq!(m.doing(), "click");
        assert!(w.agent_active(), "an echo of the injected move is not a person");
        for _ in 0..200 {
            m.tick(0.016, sensing(v(300.0, 300.0), false));
        }
        assert!(m.body.pos.dist(v(300.0, 300.0)) < 60.0);
        w.notice_keystroke(&mut m);
        m.tick(0.016, sensing(v(300.0, 300.0), false));
        assert_eq!(m.doing(), "type");
    }

    #[test]
    fn a_drag_too_quick_to_catch_is_replayed() {
        let (mut m, mut w) = scene();
        send(&mut w, &mut m, Pointer::Down(Button::Left), 900.0, 200.0, true);
        send(&mut w, &mut m, Pointer::Move, 700.0, 300.0, true);
        send(&mut w, &mut m, Pointer::Move, 500.0, 500.0, true);
        send(&mut w, &mut m, Pointer::Up(Button::Left), 500.0, 500.0, true);
        assert_eq!(m.doing(), "drag");
        for _ in 0..240 {
            m.tick(0.016, sensing(v(500.0, 500.0), false));
        }
        assert!(m.body.pos.dist(v(500.0, 500.0)) < 70.0);
    }
}
