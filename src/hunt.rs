//! Stalking the mouse pointer: creep up, freeze when it might notice, wiggle, pounce.
use crate::vec2::V;

const NEAR: f32 = 380.0;
const POUNCE_FROM: f32 = 185.0;
/// Pointer speed that makes a nearby stalker freeze.
const ALARMING: f32 = 420.0;
const FREEZE_SECS: f32 = 0.55;
const STILL_BEFORE_WIGGLE: f32 = 0.7;
const WIGGLE_SECS: f32 = 0.85;
/// How far caught prey has to get before it is worth hunting again.
const ESCAPED: f32 = 130.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// Caught it already: nothing to do until it runs.
    Content,
    /// Speed in body units per second.
    Creep(f32),
    Freeze,
    Wiggle,
    Pounce,
}

#[derive(Default)]
pub struct Hunt {
    pub on: bool,
    seen: Option<V>,
    speed: f32,
    still: f32,
    frozen: f32,
    wiggled: f32,
    caught_at: Option<V>,
}

impl Hunt {
    pub fn content(&self) -> bool {
        self.on && self.caught_at.is_some()
    }
    pub fn caught(&mut self, at: V) {
        self.caught_at = Some(at);
        self.wiggled = 0.0;
    }
    /// Pounced on nothing: take a moment before trying again.
    pub fn missed(&mut self) {
        self.frozen = 0.9;
        self.wiggled = 0.0;
    }

    /// Keeps track of the prey even while the spider is busy with something else.
    pub fn watch(&mut self, prey: V, s: f32, dt: f32) {
        let moved = self.seen.replace(prey).map_or(0.0, |was| was.dist(prey)) / s;
        self.speed += (moved / dt.max(1e-3) - self.speed) * (1.0 - (-14.0 * dt).exp());
        self.still = if moved > 1.5 { 0.0 } else { self.still + dt };
        self.frozen -= dt;
        if self.caught_at.is_some_and(|c| c.dist(prey) > ESCAPED * s) {
            self.caught_at = None;
            self.frozen = 0.5;
        }
    }

    /// Next move with the prey `distance` body units away.
    pub fn next_move(&mut self, distance: f32, dt: f32) -> Move {
        if self.caught_at.is_some() {
            return Move::Content;
        }
        if distance < NEAR && self.speed > ALARMING {
            self.frozen = self.frozen.max(FREEZE_SECS);
        }
        if self.still <= 0.0 {
            self.wiggled = 0.0;
        }
        if self.frozen > 0.0 {
            return Move::Freeze;
        }
        if distance < POUNCE_FROM {
            if self.still < STILL_BEFORE_WIGGLE {
                return Move::Freeze;
            }
            self.wiggled += dt;
            return if self.wiggled < WIGGLE_SECS { Move::Wiggle } else { Move::Pounce };
        }
        // Slower and slower as it closes in.
        Move::Creep((26.0 + (distance - POUNCE_FROM) * 0.11).min(95.0))
    }
}

#[cfg(test)]
mod tests {
    use crate::mind::{Mind, Rect, Senses};
    use crate::vec2::{v, V};

    const DT: f32 = 1.0 / 60.0;

    fn hunter() -> Mind {
        let mut m = Mind::new(Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) }, 1.0, 9);
        for _ in 0..500 {
            step(&mut m, v(300.0, 300.0), true);
        }
        m.stop();
        m.hunt.on = true;
        m
    }
    fn step(m: &mut Mind, pointer: V, human: bool) {
        m.tick(DT, Senses { pointer, human, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None });
    }

    #[test]
    fn creeps_slowly_then_catches_a_resting_mouse_once() {
        let mut m = hunter();
        let prey = v(1200.0, 700.0);
        let (mut secs, mut top_speed, mut pounces) = (0.0, 0.0f32, 0);
        let mut was = m.doing();
        while secs < 60.0 {
            step(&mut m, prey, true);
            secs += DT;
            if m.doing() == "stalk" {
                top_speed = top_speed.max(m.body.vel.len());
            }
            if m.doing() == "pounce" && was != "pounce" {
                pounces += 1;
                assert!(secs > 5.0, "too hasty: {secs}");
            }
            was = m.doing();
        }
        assert_eq!(pounces, 1);
        assert!(top_speed < 100.0 && top_speed > 20.0, "{top_speed}");
        assert!(m.hunt.content() && m.body.pos.dist(prey) < 80.0);
        for _ in 0..60 {
            step(&mut m, v(500.0, 300.0), true);
        }
        assert!(!m.hunt.content(), "the mouse got away, so the hunt is back on");
    }
    #[test]
    fn freezes_near_a_quick_mouse() {
        let mut m = hunter();
        m.body.pos = v(900.0, 600.0);
        m.body.plant_all();
        let mut moved = 0.0;
        for i in 0..240 {
            let was = m.body.pos;
            step(&mut m, v(900.0 + (i as f32 * 0.2).sin() * 120.0, 330.0), true);
            if i > 30 {
                moved += was.dist(m.body.pos);
            }
        }
        assert!(moved < 12.0, "crept {moved} while watched");
    }
    #[test]
    fn leaves_software_and_everyone_alone_when_off() {
        let mut m = hunter();
        for _ in 0..200 {
            step(&mut m, v(1200.0, 700.0), false);
            assert_ne!(m.doing(), "stalk");
        }
        m.hunt.on = false;
        for _ in 0..200 {
            step(&mut m, v(1200.0, 700.0), true);
            assert_ne!(m.doing(), "stalk");
        }
    }
}
