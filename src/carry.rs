//! Being picked up by a person and put down somewhere else, which then becomes its home.
use crate::body::Stance;
use crate::mind::{Act, Fx, Mind, Mood, Rect};
use crate::vec2::{v, V};
use std::f32::consts::FRAC_PI_2;

/// Radius around the body, in body units, where it can be taken hold of.
pub const GRASP: f32 = 26.0;
/// From the fingers, which have it by the abdomen, to the middle of the body.
const HANG: f32 = 20.0;
/// A press that moves less than this is a poke, not a move to a new home.
const POKE: f32 = 10.0;
/// How long it stays put before the mouse and the windows tempt it away again.
const STAY_SECS: f32 = 180.0;
/// The same for one with a brain, which has to find out for itself how long is wise.
const TAKE_THE_HINT_SECS: f32 = 15.0;

#[derive(Default)]
pub struct Carry {
    from: V,
    at: V,
    seen: V,
    /// Where the body was from the pointer when it was taken hold of.
    grip: V,
    speed: f32,
    swing: f32,
    spin: f32,
    moved: bool,
}

impl Mind {
    pub fn carried(&self) -> bool {
        matches!(self.now, Some(Act::Carried))
    }
    /// Not halfway through a kick, which something else is waiting for, nor on its way out.
    pub fn graspable(&self) -> bool {
        !matches!(self.now, Some(Act::Carried | Act::Kick { .. } | Act::Leave))
    }

    /// Taken hold of at `at`. Whatever is queued waits until it is back on its feet.
    pub fn pick_up(&mut self, at: V) {
        if !self.graspable() {
            return;
        }
        if let Some(Act::Remind { text, .. }) = &self.now {
            // Grabbing the messenger must not lose the message.
            self.bubble = Some((text.clone(), 8.0));
        }
        self.abandon();
        self.taken_in_hand();
        self.carry = Carry { from: at, at, seen: at, grip: self.body.pos - at, ..Carry::default() };
        self.footing = None;
        self.mood = Mood::Idle;
        self.begin(Act::Carried);
        self.body.stance = Stance::Carried;
    }
    pub fn carry_to(&mut self, at: V) {
        self.carry.at = at;
        self.carry.moved |= at.dist(self.carry.from) > POKE * self.body.s;
    }
    /// Let go of, over a screen with this much room. Returns its new home, unless it was only poked.
    pub fn put_down(&mut self, area: Rect) -> Option<V> {
        if !self.carried() {
            return None;
        }
        let s = self.body.s;
        self.finish();
        self.body.pos = area.clamp(self.body.pos, 34.0 * s);
        self.body.vel = V::default();
        self.body.stance = Stance::Ground;
        self.body.crouch = 1.0;
        self.body.plant_all();
        let at = self.body.pos;
        self.emit(Fx::Dust { at }, 0.4);
        self.quiet = 0.0;
        self.next_whim = 4.0;
        if !self.carry.moved {
            return None;
        }
        self.was_moved(self.carry.from);
        self.staying = if self.wits.brain.is_some() { TAKE_THE_HINT_SECS } else { STAY_SECS };
        self.roost = Some(at);
        self.roost
    }

    /// Hangs from the fingers by its abdomen, swinging behind when they move.
    pub(crate) fn dangle(&mut self, dt: f32) {
        let s = self.body.s;
        let dt = dt.max(1e-3);
        let hold = self.carry.at;
        let pace = (hold.x - self.carry.seen.x) / (dt * s);
        self.carry.seen = hold;
        self.carry.speed += (pace - self.carry.speed) * (1.0 - (-16.0 * dt).exp());
        let drag = (self.carry.speed * 0.0008).clamp(-0.9, 0.9);
        // In small steps, so a slow frame cannot throw it about.
        let steps = (dt / 0.01).ceil();
        for _ in 0..steps as u32 {
            let h = dt / steps;
            self.carry.spin += ((drag - self.carry.swing) * 130.0 - self.carry.spin * 7.0) * h;
            self.carry.swing += self.carry.spin * h;
        }
        self.body.turn_to(FRAC_PI_2 + self.carry.swing, 20.0, dt);
        let taken = (self.clock / 0.16).min(1.0);
        self.body.pos = hold + self.carry.grip.lerp(V::from_angle(self.body.heading) * (HANG * s), taken);
        self.body.vel = V::default();
        self.last_touch = hold;
        self.quiet = 0.0;
    }

    /// The window it lives on moved, and its home with it.
    pub(crate) fn move_roost(&mut self, by: V) {
        let near = 40.0 * self.body.s;
        if let Some(roost) = self.roost.as_mut().filter(|r| r.dist(self.body.pos) < near) {
            *roost += by;
        }
    }
    /// Somewhere to stroll to around `home`, which may be on another screen than the main one.
    pub(crate) fn stroll(&self, home: V, by: V) -> V {
        let area = self.work_area;
        if area.contains(home) { area.clamp(home + by, 60.0 * self.body.s) } else { home + v(by.x * 0.3, by.y * 0.3) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mind::Senses;
    use crate::scenery::Window;

    const AREA: Rect = Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) };

    fn run(m: &mut Mind, secs: f32, pointer: V) -> Vec<&'static str> {
        let mut seen = vec![];
        for _ in 0..(secs * 60.0) as usize {
            m.tick(1.0 / 60.0, Senses { pointer, human: true, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None });
            if seen.last() != Some(&m.doing()) {
                seen.push(m.doing());
            }
        }
        seen
    }
    fn resident() -> Mind {
        let mut m = Mind::new(AREA, 1.25, 11);
        run(&mut m, 6.0, v(40.0, 60.0));
        m
    }
    /// Takes it by the body and carries it to `to` over half a second.
    fn carry(m: &mut Mind, to: V) {
        let from = m.body.pos;
        m.pick_up(from);
        for i in 1..=30 {
            let at = from.lerp(to, i as f32 / 30.0);
            m.carry_to(at);
            run(m, 0.017, at);
            assert_eq!(m.doing(), "carried");
            assert!(m.body.pos.dist(at) < 30.0 * m.body.s, "left behind: {:?} from {at:?}", m.body.pos);
        }
    }

    #[test]
    fn lives_where_it_is_put_down() {
        let mut m = resident();
        carry(&mut m, v(500.0, 400.0));
        let home = m.put_down(AREA).unwrap();
        assert!(home.dist(v(500.0, 400.0)) < 40.0, "{home:?}");
        m.hunt.on = true;
        let seen = run(&mut m, 60.0, v(1500.0, 200.0));
        assert!(!seen.contains(&"stalk") && m.body.pos.dist(home) < 6.0, "stays put: {seen:?} {:?}", m.body.pos);
        // The mouse tempts it again in the end, but home is still the new place.
        assert!(run(&mut m, 180.0, v(1500.0, 200.0)).contains(&"stalk"));
        m.hunt = Default::default();
        m.push(Act::Goto(v(1800.0, 1000.0)));
        run(&mut m, 60.0, v(40.0, 60.0));
        assert!(m.body.pos.dist(home) < 420.0, "goes back there: {:?}", m.body.pos);
    }
    #[test]
    fn a_poke_is_not_a_move() {
        let mut m = resident();
        let was = m.body.pos;
        m.pick_up(was);
        m.carry_to(was + v(3.0, 2.0));
        run(&mut m, 0.2, was);
        assert!(m.put_down(AREA).is_none() && m.roost.is_none());
        assert!(m.body.pos.dist(was) < 30.0 * m.body.s && m.graspable());
    }
    #[test]
    fn stays_on_screen_and_calm_in_wild_hands() {
        let mut m = resident();
        m.pick_up(m.body.pos);
        for i in 0..200 {
            // Huge jumps on slow frames.
            let at = v(if i % 2 == 0 { -50.0 } else { 1990.0 }, 1200.0);
            m.carry_to(at);
            m.tick(0.12, Senses { pointer: at, human: true, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None });
            assert!(m.carry.swing.abs() < 2.5 && m.body.pos.dist(at) < 30.0 * m.body.s, "{} {:?}", m.carry.swing, m.body.pos);
        }
        assert!(AREA.contains(m.put_down(AREA).unwrap()));
        run(&mut m, 1.0, v(40.0, 60.0));
        assert!(m.body.legs.iter().all(|l| l.foot.dist(m.body.pos) < 80.0 * m.body.s));
    }
    #[test]
    fn work_waits_until_it_is_put_down() {
        let mut m = resident();
        m.pick_up(m.body.pos);
        m.push(Act::Click { at: v(300.0, 300.0), times: 1, button: crate::mind::Button::Left });
        m.push(Act::Done(7));
        m.carry_to(v(900.0, 500.0));
        assert_eq!(run(&mut m, 2.0, v(900.0, 500.0)), ["carried"]);
        assert_eq!(m.finished, 0);
        m.put_down(AREA);
        assert!(run(&mut m, 4.0, v(900.0, 500.0)).contains(&"click"));
        assert_eq!(m.finished, 7);
    }
    #[test]
    fn keeps_a_message_it_was_delivering_and_finishes_a_kick() {
        let mut m = resident();
        m.push(Act::Remind { text: "Stretch".into(), secs: 6.0 });
        run(&mut m, 0.3, v(40.0, 60.0));
        m.pick_up(m.body.pos);
        assert_eq!(m.bubble.as_ref().map(|b| b.0.as_str()), Some("Stretch"));
        m.put_down(AREA);
        m.push(Act::Kick { target: Rect { min: v(1500.0, 900.0), max: v(1900.0, 1100.0) } });
        run(&mut m, 0.1, v(40.0, 60.0));
        m.pick_up(m.body.pos);
        assert_eq!(m.doing(), "kick");
    }
    #[test]
    fn home_moves_with_the_window_it_is_on() {
        let mut m = resident();
        m.windows = vec![Window { id: 1, frame: Rect { min: v(300.0, 200.0), max: v(1000.0, 700.0) }, filled: false, covered: false, buttons: V::default() }];
        carry(&mut m, v(600.0, 400.0));
        let home = m.put_down(AREA).unwrap();
        run(&mut m, 1.0, v(40.0, 60.0));
        assert_eq!(m.stands_on(), Some(1));
        for _ in 0..40 {
            m.windows[0].frame.min += v(5.0, 2.0);
            m.windows[0].frame.max += v(5.0, 2.0);
            run(&mut m, 0.017, v(40.0, 60.0));
        }
        assert!(m.roost.unwrap().dist(home + v(200.0, 80.0)) < 1.0, "{:?} from {home:?}", m.roost);
    }
}
