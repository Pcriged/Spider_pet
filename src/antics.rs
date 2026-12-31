//! Bigger tricks: climbing windows, falling off them, eating flies, bringing messages, kicking pop-ups.
use crate::ball::Ball;
use crate::body::{Stance, REACH};
use crate::carry::GRASP;
use crate::fly::{Flight, Fly};
use crate::mind::{Act, Fx, Mind, Mood, Rect, Senses, Travel};
use crate::scenery::{top_at, Window};
use crate::vec2::{v, Rng, V};
use crate::vitals::{Topic, TOPICS};
use crate::wits::Pace;
use std::f32::consts::FRAC_PI_2;

#[derive(Default)]
pub struct Ride {
    /// Where the window was a moment ago, to move along with it.
    seen: Option<Rect>,
    goal_x: f32,
    drop: f32,
}

/// How far its middle keeps from a window's buttons.
const CLEAR: f32 = GRASP + 8.0;

/// How long it stays by the page after a person's last bit of scrolling.
const HELPING_SECS: f32 = 1.6;
/// How long what it says about the PC can be read.
const TELLING_SECS: f32 = 4.5;

/// How far from the pointer it stands when it means whoever moves that, in body units.
const AT_HAND: f32 = 57.0;
/// Which way the arrow of the pointer lies from its tip.
const ARROW: V = v(0.5, 0.86);

impl Mind {
    pub(crate) fn show_health(&mut self, dt: f32) {
        let s = self.body.s;
        if self.health.hot && self.mood != Mood::Asleep && self.body.stance != Stance::Dead {
            self.next_drip -= dt;
            if self.next_drip <= 0.0 {
                self.next_drip = 0.32;
                let side = if self.rng.unit() < 0.5 { -1.0 } else { 1.0 };
                let at = self.body.world(v(9.0, side * 9.0));
                let drift = v(side * self.rng.range(10.0, 22.0), self.rng.range(-26.0, -14.0)) * s;
                self.emit(Fx::Sweat { at, drift }, 0.75);
            }
        }
        if self.health.tired && self.body.stance == Stance::Ground {
            self.body.crouch = self.body.crouch.max(0.7);
        }
    }

    /// Walks up to whoever it is for and says how one thing about the PC is.
    pub(crate) fn tell(&mut self, to: V, topic: Topic, dt: f32, pointer: V) {
        if self.beats == 0 {
            if !self.wander(to, Pace::Stroll, dt) {
                return;
            }
            // As it is by now, not as it was when it set out.
            let Some((now, text)) = self.vitals.and_then(|v| Some((v.level(topic)?, v.say(topic)?))) else { return self.finish() };
            self.wits.rounds.tell(topic, now);
            self.bubble = Some((text, TELLING_SECS));
            self.beats = 1;
            self.clock = 0.0;
        }
        self.body.vel = V::default();
        self.body.turn_to((pointer - self.body.pos).angle(), 7.0, dt);
        if self.clock < 1.1 {
            let up = self.body.world(v(47.0, 25.0 + (self.clock * 11.0).sin() * 6.0));
            self.body.legs[0].hand = Some(up);
        } else {
            self.body.free_hands();
        }
        if self.clock > TELLING_SECS {
            self.finish();
        }
    }
    /// What it is telling about right now.
    pub(crate) fn telling(&self) -> Option<Topic> {
        if let (Some(Act::Check { topic, .. }), 1) = (&self.now, self.beats) { Some(*topic) } else { None }
    }
    /// Close enough to the pointer to be noticed, but not on top of it or on what is being written.
    /// Where it was put it stays.
    pub(crate) fn beside(&self, pointer: V) -> V {
        let (here, s) = (self.body.pos, self.body.s);
        let in_text = |p: V| self.wits.scene.field.is_some_and(|f| p.x > f.min.x - 24.0 * s && p.x < f.max.x + 24.0 * s && p.y > f.min.y - 24.0 * s && p.y < f.max.y + 24.0 * s);
        if self.staying > 0.0 || (here.dist(pointer) < 260.0 * s && !in_text(here)) {
            return here;
        }
        let range = self.wits.range.unwrap_or(self.work_area);
        let way = (here - pointer).norm_or(v(0.0, 1.0));
        let spots = [0.0, 0.7, -0.7, 1.4, -1.4, 2.1, -2.1].map(|turn| self.off_buttons(range.clamp(pointer + way.rot(turn) * (200.0 * s), 40.0 * s)));
        // In a box that fills the window there is no way round it.
        spots.into_iter().find(|p| !in_text(*p) && p.dist(pointer) > 110.0 * s).unwrap_or(spots[0])
    }
    /// Queues telling about this, or about whatever it thinks is most welcome. False if there is
    /// nothing to tell.
    pub fn check_on_pc(&mut self, about: Option<Topic>, pointer: V) -> bool {
        let Some(vitals) = self.vitals else { return false };
        // Whoever asks is there.
        let senses = Senses { pointer, human: true, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None };
        let to = self.beside(senses.pointer);
        let known = |t: &Topic| vitals.level(*t).is_some();
        let topic = match about {
            Some(topic) => Some(topic).filter(known),
            None => {
                let hope = |t: Topic| if self.wits.brain.is_some() { self.hope_to_tell(t, to, senses) } else { vitals.level(t).unwrap_or(0.0) };
                TOPICS.into_iter().filter(known).max_by(|a, b| hope(*a).total_cmp(&hope(*b)))
            }
        };
        topic.into_iter().for_each(|topic| self.push(Act::Check { to, topic }));
        topic.is_some()
    }

    /// Where to stand to tap on a word: not on that line, clear of the text cursor and the hand, and if
    /// possible of where a menu with better spellings would open. That leaves below and to the left, or
    /// above.
    pub(crate) fn beside_word(&self, word: Rect, pointer: V) -> V {
        let s = self.body.s;
        let (mid, gap, out) = ((word.min + word.max) * 0.5, 44.0 * s, 12.0 * s);
        let screen = self.screen_at(mid);
        let xs = [word.min.x - out, mid.x, word.max.x + out];
        let spots = [word.max.y + gap, word.min.y - gap].into_iter().flat_map(|y| xs.map(|x| v(x, y))).chain([v(word.min.x - gap, mid.y), v(word.max.x + gap, mid.y)]);
        let menu = Rect { min: v(word.min.x, word.max.y), max: v(word.max.x + 220.0 * s, word.max.y + 300.0 * s) };
        let cost = |at: V| {
            let on = |p: V| (1.6 - p.dist(at) / (34.0 * s)).clamp(0.0, 1.0);
            let words = self.wits.proofs.words().iter().filter(|w| **w != word).map(|w| on(v(at.x.clamp(w.min.x, w.max.x), at.y.clamp(w.min.y, w.max.y)))).fold(0.0, f32::max);
            let no_go = screen.clamp(at, 30.0 * s) != at || self.over_buttons(at);
            let on_line = at.y > word.min.y && at.y < word.max.y;
            let in_text = self.wits.scene.field.is_some_and(|f| f.contains(at));
            1.5 * on_line as u8 as f32 + 0.1 * in_text as u8 as f32 + 3.0 * self.wits.scene.caret.map_or(0.0, on) + 2.0 * on(pointer) + words + 0.5 * menu.contains(at) as u8 as f32 + 9.0 * no_go as u8 as f32 + 0.0004 * at.dist(self.body.pos) / s
        };
        spots.min_by(|a, b| cost(*a).total_cmp(&cost(*b))).map_or(mid, |at| screen.clamp(at, 30.0 * s))
    }
    /// The nearest place from which it is in nobody's way when they go on writing: out of the box if there
    /// is any room beside it, and well away from the text cursor.
    fn out_of_the_text(&self, pointer: V) -> V {
        let (here, s) = (self.body.pos, self.body.s);
        let screen = self.screen_at(here);
        let (field, caret) = (self.wits.scene.field, self.wits.scene.caret);
        let beside = field.into_iter().flat_map(|f| [v(f.min.x - 40.0 * s, here.y), v(f.max.x + 40.0 * s, here.y), v(here.x, f.min.y - 40.0 * s), v(here.x, f.max.y + 40.0 * s)]);
        let around = (0..8).map(|i| here + V::from_angle(i as f32 * std::f32::consts::FRAC_PI_4) * (260.0 * s));
        let cost = |at: V| {
            let near = |p: V, reach: f32| (-p.dist(at) / (reach * s)).exp();
            let in_text = field.is_some_and(|f| at.x > f.min.x - 24.0 * s && at.x < f.max.x + 24.0 * s && at.y > f.min.y - 24.0 * s && at.y < f.max.y + 24.0 * s);
            let no_go = screen.clamp(at, 34.0 * s) != at || self.over_buttons(at);
            2.0 * caret.map_or(0.0, |c| near(c, 130.0)) + near(pointer, 60.0) + 0.7 * in_text as u8 as f32 + 0.0007 * at.dist(here) / s + 9.0 * no_go as u8 as f32
        };
        [here].into_iter().chain(beside).chain(around).min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(here)
    }
    /// Runs over and gives it three little taps, if it is still there and nobody is writing again, and
    /// clears off.
    pub(crate) fn tap_word(&mut self, word: Rect, to: V, dt: f32, pointer: V) {
        if self.beats == 0 {
            if self.whim && self.wits.busy_writing() {
                return self.finish();
            }
            if !self.travel_to(to, dt) {
                return;
            }
            self.wits.proofs.look_again();
            (self.beats, self.clock) = (1, 0.0);
        }
        self.body.vel = V::default();
        let s = self.body.s;
        let inside = |x: f32, lo: f32, hi: f32| x.clamp((lo + 3.0).min(hi), (hi - 3.0).max(lo + 3.0).min(hi));
        let at = v(inside(self.body.pos.x, word.min.x, word.max.x), inside(self.body.pos.y, word.min.y, word.max.y));
        let facing = self.beats > 4 || self.body.turn_to((at - self.body.pos).angle(), 14.0, dt);
        match self.beats {
            1 => match self.wits.proofs.seen_again(&word) {
                Some(true) if facing => {
                    self.wits.proofs.tapped();
                    (self.beats, self.clock) = (2, 0.0);
                }
                Some(true) => {}
                // Gone, moved, or nobody to say so.
                Some(false) => self.finish(),
                None if self.clock > 0.8 => self.finish(),
                None => {}
            },
            2..=4 => {
                const TAP: f32 = 0.2;
                let hand = self.hand_for(at);
                self.body.legs[hand].hand = Some(if self.clock > TAP * 0.55 { at } else { self.wound_up(hand, at) });
                if self.clock > TAP {
                    self.emit(Fx::Squiggle { at: at + v(0.0, 2.0 * s) }, 0.8);
                    self.clock = 0.0;
                    self.beats += 1;
                }
            }
            _ => {
                // Well?
                self.body.free_hands();
                self.body.turn_to((pointer - self.body.pos).angle(), 6.0, dt);
                if self.clock > 1.2 || self.wits.busy_writing() {
                    let to = self.out_of_the_text(pointer);
                    self.finish();
                    if to != self.body.pos {
                        self.start_whim(Act::Wander { to, pace: Pace::Dash });
                    }
                }
            }
        }
    }
    /// Somebody wants it to tell them to stop.
    pub fn say_stop(&mut self, pointer: V) {
        let to = self.at_the_hand(pointer);
        self.push(Act::Cross { to, tries: 0, warn: false });
    }
    /// The same with a key, which leaves the pointer where it is. On a button, with something misspelled in
    /// what they are writing, it is about that.
    pub fn asked_to_stop(&mut self, pointer: V) {
        self.queue.retain(|a| !matches!(a, Act::Cross { .. }));
        if matches!(self.now, Some(Act::Cross { .. })) {
            self.abandon();
        }
        let to = self.at_the_hand(pointer);
        let warn = self.wits.buttons.under.is_some() && self.wits.proofs.left_over() > 0;
        self.push(Act::Cross { to, tries: 0, warn });
        self.asked_for();
    }
    /// So near the pointer that its front legs cross right at the tip, but with its body, which catches the
    /// mouse, clear of it. Not where the arrow would hide them, if there is room elsewhere, nor on what is
    /// being written.
    pub(crate) fn at_the_hand(&self, pointer: V) -> V {
        let s = self.body.s;
        let screen = self.screen_at(pointer);
        let way = (self.body.pos - pointer).norm_or(v(0.0, 1.0));
        let cost = |at: V| {
            let no_go = screen.clamp(at, 30.0 * s) != at || self.over_buttons(at);
            let caret = self.wits.scene.caret.map_or(0.0, |c| (1.6 - c.dist(at) / (34.0 * s)).clamp(0.0, 1.0));
            let d = (at - pointer).norm_or(ARROW);
            let hidden = ((d.x * ARROW.x + d.y * ARROW.y - 0.4) * 2.0).clamp(0.0, 1.0);
            // Its body is not to keep anyone from the button.
            let on_it = self.wits.buttons.under.is_some_and(|b| b.frame.min.x - 28.0 * s < at.x && at.x < b.frame.max.x + 28.0 * s && b.frame.min.y - 28.0 * s < at.y && at.y < b.frame.max.y + 28.0 * s);
            9.0 * no_go as u8 as f32 + 3.0 * caret + 2.0 * on_it as u8 as f32 + hidden + 0.001 * at.dist(self.body.pos) / s
        };
        let spots = [0.0, 0.6, -0.6, 1.2, -1.2, 1.9, -1.9, 2.6, -2.6].map(|turn| pointer + way.rot(turn) * (AT_HAND * s));
        spots.into_iter().min_by(|a, b| cost(*a).total_cmp(&cost(*b))).map_or(pointer, |at| screen.clamp(at, 30.0 * s))
    }
    /// Front legs up and apart, down into a cross, and once more for those who did not get it.
    pub(crate) fn cross(&mut self, to: V, tries: u8, warn: bool, dt: f32, pointer: V) {
        let s = self.body.s;
        if self.beats == 0 {
            // They have something better to do than look at it.
            if self.whim && (self.wits.hands_full() || warn && self.wits.buttons.under.is_none()) {
                return self.finish();
            }
            if !self.travel_to(to, dt) {
                return;
            }
            if tries < 3 && (pointer.dist(self.body.pos) - AT_HAND * s).abs() > 25.0 * s {
                self.now = Some(Act::Cross { to: self.at_the_hand(pointer), tries: tries + 1, warn });
                return;
            }
            (self.beats, self.clock) = (1, 0.0);
        }
        self.body.vel = V::default();
        let facing = self.body.turn_to((pointer - self.body.pos).angle(), 14.0, dt);
        if self.beats == 1 {
            if !facing && self.clock < 0.6 {
                return;
            }
            (self.beats, self.clock) = (2, 0.0);
            if warn {
                self.wits.buttons.told();
            }
        }
        // How far crossed: 0 is up and apart. It comes down fast and goes up at leisure.
        let t = self.clock;
        let crossed = if t < 0.22 { 0.0 } else if t < 0.32 { (t - 0.22) / 0.1 } else if t < 0.75 { 1.0 } else if t < 0.95 { 1.0 - 0.8 * (t - 0.75) / 0.2 } else if t < 1.05 { 0.2 + 0.8 * (t - 0.95) / 0.1 } else { 1.0 };
        for leg in [0, 4] {
            let out = crate::body::side(leg);
            let (apart, over) = (v(50.0, 27.0 * out), v(56.0, -15.0 * out));
            let foot = self.body.world(apart.lerp(over, crossed));
            // With the elbows out they meet in front of its face, not under its chin.
            (self.body.legs[leg].hand, self.body.legs[leg].elbow) = (Some(foot), 13.0 * crossed);
        }
        let landed = |at: f32| t >= at && t - dt < at;
        if landed(0.32) || landed(1.05) {
            let at = self.body.world(v(45.0, 0.0));
            self.emit(Fx::Halt { at }, 0.7);
        }
        if t > 2.9 {
            self.finish();
        }
    }
    /// Somebody wants to know where this is.
    pub fn show_where(&mut self, thing: Rect, pointer: V) {
        let to = self.beside_word(self.middle_of(thing), pointer);
        self.push(Act::Show { thing, to });
    }
    /// Where to tap on it. Near the edge it might as well be the button next to it that is meant.
    fn middle_of(&self, thing: Rect) -> Rect {
        let (mid, size) = ((thing.min + thing.max) * 0.5, thing.max - thing.min);
        let half = v((size.x * 0.4).min(110.0 * self.body.s), size.y.min(90.0 * self.body.s)) * 0.5;
        Rect { min: mid - half, max: mid + half }
    }
    /// Runs over, gives it three little taps and keeps a foot on it for a while. It never clicks.
    pub(crate) fn show(&mut self, thing: Rect, to: V, dt: f32, pointer: V) {
        if self.beats == 0 {
            if !self.travel_to(to, dt) {
                return;
            }
            (self.beats, self.clock) = (1, 0.0);
        }
        self.body.vel = V::default();
        let inside = |x: f32, lo: f32, hi: f32| x.clamp((lo + 3.0).min(hi), (hi - 3.0).max(lo + 3.0).min(hi));
        let middle = self.middle_of(thing);
        let at = v(inside(self.body.pos.x, middle.min.x, middle.max.x), inside(self.body.pos.y, middle.min.y, middle.max.y));
        if !self.body.turn_to((at - self.body.pos).angle(), 14.0, dt) && self.beats < 4 {
            return self.clock = 0.0;
        }
        const TAP: f32 = 0.24;
        let hand = self.hand_for(at);
        let raised = self.beats < 4 && self.clock < TAP * 0.55;
        self.body.legs[hand].hand = Some(if raised { self.wound_up(hand, at) } else { at });
        if self.beats < 4 {
            if self.clock > TAP {
                self.emit(Fx::Here { at }, 0.8);
                self.clock = 0.0;
                self.beats += 1;
            }
            return;
        }
        // Whoever ordered it need not wait any longer.
        while let Some(Act::Done(id)) = self.queue.front() {
            self.finished = self.finished.max(*id);
            self.queue.pop_front();
        }
        // Until they are there, or want something else.
        let seen = thing.contains(pointer) && self.clock > 1.0;
        if self.clock > if self.queue.is_empty() { 6.0 } else { 0.5 } || seen {
            self.finish();
        }
    }
    /// The misspelled word it is tapping on right now.
    pub(crate) fn pointing_out(&self) -> Option<Rect> {
        if let (Some(Act::Tap { word, .. }), 2..) = (&self.now, self.beats) { Some(*word) } else { None }
    }
    /// All spelled right.
    pub(crate) fn cheer(&mut self) {
        for i in 0..8u8 {
            let fling = V::from_angle(self.rng.range(-2.5, -0.6)) * (self.rng.range(35.0, 75.0) * self.body.s);
            self.emit(Fx::Confetti { at: self.body.pos, fling, hue: i }, 1.1);
        }
        self.start_whim(Act::Hop);
    }

    /// Comes in on a thread, down to its own spot.
    pub fn arrive(&mut self) {
        let to = self.home();
        self.begin(Act::Drop { to });
    }

    /// Moves body and planted feet together.
    pub(crate) fn shift(&mut self, by: V) {
        self.body.pos += by;
        for leg in &mut self.body.legs {
            leg.foot += by;
        }
    }

    pub(crate) fn ride_window(&mut self, dt: f32, senses: Senses) {
        let s = self.body.s;
        let Some(window) = senses.ledge else {
            // Nothing underfoot any more.
            return if self.beats == 0 { self.finish() } else { self.start_whim(Act::Fall) };
        };
        let left = window.min.x + 34.0 * s;
        // Not onto its buttons, which someone may want to click.
        let size = window.max - window.min;
        let buttons = self.windows.iter().find(|w| (w.frame.max - w.frame.min).dist(size) < 3.0).map_or(0.0, |w| w.buttons.x);
        let right = (window.max.x - (buttons + CLEAR * s).max(34.0 * s)).max(left);
        if self.beats == 0 {
            if self.travel.is_none() {
                self.ride.goal_x = self.body.pos.x.clamp(left, right);
            }
            if self.travel_to(v(self.ride.goal_x.clamp(left, right), window.min.y), dt) {
                self.beats = 1;
                self.clock = 0.0;
                self.ride.seen = Some(window);
                self.ride.goal_x = if self.body.pos.x - left > right - self.body.pos.x { left } else { right };
            }
            return;
        }
        if let Some(was) = self.ride.seen.replace(window) {
            let moved = window.min - was.min;
            if moved.len() > 0.0 {
                self.shift(moved);
                self.ride.goal_x += moved.x;
                if let Some(top) = &mut self.silk {
                    *top += moved;
                }
            }
        }
        let goal_x = self.ride.goal_x.clamp(left, right);
        match self.beats {
            // Along the title bar, to the far end.
            1 => {
                if self.body.run_to(v(goal_x, window.min.y), 135.0 * s, dt) {
                    self.beats = 2;
                    self.clock = 0.0;
                }
            }
            // Take in the view.
            2 => {
                self.body.vel = V::default();
                self.body.turn_to(FRAC_PI_2, 5.0, dt);
                if self.clock > 2.2 {
                    let room = window.max.y + 150.0 * s < self.work_area.max.y;
                    self.beats = if room { 3 } else { 6 };
                    self.ride.goal_x = goal_x.lerp_to((left + right) * 0.5, self.rng.range(0.2, 0.9));
                }
            }
            // Down the face of the window to its bottom edge.
            3 => {
                if self.body.run_to(v(goal_x, window.max.y), 330.0 * s, dt) {
                    self.beats = 4;
                    self.clock = 0.0;
                    self.ride.drop = 0.0;
                    self.body.stance = Stance::Dangle;
                    self.silk = Some(v(goal_x, window.max.y));
                }
            }
            // Hang below it for a while, then climb back up.
            4 | 5 => {
                let out = self.beats == 4;
                self.ride.drop = (self.ride.drop + dt * if out { 95.0 } else { -120.0 }).clamp(0.0, 105.0);
                self.body.turn_to(if out { FRAC_PI_2 } else { -FRAC_PI_2 }, 6.0, dt);
                let sway = (self.clock * 1.9).sin() * self.ride.drop * 0.1;
                self.body.pos = v(goal_x + sway * s, window.max.y + self.ride.drop * s);
                if out && self.clock > 6.5 {
                    self.beats = 5;
                } else if !out && self.ride.drop <= 0.0 {
                    self.silk = None;
                    self.body.stance = Stance::Ground;
                    self.body.plant_all();
                    self.beats = 6;
                }
            }
            _ => {
                self.ride.seen = None;
                self.finish();
                self.next_whim = 0.5;
                self.quiet = 7.0;
            }
        }
    }
    /// Title bars it could go to, front to back: the window, and from where to where. Those of
    /// maximised windows count, though such a window has no edges to stand on otherwise.
    pub(crate) fn title_bars(&self) -> Vec<(Window, f32, f32)> {
        let s = self.body.s;
        let area = self.wits.range.unwrap_or(self.work_area);
        let bar = |w: &Window| (*w, (w.frame.min.x + 34.0 * s).max(area.min.x), (w.frame.max.x - (w.buttons.x + CLEAR * s).max(34.0 * s)).min(area.max.x));
        let on_screen = |w: &&Window| !w.covered && w.frame.min.y > area.min.y - 40.0 * s && w.frame.min.y < area.max.y - 60.0 * s;
        self.windows.iter().filter(on_screen).take(2).map(bar).filter(|(_, from, to)| to > from).collect()
    }
    /// Whether `at` is on a title bar that can be seen there, and if so, whose.
    pub(crate) fn on_title(&self, at: V) -> Option<Window> {
        let s = self.body.s;
        let on = |w: &&Window| !w.covered && at.x > w.frame.min.x && at.x < w.frame.max.x && at.y > w.frame.min.y - 12.0 * s && at.y < w.frame.min.y + 44.0 * s;
        self.windows.iter().find(on).filter(|w| top_at(&self.windows, v(at.x, at.y.max(w.frame.min.y + 1.0)), 0.0).is_some_and(|t| t.id == w.id)).copied()
    }
    /// The minimise, maximise and close buttons it would be in the way of at `at`.
    fn buttons_under(&self, at: V) -> Option<Rect> {
        let reach = (GRASP + 3.0) * self.body.s;
        self.windows.iter().filter(|w| !w.covered).find_map(|w| {
            let b = w.button_area()?;
            let near = v(at.x.clamp(b.min.x, b.max.x), at.y.clamp(b.min.y, b.max.y));
            // Unless another window lies over them.
            (near.dist(at) < reach && top_at(&self.windows, b.min.lerp(b.max, 0.5), 0.0).is_some_and(|t| t.id == w.id)).then_some(b)
        })
    }
    pub fn over_buttons(&self, at: V) -> bool {
        self.buttons_under(at).is_some()
    }
    /// The nearest spot beside them, if `at` is on some.
    pub(crate) fn off_buttons(&self, mut at: V) -> V {
        for _ in 0..3 {
            let Some(b) = self.buttons_under(at) else { break };
            at.x = b.min.x - CLEAR * self.body.s;
        }
        at
    }

    /// Queues a dangle from the title bar of this window. False if it has none to offer.
    pub fn hang_from(&mut self, window: isize) -> bool {
        let Some((w, from, to)) = self.title_bars().into_iter().find(|(w, ..)| w.id == window) else { return false };
        let along = self.rng.range(from, to) - w.frame.min.x;
        let (length, secs) = (self.rng.range(55.0, 100.0), self.rng.range(6.0, 11.0));
        self.push(Act::Hang { window, along, length, secs });
        true
    }
    /// Where on the title bar the thread is tied.
    pub(crate) fn knot(&self, w: &Window, along: f32) -> V {
        v(w.frame.min.x + along.min(w.frame.max.x - w.frame.min.x), w.frame.min.y + 26.0 * self.body.s)
    }
    pub(crate) fn hang(&mut self, window: isize, along: f32, length: f32, secs: f32, dt: f32) {
        let s = self.body.s;
        let Some(w) = self.windows.iter().find(|w| w.id == window && !w.covered).copied() else {
            return if self.beats == 0 { self.finish() } else { self.start_whim(Act::Fall) };
        };
        let knot = self.knot(&w, along);
        match self.beats {
            0 => {
                if self.travel_to(knot, dt) {
                    self.beats = 1;
                    self.clock = 0.0;
                }
            }
            // Ties on and turns over.
            1 => {
                self.body.pos = knot;
                self.body.vel = V::default();
                if self.body.turn_to(FRAC_PI_2, 6.0, dt) && self.clock > 0.35 {
                    self.beats = 2;
                    self.clock = 0.0;
                    self.ride.drop = 0.0;
                    self.body.stance = Stance::Dangle;
                }
            }
            // Down, and up again when it has had enough.
            2 | 3 => {
                let out = self.beats == 2;
                self.ride.drop = (self.ride.drop + dt * if out { 95.0 } else { -130.0 }).clamp(0.0, length);
                self.body.turn_to(if out { FRAC_PI_2 } else { -FRAC_PI_2 }, 6.0, dt);
                let sway = (self.clock * 1.9).sin() * self.ride.drop * 0.12;
                self.body.pos = knot + v(sway, self.ride.drop) * s;
                self.silk = Some(knot);
                if out && self.clock > secs {
                    self.beats = 3;
                } else if !out && self.ride.drop <= 0.0 {
                    self.silk = None;
                    self.body.stance = Stance::Ground;
                    self.body.plant_all();
                    self.next_whim = 0.5;
                    self.finish();
                }
            }
            _ => self.finish(),
        }
    }
    /// Enough dangling: back up, now.
    pub(crate) fn stop_hanging(&mut self) {
        if self.beats == 2 {
            self.beats = 3;
        }
    }
    pub fn riding(&self) -> bool {
        matches!(self.now, Some(Act::Ride)) || self.queue.iter().any(|a| matches!(a, Act::Ride))
    }

    /// False when the web is still needed. Nothing to clean is fine too: it says so.
    pub fn tidy(&mut self) -> bool {
        if self.alert.is_some() || self.job.is_some() {
            return false;
        }
        self.message = None;
        if self.web.is_none() && !matches!(self.now, Some(Act::CleanUp)) {
            self.push(Act::Say { text: "Nothing to clean up".into(), secs: 2.5 });
        } else {
            self.push(Act::CleanUp);
        }
        true
    }

    /// Hauls the web in, rolls it up, winds up and throws it off the screen.
    pub(crate) fn clean_up(&mut self, dt: f32) {
        const REELING_SECS: f32 = 2.3;
        let s = self.body.s;
        let hands = self.body.world(v(46.0, 0.0));
        match self.beats {
            0 => {
                let Some(web) = &self.web else { return self.finish() };
                // Stands where it can reach the middle, facing it.
                let middle = web.hub;
                if !self.approach(middle, dt) {
                    return;
                }
                self.beats = 1;
                self.clock = 0.0;
                self.ball = Some(Ball::new(hands, self.screen_at(middle), s));
            }
            1 => {
                let done = (self.clock / REELING_SECS).min(1.0);
                if let Some(web) = &mut self.web {
                    web.reel_in(hands, done, dt);
                }
                if let Some(ball) = &mut self.ball {
                    ball.pos = hands;
                    ball.r = (4.0 + 15.0 * done.sqrt()) * s;
                    ball.spin += (6.0 + 8.0 * done) * dt;
                }
                // Hand over hand.
                for (leg, phase) in [(0usize, 0.0f32), (4, 0.5)] {
                    let p = (self.clock * 3.2 + phase).fract();
                    let grip = v(74.0 - 30.0 * p, crate::body::side(leg) * (13.0 + 9.0 * (p * 3.14).sin()));
                    self.body.legs[leg].hand = Some(self.body.world(grip));
                }
                self.body.abdomen_wiggle = (self.clock * 14.0).sin() * 0.06;
                if done >= 1.0 {
                    self.web = None;
                    self.beats = 2;
                    self.clock = 0.0;
                }
            }
            2 => {
                // Turns to the nearer side of the screen and draws back.
                let side = self.throwing_side();
                let aimed = self.body.turn_to(if side > 0.0 { -0.5 } else { -FRAC_PI_2 * 2.0 + 0.5 }, 11.0, dt);
                self.body.crouch = (self.clock / 0.35).min(1.0);
                let held = self.body.world(v(46.0 - 14.0 * self.body.crouch, 0.0));
                self.hold_ball(held);
                if aimed && self.clock > 0.5 {
                    self.beats = 3;
                    self.clock = 0.0;
                    self.body.crouch = 0.0;
                    if let Some(ball) = &mut self.ball {
                        ball.throw(side);
                    }
                }
            }
            _ => {
                for leg in [0, 4] {
                    self.body.legs[leg].hand = Some(self.body.world(v(58.0, 13.0 * crate::body::side(leg))));
                }
                let t = (self.clock / 0.3).min(1.0);
                self.body.altitude = 4.0 * t * (1.0 - t) * 0.3;
                if self.clock > 0.6 {
                    self.body.altitude = 0.0;
                    self.next_whim = 2.0;
                    self.finish();
                }
            }
        }
    }
    fn throwing_side(&self) -> f32 {
        let room = self.ball.as_ref().map_or(self.work_area, |b| b.room);
        if self.body.pos.x > (room.min.x + room.max.x) * 0.5 { 1.0 } else { -1.0 }
    }
    fn hold_ball(&mut self, at: V) {
        let r = self.ball.as_ref().map_or(0.0, |b| b.r);
        for leg in [0, 4] {
            let grip = V::from_angle(self.body.heading).perp() * (r * 0.9 * crate::body::side(leg));
            self.body.legs[leg].hand = Some(at + grip);
        }
        if let Some(ball) = &mut self.ball {
            ball.pos = at;
        }
    }

    pub(crate) fn fall(&mut self, dt: f32) {
        let s = self.body.s;
        if self.beats == 0 {
            if self.clock <= dt * 1.01 {
                self.fall_from = self.body.pos.y;
            }
            let from = v(self.body.pos.x, self.fall_from);
            let floor = crate::scenery::landing(&self.windows, from, 30.0 * s, self.work_area.max.y - 34.0 * s);
            self.silk = None;
            self.body.free_hands();
            self.body.stance = Stance::Air;
            self.body.vel.y += 2600.0 * s * dt;
            self.body.heading += 7.0 * dt;
            self.body.abdomen = self.body.heading;
            let step = v(0.0, self.body.vel.y * dt);
            self.body.pos += step;
            if self.body.pos.y >= floor {
                self.body.pos.y = floor;
                self.body.vel = V::default();
                self.body.stance = Stance::Ground;
                self.body.plant_all();
                self.beats = 1;
                self.clock = 0.0;
                let at = self.body.pos;
                self.emit(Fx::Dust { at }, 0.5);
                for i in 0..3 {
                    self.emit(Fx::Star { at, phase: i as f32 * 2.1 }, 1.5);
                }
            }
            return;
        }
        self.body.crouch = 1.0;
        if self.clock > 1.5 {
            self.finish();
        }
    }

    pub(crate) fn play_dead(&mut self, secs: f32, dt: f32) {
        self.body.vel = V::default();
        self.body.stance = Stance::Dead;
        // Topples, twitches, lies still.
        self.body.heading += if self.clock < 0.3 { 4.0 * dt } else { 0.0 };
        self.body.abdomen = self.body.heading;
        if self.clock > secs {
            self.body.stance = Stance::Ground;
            self.body.plant_all();
            let at = self.body.pos;
            self.emit(Fx::Dust { at }, 0.4);
            self.finish();
        }
    }

    pub fn release_fly(&mut self) {
        let mut rng = Rng::new(self.rng.range(1.0, 1e9) as u32);
        self.fly = Some(Fly::arrive(self.work_area, self.body.s, &mut rng));
    }
    pub(crate) fn tend_flies(&mut self, dt: f32, senses: Senses) {
        if self.flies_on && self.fly.is_none() && !senses.fullscreen {
            self.fly_due -= dt;
            if self.fly_due <= 0.0 {
                self.release_fly();
            }
        }
        let mut rng = Rng::new(self.rng.range(1.0, 1e9) as u32);
        let Some(fly) = &mut self.fly else { return };
        if senses.fullscreen || !fly.tick(dt, self.work_area, senses.pointer, self.web.as_ref(), &mut rng) {
            self.fly = None;
        }
        self.fly_due = self.rng.range(280.0, 620.0);
    }

    pub(crate) fn hunt_fly(&mut self, dt: f32) {
        let s = self.body.s;
        let Some(fly) = &self.fly else { return };
        let (at, flight) = (fly.pos, fly.flight);
        let to = at - self.body.pos;
        self.quiet = 0.0;
        self.mood = Mood::Idle;
        self.next_whim = 4.0;
        self.stalking = true;
        if !fly.catchable() {
            // Follow it with its eyes, and a few steps.
            self.fly_wiggle = 0.0;
            self.body.turn_to(to.angle(), 3.0, dt);
            self.body.vel = V::default();
            return;
        }
        let range = if flight == Flight::Stuck { 90.0 } else { 190.0 };
        if to.len() > range * s {
            self.fly_wiggle = 0.0;
            self.body.run_to(at, if flight == Flight::Stuck { 300.0 } else { 210.0 } * s, dt);
            return;
        }
        self.body.vel = V::default();
        self.body.turn_to(to.angle(), 7.0, dt);
        self.body.crouch += (1.0 - self.body.crouch) * (1.0 - (-8.0 * dt).exp());
        self.fly_wiggle += dt;
        self.body.abdomen_wiggle = (self.body.clock * 30.0).sin() * 0.17;
        if self.fly_wiggle > 0.55 {
            self.fly_wiggle = 0.0;
            self.stalking = false;
            self.start_whim(Act::Snatch { at });
            self.travel = Some(Travel::Crouch { t: 0.0 });
            // Sometimes the fly sees it coming.
            if self.rng.unit() < 0.3 {
                let mut rng = Rng::new(self.rng.range(1.0, 1e9) as u32);
                let area = self.work_area;
                if let Some(fly) = &mut self.fly {
                    fly.startle(area, &mut rng);
                }
            }
        }
    }

    pub(crate) fn snatch(&mut self, at: V, dt: f32) {
        let s = self.body.s;
        if self.beats == 0 {
            let dir = (at - self.body.pos).norm_or(V::from_angle(self.body.heading));
            if self.travel.is_some() && !self.advance(at - dir * (REACH * 0.7 * s), dir.angle(), 1.0, dt) {
                return;
            }
            self.clock = 0.0;
            if self.fly.as_ref().is_some_and(|f| f.catchable() && f.pos.dist(at) < 30.0 * s) {
                self.fly = None;
                self.beats = 2;
                self.bubble = Some(("Yum!".into(), 1.8));
            } else {
                self.beats = 1;
                self.bubble = Some(("Drat".into(), 1.2));
            }
        }
        if self.beats == 2 {
            // Both hands to the mouth, crumbs everywhere.
            for leg in [0, 4] {
                let chew = (self.clock * 24.0 + leg as f32).sin() * 3.0;
                self.body.legs[leg].hand = Some(self.body.world(v(30.0 + chew, 6.0 * crate::body::side(leg))));
            }
            if (self.clock * 9.0) as u32 != ((self.clock - dt) * 9.0) as u32 {
                let mouth = self.body.world(v(29.0, 0.0));
                let fling = V::from_angle(self.rng.range(0.0, 6.28)) * (self.rng.range(10.0, 26.0) * s);
                self.emit(Fx::Crumb { at: mouth, fling }, 0.6);
            }
        }
        if self.clock > if self.beats == 2 { 1.7 } else { 0.7 } {
            self.finish();
        }
    }

    /// Up a thread and off the top of the screen; true once out of sight.
    pub(crate) fn climb_out(&mut self, dt: f32) -> bool {
        let s = self.body.s;
        self.body.stance = Stance::Dangle;
        self.body.turn_to(-FRAC_PI_2, 14.0, dt);
        let top = self.work_area.min.y - 95.0 * s;
        self.silk = Some(v(self.body.pos.x, top));
        self.body.vel = V::default();
        self.body.pos.y -= (500.0 + self.clock * 2200.0) * s * dt;
        self.body.pos.y <= top
    }

    pub(crate) fn remind(&mut self, text: String, secs: f32, dt: f32, senses: Senses) {
        let s = self.body.s;
        let area = self.work_area;
        let stop = area.min.y + (area.max.y - area.min.y) * 0.2;
        match self.beats {
            0 => {
                if self.climb_out(dt) {
                    self.beats = 1;
                    self.clock = 0.0;
                    self.body.pos = v((area.min.x + area.max.x) * 0.5, area.min.y - 90.0 * s);
                    self.body.heading = FRAC_PI_2;
                    self.body.abdomen = FRAC_PI_2;
                    self.body.plant_all();
                    self.silk = Some(self.body.pos);
                }
            }
            1 | 2 => {
                self.silk = Some(v(self.body.pos.x, area.min.y));
                let left = stop - self.body.pos.y;
                self.body.pos.y += (left * 3.0).clamp(0.0, 900.0 * s) * dt;
                self.body.pos.x = (area.min.x + area.max.x) * 0.5 + (self.clock * 1.7).sin() * 9.0 * s;
                if left < 14.0 * s && self.beats == 1 {
                    self.beats = 2;
                    self.clock = 0.0;
                }
                if self.beats == 2 {
                    self.bubble = Some((text, 0.4));
                    // Reaching for it with the mouse counts as having read it.
                    let taken = senses.human && senses.pointer.dist(self.body.pos) < 48.0 * s && self.clock > 1.0;
                    if taken || self.clock > secs {
                        self.beats = 3;
                        self.clock = 0.0;
                    }
                }
            }
            _ => {
                if self.climb_out(dt) {
                    let to = self.home();
                    self.finish();
                    self.start_whim(Act::Drop { to });
                }
            }
        }
    }

    /// A person is scrolling at `at`: go and haul that page for them, unless there is real work on.
    pub fn help_scroll(&mut self, at: V, down: f32) {
        let Some(window) = self.scrolled(Some(at)) else { return };
        if let (Some(Act::Scroll { at: Some(spot), .. }), true) = (self.now.clone(), self.helping > 0.0 && self.queue.is_empty()) {
            if self.scrolled(Some(spot)).is_some_and(|w| w.id == window.id) {
                self.helping = HELPING_SECS;
                self.now = Some(Act::Scroll { at: Some(spot), down: 4.0 * down.signum() });
                return;
            }
            self.finish(); // On to another window.
        }
        self.itch += down;
        let writing = self.has_message() && !self.web.as_ref().is_some_and(crate::web::Web::woven);
        let free = (self.now.is_none() || self.whim) && self.queue.is_empty() && self.alert.is_none() && self.job.is_none() && !writing;
        // Fine wheels and light touches come in crumbs.
        if free && self.itch.abs() > 0.3 {
            let down = 4.0 * self.itch.signum();
            self.itch = 0.0;
            self.push(Act::Scroll { at: Some(at), down });
            self.helping = HELPING_SECS;
        }
    }

    /// The window a scroll is for: the one at that spot, or the one in front.
    pub(crate) fn scrolled(&self, at: Option<V>) -> Option<crate::scenery::Window> {
        match at {
            Some(at) => crate::scenery::top_at(&self.windows, at, 0.0),
            None => self.windows.first().copied(),
        }
    }

    /// Stands on the window's top edge and moves the page hand over hand: reels it in to
    /// scroll down, pays it out to scroll up.
    pub(crate) fn haul(&mut self, window: crate::scenery::Window, at: Option<V>, down: f32, dt: f32) {
        let s = self.body.s;
        let frame = window.frame;
        if self.beats == 0 {
            let x = at.map_or((frame.min.x + frame.max.x) * 0.5, |p| p.x);
            let (left, right) = (frame.min.x + 58.0 * s, frame.max.x - 58.0 * s);
            let x = if left < right { x.clamp(left, right) } else { (left + right) * 0.5 };
            // Near the top of the screen it stands just inside, or there would be little of it to see.
            let y = (frame.min.y - 4.0 * s).max(self.work_area.min.y + 54.0 * s);
            if !self.travel_to(v(x, y), dt) || !self.body.turn_to(FRAC_PI_2, 16.0, dt) {
                return;
            }
            self.last_touch = at.unwrap_or(v(x, (frame.min.y + frame.max.y) * 0.5));
            self.beats = 1;
            self.clock = 0.0;
        }
        let helping = self.helping > 0.0;
        if helping {
            self.helping -= dt;
            if self.helping <= 0.0 || !self.queue.is_empty() {
                return self.finish();
            }
            // Between swipes it keeps hold of the page and waits.
            if self.helping < HELPING_SECS - 0.35 && self.beats > 2 {
                self.clock -= dt;
                self.body.crouch += (0.2 - self.body.crouch) * (1.0 - (-8.0 * dt).exp());
                return;
            }
        }
        const GRIP: f32 = 0.62;
        let (near, reach) = (31.0 * s, 33.0 * s);
        let cycle = 0.44 / self.haste();
        let hauled = -down.signum();
        self.body.vel = V::default();
        for (leg, late, wide) in [(0usize, 0.0f32, 13.0), (4, 0.5, 13.0), (1, 0.5, 27.0), (5, 0.0, 27.0)] {
            let t = (self.clock / cycle + late).fract();
            // Slowly with the page, then quickly back through the air for the next hold.
            let k = if t < GRIP { t / GRIP } else { 1.0 - (t - GRIP) / (1.0 - GRIP) };
            let k = if hauled < 0.0 { 1.0 - k } else { k };
            let lift = if t < GRIP { 0.0 } else { ((t - GRIP) / (1.0 - GRIP) * std::f32::consts::PI).sin() * 7.0 * s };
            let out = if self.body.hip(leg).x < self.body.pos.x { -1.0 } else { 1.0 };
            self.body.legs[leg].hand = Some(self.body.pos + v(out * (wide * s + lift), near + reach * k - (wide - 13.0) * 0.6 * s));
        }
        // Throws its weight into every stroke.
        let effort = 0.5 - 0.5 * (self.clock / cycle * 2.0 * std::f32::consts::TAU).cos();
        self.settle_lean(v(0.0, hauled * (3.0 + 11.0 * effort) * s), dt);
        self.body.crouch = 0.25 + 0.5 * effort;
        let offset = self.page.map_or(0.0, |p| p.offset) + hauled * reach / (GRIP * cycle) * dt;
        self.page = Some(crate::mind::Page { at: self.body.pos + v(0.0, 62.0 * s) - self.lean, offset, shown: (self.clock * 7.0).min(1.0) });
        let strokes = (self.clock / (cycle * 0.5)) as u32;
        if strokes >= self.beats {
            self.beats = strokes + 1;
            if (down.abs() >= 6.0 || strokes > 14) && strokes % 3 == 2 {
                let drift = v(self.rng.range(-16.0, 16.0), -26.0) * s;
                self.emit(Fx::Sweat { at: self.body.pos - v(0.0, 8.0 * s), drift }, 0.6);
            }
            if !helping && strokes as f32 >= down.abs().clamp(4.0, 8.0) {
                self.finish();
            }
        }
    }

    pub(crate) fn kick(&mut self, target: Rect, dt: f32) {
        let s = self.body.s;
        let spot = v(target.min.x, (target.min.y + target.max.y) * 0.5);
        if self.beats == 0 {
            if !self.travel_to(spot - v(50.0 * s, 0.0), dt) || !self.body.turn_to(0.0, 16.0, dt) {
                return;
            }
            self.beats = 1;
            self.clock = 0.0;
        }
        let swinging = self.clock > 0.34;
        self.body.crouch = if swinging { 0.0 } else { (self.clock / 0.3).min(1.0) };
        for leg in [0, 4] {
            let y = 9.0 * crate::body::side(leg) * s;
            let x = if swinging { 14.0 } else { -26.0 };
            self.body.legs[leg].hand = Some(spot + v(x * s, y));
        }
        if swinging && self.beats == 1 {
            self.beats = 2;
            self.kicked = true;
            self.emit(Fx::Dust { at: spot }, 0.4);
            for i in 0..2 {
                self.emit(Fx::Star { at: spot, phase: i as f32 * 3.0 }, 0.7);
            }
        }
        if self.clock > 0.75 {
            self.finish();
        }
    }
}

trait Toward {
    fn lerp_to(self, other: f32, t: f32) -> f32;
}
impl Toward for f32 {
    fn lerp_to(self, other: f32, t: f32) -> f32 {
        self + (other - self) * t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::Brain;
    use crate::nursery::{spider, SCREEN};

    fn window(id: isize, x: f32, y: f32, w: f32, h: f32) -> Window {
        Window { id, frame: Rect { min: v(x, y), max: v(x + w, y + h) }, filled: false, covered: false, buttons: v(175.0, 46.0) }
    }
    fn maximised() -> Window {
        Window { frame: SCREEN, filled: true, ..window(1, 0.0, 0.0, 1.0, 1.0) }
    }
    fn senses(ledge: Option<Rect>) -> Senses {
        Senses { pointer: v(300.0, 900.0), human: true, untouched: 1.0, away: 1.0, fullscreen: false, ledge }
    }
    fn on(windows: Vec<Window>, seed: u32) -> Mind {
        let mut m = spider(Some(Brain::hatch()), seed);
        m.hunt.on = false;
        m.weave_after = None;
        m.windows = windows;
        m
    }

    /// Where its front feet are, and whether they are on the wrong sides.
    fn hands(m: &Mind) -> ([V; 2], bool) {
        let feet = [0, 4].map(|i| m.body.legs[i].foot);
        let along = V::from_angle(m.body.heading).perp();
        let across = |p: V| (p.x - m.body.pos.x) * along.x + (p.y - m.body.pos.y) * along.y;
        (feet, across(feet[0]) < -5.0 * m.body.s && across(feet[1]) > 5.0 * m.body.s)
    }
    #[test]
    fn stop_is_two_crossed_legs_right_at_the_pointer() {
        for (i, hand) in [v(300.0, 900.0), v(1500.0, 200.0), v(960.0, 560.0), v(4.0, 4.0), v(1915.0, 1135.0)].into_iter().enumerate() {
            let mut m = on(vec![window(1, 300.0, 200.0, 900.0, 600.0)], 7 + i as u32);
            m.body.pos = v(960.0, 700.0);
            m.say_stop(hand);
            let there = Senses { pointer: hand, ..senses(None) };
            let (mut crossed, mut signs) = (0, 0);
            for _ in 0..60 * 12 {
                m.tick(1.0 / 60.0, there);
                signs += m.effects.iter().any(|e| matches!(e.fx, Fx::Halt { .. }) && e.age == 0.0) as i32;
                if m.doing() == "cross" && hands(&m).1 {
                    crossed += 1;
                    let (feet, s) = (hands(&m).0, m.body.s);
                    assert!(feet.iter().all(|f| f.dist(hand) < 34.0 * s), "{feet:?} is not at {hand:?}");
                    assert!(m.body.pos.dist(hand) > crate::carry::GRASP * s + 5.0, "it would catch their clicks");
                }
            }
            assert!(crossed > 90 && m.doing() != "cross", "for a good while, and then it is over: {crossed}");
            assert!(m.body.legs.iter().all(|l| l.hand.is_none() && l.elbow == 0.0));
            assert!(signs >= 2, "{signs}");
        }
    }
    #[test]
    fn it_goes_after_a_pointer_that_moves_on_but_not_for_ever() {
        let mut m = on(vec![], 3);
        m.body.pos = v(960.0, 700.0);
        m.say_stop(v(300.0, 300.0));
        let run = |m: &mut Mind, hand: &dyn Fn(f32) -> V| {
            (0..60 * 20).find_map(|i| {
                let at = hand(i as f32 / 60.0);
                m.tick(1.0 / 60.0, Senses { pointer: at, ..senses(None) });
                (m.body.legs[0].hand.is_some()).then_some(m.body.pos.dist(at) / m.body.s)
            })
        };
        let gap = run(&mut m, &|t| if t < 0.25 { v(300.0, 300.0) } else { v(1200.0, 420.0) }).unwrap();
        assert!((gap - AT_HAND).abs() < 26.0, "{gap}");
        let mut m = on(vec![], 3);
        m.say_stop(v(300.0, 300.0));
        assert!(run(&mut m, &|t| v(900.0 + 700.0 * (t * 3.0).sin(), 500.0 + 300.0 * (t * 2.0).cos())).is_some(), "it does it where it is then");
    }
    #[test]
    fn the_arrow_does_not_hide_its_legs() {
        let mut m = on(vec![], 3);
        // Straight below right, which is where it lives.
        m.body.pos = v(1500.0, 1000.0);
        let at = m.at_the_hand(v(1000.0, 400.0)) - v(1000.0, 400.0);
        assert!(at.norm_or(ARROW).dist(ARROW) > 0.9 && (at.len() - AT_HAND * m.body.s).abs() < 0.1, "{at:?}");
    }

    #[test]
    fn buttons_are_only_in_the_way_where_they_can_be_seen() {
        let m = on(vec![window(1, 300.0, 200.0, 900.0, 600.0)], 1);
        for (at, yes) in [(v(1180.0, 215.0), true), (v(1040.0, 240.0), true), (v(980.0, 215.0), false), (v(1100.0, 300.0), false)] {
            assert_eq!(m.over_buttons(at), yes, "{at:?}");
            assert!(!m.over_buttons(m.off_buttons(at)));
        }
        let above = window(2, 1000.0, 100.0, 600.0, 500.0);
        let m = on(vec![above, window(1, 300.0, 200.0, 900.0, 600.0)], 1);
        assert!(!m.over_buttons(v(1180.0, 215.0)), "another window lies over them");
    }

    #[test]
    fn it_never_settles_on_the_buttons() {
        let mut m = on(vec![maximised()], 3);
        let mut rested = 0;
        for i in 0..60 * 60 * 20 {
            if i % 1800 == 0 {
                // Something opens right under it.
                m.abandon();
                m.body.pos = v(1880.0, 30.0);
            }
            m.tick(1.0 / 60.0, senses(None));
            rested = if m.over_buttons(m.body.pos) { rested + 1 } else { 0 };
            assert!(rested < 150, "in the way for {rested} frames, doing {}", m.doing());
        }
    }

    #[test]
    fn a_climb_stops_short_of_the_buttons() {
        let w = window(1, 300.0, 200.0, 900.0, 600.0);
        for seed in 0..12 {
            let mut m = on(vec![w], seed);
            m.body.pos = v(320.0, 300.0);
            m.push(Act::Ride);
            for _ in 0..60 * 25 {
                m.tick(1.0 / 60.0, senses(Some(w.frame)));
                // On its way there it may pass them; clicks go through it then.
                assert!(!m.over_buttons(m.body.pos) || m.doing() != "climb" || m.beats == 0, "at {:?}", m.body.pos);
            }
        }
    }

    #[test]
    fn dangles_from_title_bars_and_comes_back_up() {
        for w in [window(1, 300.0, 200.0, 900.0, 600.0), maximised()] {
            let mut m = on(vec![w], 7);
            m.body.pos = v(700.0, 700.0);
            assert!(m.hang_from(1));
            let (mut lowest, mut dangled) = (0.0f32, 0);
            for i in 0..60 * 25 {
                if i == 60 * 5 && !w.filled {
                    // The window is dragged, and it goes along.
                    let by = v(120.0, 60.0);
                    m.windows[0].frame = Rect { min: w.frame.min + by, max: w.frame.max + by };
                }
                m.tick(1.0 / 60.0, senses(None));
                if let (Some(knot), "hang") = (m.silk, m.doing()) {
                    dangled += 1;
                    assert_eq!(knot.y, m.windows[0].frame.min.y + 26.0 * m.body.s);
                    assert!((m.body.pos.x - knot.x).abs() < 30.0 && !m.over_buttons(knot));
                    lowest = lowest.max(m.body.pos.y - knot.y);
                }
                if dangled > 0 && m.doing() != "hang" {
                    break;
                }
            }
            assert!(dangled > 60 * 6 && lowest > 50.0 * m.body.s, "{dangled} frames, {lowest} down");
            assert!(m.silk.is_none() && m.body.stance == Stance::Ground && m.doing() != "hang");
        }
    }

    #[test]
    fn a_window_closing_drops_it_and_typing_brings_it_up() {
        let hanging = || {
            let mut m = on(vec![window(1, 300.0, 200.0, 900.0, 600.0)], 9);
            m.start_whim(Act::Hang { window: 1, along: 400.0, length: 80.0, secs: 60.0 });
            for _ in 0..60 * 8 {
                m.tick(1.0 / 60.0, senses(None));
            }
            assert!(m.silk.is_some());
            m
        };
        let mut m = hanging();
        m.windows.clear();
        m.tick(1.0 / 60.0, senses(None));
        assert_eq!(m.doing(), "fall");
        for _ in 0..60 * 5 {
            m.tick(1.0 / 60.0, senses(None));
        }
        assert!(m.silk.is_none());

        let mut m = hanging();
        m.wits.scene.caret = Some(m.body.pos);
        for i in 0..60 * 2 {
            if i % 8 == 0 {
                m.person_typed();
            }
            m.tick(1.0 / 60.0, senses(None));
        }
        assert!(m.silk.is_none(), "still dangling in front of the words");
        assert!(!on(vec![], 1).hang_from(1));
    }
}
