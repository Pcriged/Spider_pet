//! A fly: wanders in, lands here and there, dodges, and sticks to webs.
use crate::mind::Rect;
use crate::vec2::{v, Rng, V};
use crate::web::Web;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Flight {
    Buzzing,
    Sitting,
    Stuck,
    Leaving,
}
pub struct Fly {
    pub pos: V,
    pub vel: V,
    pub heading: f32,
    pub flight: Flight,
    pub clock: f32,
    goal: V,
    rest: f32,
    s: f32,
}
const PATIENCE_SECS: f32 = 80.0;

impl Fly {
    pub fn arrive(area: Rect, s: f32, rng: &mut Rng) -> Fly {
        let left = rng.unit() < 0.5;
        let from = v(if left { area.min.x - 30.0 * s } else { area.max.x + 30.0 * s }, rng.range(area.min.y + 80.0, area.max.y * 0.7));
        let mut f = Fly { pos: from, vel: V::default(), heading: 0.0, flight: Flight::Buzzing, clock: 0.0, goal: from, rest: 0.0, s };
        f.wander(area, rng);
        f
    }
    fn wander(&mut self, area: Rect, rng: &mut Rng) {
        self.flight = Flight::Buzzing;
        self.goal = v(rng.range(area.min.x + 90.0 * self.s, area.max.x - 90.0 * self.s), rng.range(area.min.y + 70.0 * self.s, area.max.y - 90.0 * self.s));
    }
    pub fn startle(&mut self, area: Rect, rng: &mut Rng) {
        if self.flight == Flight::Sitting {
            self.wander(area, rng);
        }
    }
    pub fn catchable(&self) -> bool {
        matches!(self.flight, Flight::Sitting | Flight::Stuck)
    }

    /// False once it has flown off for good.
    pub fn tick(&mut self, dt: f32, area: Rect, pointer: V, web: Option<&Web>, rng: &mut Rng) -> bool {
        self.clock += dt;
        match self.flight {
            Flight::Stuck => {
                self.heading += (self.clock * 40.0).sin() * 0.12;
                if !web.is_some_and(Web::intact) {
                    self.wander(area, rng);
                }
            }
            Flight::Sitting => {
                self.rest -= dt;
                if self.rest <= 0.0 || pointer.dist(self.pos) < 55.0 * self.s {
                    self.wander(area, rng);
                }
            }
            Flight::Buzzing | Flight::Leaving => {
                let to = self.goal - self.pos;
                let jitter = v((self.clock * 9.0).sin(), (self.clock * 7.3).cos()) * (170.0 * self.s);
                let want = to.norm_or(v(1.0, 0.0)) * (330.0 * self.s).min(to.len() * 4.0 + 60.0) + jitter;
                self.vel = self.vel.lerp(want, 1.0 - (-6.0 * dt).exp());
                self.pos += self.vel * dt;
                self.heading = self.vel.angle();
                if self.flight == Flight::Leaving {
                    return self.pos.x > area.min.x - 40.0 * self.s && self.pos.x < area.max.x + 40.0 * self.s;
                }
                if web.is_some_and(|w| w.catches(self.pos)) {
                    self.flight = Flight::Stuck;
                    self.vel = V::default();
                } else if self.clock > PATIENCE_SECS {
                    self.flight = Flight::Leaving;
                    self.goal = v(area.max.x + 400.0 * self.s, self.pos.y - 100.0);
                } else if to.len() < 22.0 * self.s {
                    self.flight = Flight::Sitting;
                    self.vel = V::default();
                    self.rest = rng.range(5.0, 11.0);
                }
            }
        }
        true
    }
}
