//! The spider's physical body: position, legs and gait. Units are screen pixels; `s` scales the anatomy.
use crate::vec2::{turn_between, v, Rng, V};

/// How far in front of the body centre the front feet comfortably touch things.
pub const REACH: f32 = 56.0;

/// Local coordinates: +x is forward, +y is the spider's right. Mirrored for the left side.
const HIPS: [V; 4] = [v(13.0, 7.0), v(7.0, 9.5), v(0.0, 9.5), v(-5.0, 7.5)];
const REST: [V; 4] = [v(42.0, 21.0), v(22.0, 41.0), v(-13.0, 43.0), v(-41.0, 29.0)];
const AIRBORNE: [V; 4] = [v(47.0, 13.0), v(24.0, 31.0), v(-27.0, 26.0), v(-50.0, 14.0)];
const CURLED: [V; 4] = [v(23.0, 15.0), v(9.0, 21.0), v(-9.0, 20.0), v(-21.0, 12.0)];
const DANGLING: [V; 4] = [v(33.0, 13.0), v(12.0, 27.0), v(-15.0, 27.0), v(-36.0, 13.0)];

#[derive(Clone, Copy, Default)]
pub struct Leg {
    pub foot: V,
    pub lift: f32,
    swing_from: V,
    swing: Option<f32>,
    /// Set while the foot is being used as a hand: where it goes, in screen pixels.
    pub hand: Option<V>,
    /// How far the elbow sticks out while it is one, more than it would anyway.
    pub elbow: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Stance {
    Ground,
    Air,
    Dangle,
    /// Held up by a person, legs kicking.
    Carried,
    /// On its back, legs curled.
    Dead,
}

pub struct Body {
    pub s: f32,
    pub pos: V,
    pub vel: V,
    pub heading: f32,
    pub abdomen: f32,
    /// Extra swing of the abdomen, for the wiggle before a pounce.
    pub abdomen_wiggle: f32,
    pub altitude: f32,
    pub crouch: f32,
    /// 0 is an ordinary walk, 1 the slow, careful steps of a stalker.
    pub stealth: f32,
    pub stance: Stance,
    pub legs: [Leg; 8],
    pub clock: f32,
    last_pos: V,
}

pub fn side(i: usize) -> f32 {
    if i < 4 { 1.0 } else { -1.0 }
}
fn mirrored(table: &[V; 4], i: usize) -> V {
    let p = table[i % 4];
    v(p.x, p.y * side(i))
}

impl Body {
    pub fn new(pos: V, s: f32) -> Self {
        let mut b = Body {
            s,
            pos,
            vel: V::default(),
            heading: std::f32::consts::FRAC_PI_2,
            abdomen: std::f32::consts::FRAC_PI_2,
            abdomen_wiggle: 0.0,
            altitude: 0.0,
            crouch: 0.0,
            stealth: 0.0,
            stance: Stance::Ground,
            legs: [Leg::default(); 8],
            clock: 0.0,
            last_pos: pos,
        };
        b.plant_all();
        b
    }

    pub fn world(&self, local: V) -> V {
        self.pos + (local * self.s).rot(self.heading)
    }
    pub fn hip(&self, i: usize) -> V {
        self.world(mirrored(&HIPS, i))
    }
    pub fn rest(&self, i: usize) -> V {
        self.world(mirrored(&REST, i))
    }
    pub fn plant_all(&mut self) {
        for i in 0..8 {
            let foot = self.rest(i);
            self.legs[i] = Leg { foot, swing_from: foot, ..Leg::default() };
        }
    }
    pub fn free_hands(&mut self) {
        for leg in &mut self.legs {
            leg.elbow = 0.0;
            if leg.hand.take().is_some() {
                leg.swing_from = leg.foot;
                leg.swing = Some(0.0);
            }
        }
    }

    /// Turns toward `angle`; true once facing it.
    pub fn turn_to(&mut self, angle: f32, rate: f32, dt: f32) -> bool {
        let d = turn_between(self.heading, angle);
        let step = rate * dt;
        self.heading += d.clamp(-step, step);
        d.abs() <= step.max(0.06)
    }

    /// Runs toward `goal`, turning on the way; true on arrival.
    pub fn run_to(&mut self, goal: V, top_speed: f32, dt: f32) -> bool {
        let to = goal - self.pos;
        let d = to.len();
        if d < 1.5 * self.s {
            self.vel = V::default();
            return true;
        }
        let facing = if d > 12.0 * self.s { self.turn_to(to.angle(), 15.0, dt); turn_between(self.heading, to.angle()).cos().max(0.15) } else { 1.0 };
        let want = to * ((top_speed.min(d * 13.0) * facing) / d);
        let blend = 1.0 - (-18.0 * dt).exp();
        self.vel = self.vel.lerp(want, blend);
        let step = self.vel * dt;
        self.pos = if step.len() >= d { goal } else { self.pos + step };
        false
    }

    pub fn tick(&mut self, dt: f32, rng: &mut Rng) {
        self.clock += dt;
        self.abdomen += turn_between(self.abdomen, self.heading) * (1.0 - (-11.0 * dt).exp());
        let moved = self.pos - self.last_pos;
        self.last_pos = self.pos;
        if self.stance != Stance::Ground {
            for leg in &mut self.legs {
                leg.foot += moved;
            }
        }
        match self.stance {
            Stance::Ground => self.walk(dt, rng),
            Stance::Air => self.hold_pose(&AIRBORNE, 0.0, 3.1, dt),
            Stance::Dangle => self.hold_pose(&DANGLING, 2.5, 3.1, dt),
            Stance::Carried => self.hold_pose(&DANGLING, 6.0, 11.0, dt),
            Stance::Dead => self.hold_pose(&CURLED, 0.4, 3.1, dt),
        }
        for leg in &mut self.legs {
            if let Some(target) = leg.hand {
                leg.foot = leg.foot.lerp(target, 1.0 - (-45.0 * dt).exp());
                leg.lift = 0.0;
            }
        }
    }

    fn hold_pose(&mut self, pose: &[V; 4], wiggle: f32, pace: f32, dt: f32) {
        for i in 0..8 {
            let w = (self.clock * pace + i as f32 * 1.7).sin() * wiggle;
            let target = self.world(mirrored(pose, i) + v(w, w * 0.6));
            self.legs[i].foot = self.legs[i].foot.lerp(target, 1.0 - (-24.0 * dt).exp());
            self.legs[i].lift = 0.0;
            self.legs[i].swing = None;
        }
    }

    /// Alternating tetrapod gait: four feet planted while the other four swing.
    fn walk(&mut self, dt: f32, rng: &mut Rng) {
        let speed = self.vel.len();
        let swing_time = (26.0 * self.s / speed.max(1.0)).clamp(0.045, 0.13 + 0.2 * self.stealth);
        let lead = self.vel * (swing_time * 0.9);
        let group = |i: usize| (i % 4 + i / 4) % 2;
        let swinging = [0, 1].map(|g| (0..8).any(|i| group(i) == g && self.legs[i].swing.is_some()));
        for i in 0..8 {
            let target = self.rest(i) + lead;
            let s = self.s;
            let leg = &mut self.legs[i];
            if leg.hand.is_some() {
                leg.swing = None;
                continue;
            }
            if let Some(t) = leg.swing {
                let t = (t + dt / swing_time).min(1.0);
                let ease = t * t * (3.0 - 2.0 * t);
                leg.foot = leg.swing_from.lerp(target, ease);
                leg.lift = (t * std::f32::consts::PI).sin();
                leg.swing = (t < 1.0).then_some(t);
                continue;
            }
            leg.lift = 0.0;
            let off = leg.foot.dist(target);
            let overdue = off > 34.0 * s;
            if overdue || (off > (9.0 + rng.unit() * 3.0) * s && !swinging[1 - group(i)]) {
                leg.swing_from = leg.foot;
                leg.swing = Some(0.0);
            }
        }
    }
}
