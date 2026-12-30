//! A web rolled into a ball and thrown away.
use crate::mind::Rect;
use crate::vec2::{v, V};

pub struct Ball {
    pub pos: V,
    pub vel: V,
    pub r: f32,
    pub spin: f32,
    /// In the spider's hands until thrown.
    pub flying: bool,
    pub bounces: u32,
    /// The screen it was rolled up on, which it bounces about on.
    pub room: Rect,
    s: f32,
}

impl Ball {
    pub fn new(pos: V, room: Rect, s: f32) -> Ball {
        Ball { pos, vel: V::default(), r: 0.0, spin: 0.0, flying: false, bounces: 0, room, s }
    }
    /// Up and away toward `side`, -1 for left or 1 for right.
    pub fn throw(&mut self, side: f32) {
        self.flying = true;
        self.vel = v(side * 820.0, -760.0) * self.s;
    }
    /// False once it has left the screen.
    pub fn tick(&mut self, dt: f32) -> bool {
        let area = self.room;
        if !self.flying {
            return true;
        }
        self.vel.y += 1900.0 * self.s * dt;
        self.pos += self.vel * dt;
        self.spin += self.vel.x / self.r.max(1.0) * dt * 0.8;
        let floor = area.max.y - self.r;
        if self.pos.y > floor && self.vel.y > 0.0 {
            self.pos.y = floor;
            self.vel = v(self.vel.x * 0.9, -self.vel.y * 0.52);
            self.bounces += 1;
        }
        let out = self.r * 3.0;
        self.pos.x > area.min.x - out && self.pos.x < area.max.x + out
    }
}
