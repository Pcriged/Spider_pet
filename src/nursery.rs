//! Simulated people for a spider to grow up with. They type, click, read and wander off; they move
//! a spider that is in their way, and pet one that is good company. This is where the instincts
//! come from (`cargo run --release --example raise`), and how its learning is tested. The app
//! itself uses none of it.
use crate::brain::{Brain, MOVED, PETTED, SENT_AWAY};
use crate::mind::{Mind, Rect, Senses};
use crate::scenery::Window;
use crate::spelling::{Proof, COUNTED};
use crate::vec2::{v, Rng, V};
use crate::vitals::{Topic, Vitals, TOPICS};
use crate::wits::{Kind, Sight};

const DT: f32 = 1.0 / 30.0;
const SCALE: f32 = 1.25;
pub const SCREEN: Rect = Rect { min: v(0.0, 0.0), max: v(1920.0, 1140.0) };

/// What a person is like.
#[derive(Clone, Copy, Debug)]
pub struct Temper {
    /// Seconds they put up with a spider right where they are working.
    pub patience: f32,
    /// How readily they pet.
    pub fondness: f32,
    /// How much they mind it being anywhere in the window they use, 0 to 1.
    pub wants_room: f32,
    /// How much they mind it in the bottom right corner, 0 to 1.
    pub guards_corner: f32,
    /// How much more they like it on the top edge of a window than elsewhere.
    pub likes_edges: f32,
    /// Whether they pet it for rolling up its web, or below 0, move it for that.
    pub likes_tidy: f32,
    /// How fast they tire of seeing the same trick again, 0 for never.
    pub bored: f32,
    /// How much they like each of `TRICKS`, 1 being ordinary.
    pub tastes: [f32; TRICKS.len()],
    /// Somewhere they do not want it, for reasons of their own.
    pub off_limits: Option<V>,
    /// Seconds they are typically away from the PC when they leave it.
    pub absent: f32,
    /// How welcome it is to be told each of these about the PC, 1 being ordinary. Below 0 they would
    /// rather not hear of it, and move whoever tells them.
    pub cares: [f32; TOPICS.len()],
    /// How often they put a word right that is pointed out to them, in either program they write in.
    pub spells: [f32; 2],
}
/// Things worth looking at, by what `Mind::doing` calls them.
const TRICKS: [&str; 5] = ["wave", "hop", "stalk", "climb", "hang"];
fn trick(doing: &str) -> Option<usize> {
    TRICKS.iter().position(|t| *t == if doing == "pounce" { "stalk" } else { doing })
}
const TASTES: [f32; TRICKS.len()] = [1.0; TRICKS.len()];
/// Seconds in which they get halfway over having seen something too often.
const REFRESH_SECS: f32 = 400.0;
impl Temper {
    pub fn ordinary(rng: &mut Rng) -> Self {
        // Being liked counts for more than being moved, so for webs to be no matter of instinct there
        // have to be more who would rather keep them.
        let temper = Temper { patience: rng.range(1.5, 5.0), fondness: rng.range(-4.0, 3.0).exp(), wants_room: rng.range(0.0, 0.12), guards_corner: 0.0, likes_edges: rng.range(1.0, 2.0), likes_tidy: rng.range(-0.45, 0.2),
            // No two are alike in these, so it has to go by what happened lately.
            bored: rng.range(0.0, 1.5), tastes: std::array::from_fn(|_| rng.range(-1.2, 1.2).exp()), off_limits: (rng.unit() < 0.4).then(|| v(rng.range(SCREEN.min.x, SCREEN.max.x), rng.range(SCREEN.min.y, SCREEN.max.y))), absent: rng.range(5.0, 6.8).exp(), cares: [1.0; TOPICS.len()], spells: [0.5; 2] };
        let chatty = rng.range(-0.8, 1.4);
        // The same person may care in one program and not in another.
        Temper { cares: std::array::from_fn(|_| chatty + rng.range(-0.8, 0.8)), spells: std::array::from_fn(|_| rng.range(0.0, 1.35).clamp(0.05, 0.95)), ..temper }
    }
    /// Keeps it around but hardly ever pets it.
    pub fn aloof() -> Self {
        Temper { patience: 2.5, fondness: 0.02, wants_room: 0.05, guards_corner: 0.0, likes_edges: 1.0, likes_tidy: 0.0, bored: 0.0, tastes: TASTES, off_limits: None, absent: 180.0, cares: [1.0; TOPICS.len()], spells: [0.5; 2] }
    }
    /// Cannot stand cobwebs.
    pub fn tidy() -> Self {
        Temper { patience: 3.0, fondness: 0.3, wants_room: 0.03, guards_corner: 0.0, likes_edges: 1.5, likes_tidy: 1.0, bored: 0.0, tastes: TASTES, off_limits: None, absent: 180.0, cares: [1.0; TOPICS.len()], spells: [0.5; 2] }
    }
    /// Likes the webs where they are.
    pub fn keeper() -> Self {
        Temper { likes_tidy: -1.0, ..Temper::tidy() }
    }
    /// Nobody the instincts were raised on is like this: the corner where a spider feels safest is
    /// the one place they need, and they adore it on top of windows.
    pub fn particular() -> Self {
        Temper { patience: 2.5, fondness: 0.8, wants_room: 0.0, guards_corner: 1.0, likes_edges: 6.0, likes_tidy: 0.3, bored: 0.0, tastes: TASTES, off_limits: None, absent: 180.0, cares: [1.0; TOPICS.len()], spells: [0.5; 2] }
    }
    /// Loves to see it dangle, cares little for the rest, tires of anything quickly and wants one
    /// place kept clear.
    pub fn fickle() -> Self {
        Temper { patience: 2.5, fondness: 0.8, wants_room: 0.03, guards_corner: 0.0, likes_edges: 1.5, likes_tidy: 0.0, bored: 1.5, tastes: [0.4, 0.4, 0.4, 0.4, 3.0], off_limits: Some(v(500.0, 800.0)), absent: 180.0, cares: [1.0; TOPICS.len()], spells: [0.5; 2] }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Days {
    pub hours: f32,
    pub petted: u32,
    pub moved: u32,
    pub sent_away: u32,
    /// Times they came back to a web, and times it rolled one up.
    pub webs: u32,
    pub cleaned: u32,
    /// The petting it could expect, which says the same as `petted` with less luck in it.
    pub earned: f32,
    /// Webs that ended, those broken early and those that lasted.
    pub fates: [u32; 3],
    /// How often it told them each thing about the PC.
    pub told: [u32; TOPICS.len()],
    /// Misspelled words it pointed out, and how many of them were put right.
    pub tapped: u32,
    pub fixed: u32,
}
impl std::ops::AddAssign for Days {
    fn add_assign(&mut self, o: Days) {
        self.hours += o.hours;
        self.petted += o.petted;
        self.moved += o.moved;
        self.sent_away += o.sent_away;
        self.webs += o.webs;
        self.cleaned += o.cleaned;
        self.earned += o.earned;
        self.tapped += o.tapped;
        self.fixed += o.fixed;
        (0..3).for_each(|i| self.fates[i] += o.fates[i]);
        (0..TOPICS.len()).for_each(|i| self.told[i] += o.told[i]);
    }
}
impl Days {
    /// How well it did by its own lights, per hour.
    pub fn worth(&self) -> f32 {
        (self.earned * PETTED + self.moved as f32 * MOVED + self.sent_away as f32 * SENT_AWAY) / self.hours.max(0.01)
    }
    pub fn per_hour(&self) -> [f32; 3] {
        [self.petted, self.moved, self.sent_away].map(|n| n as f32 / self.hours.max(0.01))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Doing {
    Typing,
    Pointing,
    Reading,
    Away,
}
enum Hand {
    Free,
    /// Carrying it off to this spot.
    Moving { from: V, to: V, t: f32 },
    Petting { t: f32 },
}

pub struct Person {
    temper: Temper,
    rng: Rng,
    doing: Doing,
    left: f32,
    hand: Hand,
    app: u32,
    parts: Vec<(Rect, Kind)>,
    windows: Vec<Window>,
    field: Option<Rect>,
    caret: Option<V>,
    pointer: V,
    target: V,
    pause: f32,
    since_input: f32,
    irritation: f32,
    /// Seconds since it last was in the way, and where it was then.
    bother: Option<(f32, V)>,
    moves: Vec<f32>,
    clock: f32,
    looking: f32,
    hour: f32,
    was_away: bool,
    was_cleaning: bool,
    /// How often they have seen each trick lately, and the one they are looking at.
    seen: [f32; TRICKS.len()],
    watching: Option<usize>,
    /// How often it got out of their way lately.
    made_way: f32,
    /// How much petting it has earned since that was last reckoned up.
    earned: f32,
    /// How the PC is doing. None if nobody is to know, as it was before there was anything to tell.
    pub pc: Option<Vitals>,
    /// Where its loads are heading, and luck of its own so that all else goes as it would without.
    heading: [f32; 2],
    luck: Rng,
    /// How often they have heard about each of these lately, and what they are being told.
    heard: [f32; TOPICS.len()],
    hearing: Option<Topic>,
    /// Words they got wrong and have not put right, letters written so far, and slips of the finger of
    /// their own, again so that all else goes as it would without.
    typos: Vec<Rect>,
    /// Whether their programs show them any squiggles.
    pub squiggles: bool,
    letters: usize,
    slips: Rng,
    shown: Option<Rect>,
    /// A word they are about to put right, and when.
    mending: Option<(f32, Rect)>,
    reckoning: u32,
}

impl Person {
    pub fn new(temper: Temper, seed: u32) -> Self {
        let mut p = Person {
            temper,
            rng: Rng::new(seed.wrapping_mul(2_654_435_761) ^ 0x51ab),
            doing: Doing::Reading,
            left: 0.0,
            hand: Hand::Free,
            app: 0,
            parts: vec![],
            windows: vec![],
            field: None,
            caret: None,
            pointer: v(900.0, 500.0),
            target: v(900.0, 500.0),
            pause: 1.0,
            since_input: 0.0,
            irritation: 0.0,
            bother: None,
            moves: vec![],
            clock: 0.0,
            looking: 0.0,
            hour: 9.0,
            was_away: false,
            was_cleaning: false,
            seen: [0.0; TRICKS.len()],
            watching: None,
            made_way: 0.0,
            earned: 0.0,
            pc: None,
            heading: [10.0, 5.0],
            luck: Rng::new(seed.wrapping_mul(40_503) ^ 0x7e11),
            heard: [0.0; TOPICS.len()],
            hearing: None,
            typos: vec![],
            squiggles: true,
            letters: 0,
            slips: Rng::new(seed.wrapping_mul(69_069) ^ 0x3c5d),
            shown: None,
            mending: None,
            reckoning: 0,
        };
        let luck = &mut p.luck;
        let battery = (luck.unit() < 0.6).then(|| (luck.range(20.0, 100.0) as u8, luck.unit() < 0.5));
        let disk_gb = luck.range(200.0, 1000.0);
        p.pc = Some(Vitals { cpu: 10.0, gpu: 5.0, memory: luck.range(35.0, 80.0), battery, free_gb: disk_gb * luck.range(0.03, 0.9), disk_gb });
        p.hour = p.rng.range(7.0, 22.0);
        p.switch();
        p
    }
    fn spot(&mut self, r: &Rect) -> V {
        v(self.rng.range(r.min.x, r.max.x), self.rng.range(r.min.y, r.max.y))
    }

    /// Another program, laid out some other way.
    fn switch(&mut self) {
        // The same program always looks alike.
        self.app = 1 + (self.rng.unit() * 9.0) as u32;
        let filled = self.rng.unit() < 0.45;
        let frame = if filled {
            SCREEN
        } else {
            let min = v(self.rng.range(20.0, 700.0), self.rng.range(20.0, 350.0));
            Rect { min, max: v((min.x + self.rng.range(700.0, 1200.0)).min(1900.0), (min.y + self.rng.range(450.0, 760.0)).min(1120.0)) }
        };
        let size = frame.max - frame.min;
        let part = |x0: f32, y0: f32, x1: f32, y1: f32| Rect { min: frame.min + v(size.x * x0, size.y * y0), max: frame.min + v(size.x * x1, size.y * y1) };
        self.parts = match self.app % 4 {
            0 => vec![(part(0.0, 0.0, 1.0, 0.09), Kind::Frame), (part(0.2, 0.1, 0.97, 0.98), Kind::Field), (part(0.0, 0.1, 0.18, 1.0), Kind::List)],
            1 => vec![(part(0.0, 0.0, 1.0, 0.1), Kind::Frame), (part(0.25, 0.84, 0.8, 0.95), Kind::Field), (part(0.25, 0.15, 0.8, 0.8), Kind::Text), (part(0.0, 0.15, 0.2, 1.0), Kind::List), (part(0.83, 0.84, 0.9, 0.95), Kind::Button)],
            2 => vec![(part(0.0, 0.0, 1.0, 0.1), Kind::Frame), (part(0.15, 0.2, 0.6, 0.9), Kind::Text), (part(0.65, 0.2, 0.95, 0.5), Kind::Picture), (part(0.65, 0.6, 0.8, 0.68), Kind::Button), (part(0.3, 0.12, 0.7, 0.17), Kind::Field)],
            _ => vec![(part(0.0, 0.0, 1.0, 0.12), Kind::Frame), (part(0.22, 0.15, 0.98, 0.95), Kind::List), (part(0.0, 0.15, 0.2, 0.95), Kind::List), (part(0.8, 0.03, 0.98, 0.09), Kind::Field)],
        };
        self.field = self.parts.iter().find(|p| p.1 == Kind::Field).map(|p| p.0);
        self.windows.truncate(2);
        for w in &mut self.windows {
            w.covered = filled;
            w.filled = false;
        }
        let id = (self.clock * 30.0) as isize + 10;
        self.windows.insert(0, Window { id, frame, filled, covered: false, buttons: v(140.0, 32.0) * SCALE });
        self.caret = None;
        self.send();
    }
    /// Gone, as it is.
    fn send(&mut self) {
        self.typos.clear();
        self.letters = 0;
        self.mending = None;
    }
    fn next(&mut self) -> bool {
        let new_app = self.rng.unit() < 0.3;
        if new_app {
            self.switch();
        }
        if self.doing == Doing::Typing && self.slips.unit() < 0.5 {
            self.send();
        }
        let writes = self.app % 4 < 2;
        let roll = self.rng.unit();
        self.doing = if roll < 0.04 { Doing::Away } else if roll < if writes { 0.5 } else { 0.18 } { Doing::Typing } else if roll < 0.75 { Doing::Pointing } else { Doing::Reading };
        self.left = match self.doing {
            Doing::Typing => self.rng.range(8.0, 70.0),
            Doing::Pointing => self.rng.range(6.0, 35.0),
            Doing::Reading => self.rng.range(8.0, 60.0),
            Doing::Away => (self.temper.absent * self.rng.range(-1.2, 1.2).exp()).max(100.0),
        };
        if self.doing == Doing::Typing {
            let at = self.field.map(|f| self.spot(&f));
            self.caret = at;
        }
        self.pause = 0.3;
        new_app
    }

    fn kind_at(&self, p: V) -> Kind {
        match self.windows.iter().position(|w| !w.covered && w.frame.contains(p)) {
            None => Kind::Desktop,
            Some(0) => self.parts.iter().find(|(r, _)| r.contains(p)).map_or(Kind::Blank, |p| p.1),
            Some(i) => [Kind::Text, Kind::List, Kind::Blank][self.windows[i].id as usize % 3],
        }
    }
    /// How badly it is in the way at `at`, 1 being right on top of the work. Something running about
    /// near the work is a nuisance too.
    fn nuisance(&self, at: V, speed: f32) -> f32 {
        let near = |p: V, reach: f32| (1.0 - p.dist(at) / (reach * SCALE)).clamp(0.0, 1.0);
        let inside = self.windows.first().is_some_and(|w| w.frame.contains(at));
        let work = match self.doing {
            Doing::Typing => self.caret.map_or(0.0, |c| (near(c, 75.0) * 2.0).min(1.0) + 0.35 * near(c, 230.0)) + if self.field.is_some_and(|f| f.contains(at)) { 0.12 } else { 0.0 },
            Doing::Pointing => (near(self.target, 70.0) * 2.0).min(1.0) * 0.9,
            Doing::Reading => if inside && self.kind_at(at) == Kind::Text { 0.16 } else { 0.0 },
            Doing::Away => return 0.0,
        };
        let corner = if at.x > SCREEN.max.x - 330.0 && at.y > SCREEN.max.y - 250.0 { self.temper.guards_corner * 0.5 } else { 0.0 };
        let corner = corner + self.temper.off_limits.map_or(0.0, |o| near(o, 210.0).min(0.5));
        let eyes = if self.doing == Doing::Typing { self.caret.unwrap_or(self.pointer) } else { self.pointer };
        let stir = (speed / (200.0 * SCALE)).min(1.0) * near(eyes, 520.0) * if self.doing == Doing::Pointing { 0.2 } else { 0.5 };
        work + stir + corner + if inside { self.temper.wants_room } else { 0.0 }
    }
    /// How charming it is at `at`.
    fn charm(&self, at: V, m: &Mind) -> f32 {
        let eyes = if self.doing == Doing::Typing { self.caret.unwrap_or(self.pointer) } else { self.pointer };
        let noticed = (-at.dist(eyes) / (420.0 * SCALE)).exp();
        let ready = match self.doing {
            Doing::Typing => 0.1,
            Doing::Pointing => 0.5,
            Doing::Reading => 1.0,
            Doing::Away => 0.0,
        };
        let act = if ["wave", "hop", "pounce", "stalk", "clean"].contains(&m.doing()) { 4.0 } else { 1.0 };
        let edge = self.windows.iter().any(|w| w.solid() && (at.y - w.frame.min.y).abs() < 15.0 && at.x > w.frame.min.x && at.x < w.frame.max.x);
        // It takes a while over dangling, so there is less to every moment of it.
        let act = if m.doing() == "hang" { 2.0 } else { act };
        if let Some(topic) = m.telling() {
            // Something out of the ordinary is worth more, and old news less.
            let level = m.vitals.and_then(|v| v.level(topic)).unwrap_or(0.0);
            return noticed.max(0.4) * ready * 5.0 * self.temper.cares[topic as usize].max(0.0) * (0.25 + 1.75 * level * level) / (1.0 + (self.heard[topic as usize] - 1.0).max(0.0));
        }
        // The first time is the best.
        let act = act * trick(m.doing()).map_or(1.0, |i| self.temper.tastes[i] / (1.0 + self.temper.bored * (self.seen[i] - 1.0).max(0.0)));
        noticed * ready * act * if edge { self.temper.likes_edges } else { 1.0 }
    }

    /// Lives with it for a while.
    pub fn live_with(&mut self, m: &mut Mind, hours: f32) -> Days {
        let mut days = Days { hours, ..Days::default() };
        let fates = |m: &Mind| m.wits.brain.as_ref().map_or([0; 3], |b| [b.webs.spun, b.webs.broken, b.webs.lasted]);
        let before = fates(m);
        for _ in 0..(hours * 3600.0 / DT) as usize {
            self.moment(m, &mut days);
        }
        let after = fates(m);
        days.fates = std::array::from_fn(|i| after[i] - before[i]);
        days
    }
    fn moment(&mut self, m: &mut Mind, days: &mut Days) {
        self.clock += DT;
        self.left -= DT;
        self.pause -= DT;
        self.since_input += DT;
        self.hour = (self.hour + DT / 3600.0) % 24.0;
        let at = m.body.pos;
        let free = matches!(self.hand, Hand::Free);
        if self.left <= 0.0 && free && self.next() {
            m.person_switched();
        }
        let was = self.pointer;
        match &mut self.hand {
            Hand::Moving { from, to, t } => {
                *t = (*t + DT / 0.7).min(1.0);
                self.pointer = from.lerp(*to, *t);
                m.carry_to(self.pointer);
                if *t >= 1.0 {
                    m.put_down(SCREEN);
                    self.hand = Hand::Free;
                    self.target = self.pointer;
                    self.pause = 0.5;
                }
            }
            Hand::Petting { t } => {
                *t += DT;
                let sweep = (*t * 14.0).sin() * 22.0 * SCALE;
                // Until it notices, the hand is still on its way.
                let goal = at + v(sweep, 0.0);
                self.pointer = self.pointer.lerp(goal, 1.0 - (-20.0 * DT).exp());
                if *t > 1.8 || (*t > 0.5 && self.pointer.dist(at) > 90.0 * SCALE) {
                    self.hand = Hand::Free;
                    self.target = self.pointer + v(self.rng.range(-300.0, 300.0), self.rng.range(-200.0, 200.0));
                    self.target = SCREEN.clamp(self.target, 5.0);
                }
            }
            Hand::Free => self.work(m, at),
        }
        if was.dist(self.pointer) > 0.5 {
            self.since_input = 0.0;
        }
        let away = self.doing == Doing::Away;
        self.seen.iter_mut().chain([&mut self.made_way]).for_each(|n| *n *= 0.5f32.powf(DT / REFRESH_SECS));
        let watching = trick(m.doing()).filter(|_| free && !away);
        if std::mem::replace(&mut self.watching, watching) != watching {
            watching.into_iter().for_each(|i| self.seen[i] += 1.0);
        }
        self.heard.iter_mut().for_each(|n| *n *= 0.5f32.powf(DT / (REFRESH_SECS * 3.0)));
        let hearing = m.telling().filter(|_| !away);
        if std::mem::replace(&mut self.hearing, hearing) != hearing {
            hearing.into_iter().for_each(|t| {
                self.heard[t as usize] += 1.0;
                days.told[t as usize] += 1;
            });
        }
        if std::mem::replace(&mut self.was_away, away) && !away && m.web.as_ref().is_some_and(|w| w.threads_left() > 0) {
            days.webs += 1;
        }
        let cleaned = std::mem::replace(&mut self.was_cleaning, m.doing() == "clean") && !self.was_cleaning && m.web.is_none();
        if matches!(self.hand, Hand::Free) && !m.wits.hidden {
            if cleaned && !away {
                days.cleaned += 1;
                self.earned += self.temper.likes_tidy.max(0.0);
                if self.rng.unit() < self.temper.likes_tidy {
                    self.hand = Hand::Petting { t: 0.0 };
                } else if self.rng.unit() < -self.temper.likes_tidy {
                    self.irritation += self.temper.patience * 1.5;
                }
            }
            self.react(m, at, days);
        }
        self.reckoning += 1;
        if self.reckoning.is_multiple_of(8) {
            let earned = std::mem::take(&mut self.earned);
            days.earned += earned;
            if let Some(brain) = &mut m.wits.brain {
                brain.earn(earned);
            }
        }

        self.proofread(m, days, away);

        // What the app would tell it.
        m.windows.clone_from(&self.windows);
        self.run_pc();
        m.vitals = self.pc;
        let typing = self.doing == Doing::Typing;
        let scene = &mut m.wits.scene;
        (scene.app, scene.hour, scene.field, scene.caret) = (self.app, self.hour, self.field.filter(|_| self.caret.is_some()), self.caret);
        scene.over_text = typing;
        if let Some(spots) = m.wits.curious.take_if(|_| {
            self.looking += DT;
            self.looking > 0.08
        }) {
            self.looking = 0.0;
            m.saw(spots.iter().map(|p| Sight { kind: self.kind_at(*p), focused: self.caret.is_some() && self.field.is_some_and(|f| f.contains(*p)) }).collect());
        }
        let ledge = self.windows.first().filter(|w| w.solid() && w.frame.min.y > 60.0).map(|w| w.frame);
        m.tick(DT, Senses { pointer: self.pointer, human: true, untouched: self.since_input, away: self.since_input, fullscreen: false, ledge });
        if m.just_petted() {
            days.petted += 1;
        }
    }

    /// Puts words right, some of their own accord and more of those they are shown.
    fn proofread(&mut self, m: &mut Mind, days: &mut Days, away: bool) {
        let care = self.temper.spells.get(self.app as usize % 4).copied().unwrap_or(0.0);
        let shown = m.pointing_out().filter(|_| !away);
        if std::mem::replace(&mut self.shown, shown).is_none() {
            if let Some(word) = shown {
                days.tapped += 1;
                if self.slips.unit() < care {
                    self.mending = Some((self.slips.range(1.5, 12.0), word));
                } else {
                    // Whoever does not care does not like to be told either.
                    self.irritation += self.temper.patience * 0.3 * (1.0 - care);
                }
            }
        }
        if self.mending.is_none() && !away && self.slips.unit() < care * DT / 90.0 {
            self.mending = self.typos.first().map(|w| (0.0, *w));
        }
        if let Some((secs, word)) = &mut self.mending {
            *secs -= DT;
            if *secs <= 0.0 {
                let word = *word;
                let before = self.typos.len();
                self.typos.retain(|w| *w != word);
                days.fixed += (before - self.typos.len()) as u32;
                self.mending = None;
                self.since_input = 0.0;
                m.person_clicked((word.min + word.max) * 0.5);
            }
        }
        if m.wants_to_look_over() {
            m.looked_over(self.caret.filter(|_| self.squiggles).map(|_| Proof { words: self.typos.clone(), total: self.typos.len(), length: self.letters.min(COUNTED), whole: true }));
        }
    }

    /// Loads come and go; a battery runs down and is charged again.
    fn run_pc(&mut self) {
        let (luck, Some(pc)) = (&mut self.luck, &mut self.pc) else { return };
        for (now, to) in [&mut pc.cpu, &mut pc.gpu].into_iter().zip(&mut self.heading) {
            if luck.unit() < DT / 150.0 {
                *to = if luck.unit() < 0.3 { luck.range(60.0, 100.0) } else { luck.range(2.0, 40.0) };
            }
            *now += (*to - *now) * DT / 6.0;
        }
        if luck.unit() < DT / 300.0 {
            pc.memory = (pc.memory + luck.range(-15.0, 15.0)).clamp(25.0, 97.0);
        }
        if let Some((percent, plugged)) = &mut pc.battery {
            if luck.unit() < DT / if *plugged { 40.0 } else { 100.0 } {
                *percent = if *plugged { (*percent + 1).min(100) } else { percent.saturating_sub(1) };
            }
            if luck.unit() < DT / 7200.0 || *percent < 5 || (*percent == 100 && luck.unit() < DT / 1200.0) {
                *plugged = !*plugged;
            }
        }
    }

    fn work(&mut self, m: &mut Mind, spider: V) {
        match self.doing {
            Doing::Typing => {
                if self.pause <= 0.0 {
                    self.pause = if self.rng.unit() < 0.04 { self.rng.range(0.8, 3.5) } else { self.rng.range(0.1, 0.3) };
                    self.since_input = 0.0;
                    m.person_typed();
                    if let (Some(c), Some(f)) = (&mut self.caret, self.field) {
                        c.x += 9.0;
                        self.letters += 1;
                        if self.slips.unit() < 1.0 / 80.0 && self.typos.len() < 12 {
                            let long = self.slips.range(35.0, 120.0);
                            self.typos.push(Rect { min: v((c.x - long).max(f.min.x), c.y - 11.0), max: v(c.x, c.y + 11.0) });
                        }
                        if c.x > f.max.x - 10.0 {
                            *c = v(f.min.x + 10.0, (c.y + 24.0).min(f.max.y - 8.0));
                        }
                    }
                }
            }
            Doing::Pointing => {
                let arrived = self.pointer.dist(self.target) < 6.0;
                self.pointer = self.pointer.lerp(self.target, 1.0 - (-7.0 * DT).exp());
                if self.pause <= 0.0 && arrived {
                    if spider.dist(self.target) < 32.0 * SCALE {
                        // It is sitting on the very thing.
                        self.irritation += self.temper.patience * 0.4;
                    } else if self.rng.unit() < 0.7 {
                        m.person_clicked(self.target);
                    }
                    let part = (self.rng.unit() * self.parts.len() as f32) as usize;
                    let part = self.parts[part.min(self.parts.len() - 1)].0;
                    self.target = self.spot(&part);
                    self.pause = self.rng.range(1.0, 5.0);
                }
            }
            Doing::Reading => {
                if self.pause <= 0.0 {
                    self.pause = self.rng.range(2.0, 14.0);
                    self.since_input = 0.0;
                    if self.rng.unit() < 0.7 {
                        m.person_scrolled();
                    } else {
                        self.target = self.pointer + v(self.rng.range(-80.0, 80.0), self.rng.range(-60.0, 60.0));
                        self.target = SCREEN.clamp(self.target, 5.0);
                    }
                }
                self.pointer = self.pointer.lerp(self.target, 1.0 - (-4.0 * DT).exp());
            }
            Doing::Away => {}
        }
    }

    fn react(&mut self, m: &mut Mind, at: V, days: &mut Days) {
        let nuisance = self.nuisance(at, m.body.vel.len());
        self.irritation = (self.irritation + (nuisance - 0.12 - 0.06 * self.irritation) * DT).max(0.0);
        if let Some(topic) = m.telling() {
            // Some do not want to know, and nobody does in the middle of a sentence.
            let bored = (-self.temper.cares[topic as usize]).max(0.0) + if self.doing == Doing::Typing { 0.5 } else { 0.0 };
            self.irritation += self.temper.patience * bored * 0.3 * DT;
        }
        if let Some((secs, _)) = &mut self.bother {
            *secs += DT;
        }
        if self.nuisance(at, 0.0) > 0.5 {
            self.bother = Some((0.0, at));
        }
        if self.irritation > self.temper.patience && m.graspable() {
            self.irritation = 0.0;
            self.bother = None;
            // Anywhere out of the way will do.
            let mut to = SCREEN.min;
            for _ in 0..12 {
                to = SCREEN.clamp(self.spot(&SCREEN), 60.0);
                if self.nuisance(to, 0.0) < 0.1 {
                    break;
                }
            }
            m.pick_up(at);
            self.hand = Hand::Moving { from: at, to, t: 0.0 };
            days.moved += 1;
            self.moves.retain(|t| *t > self.clock - 600.0);
            self.moves.push(self.clock);
            if self.moves.len() >= 5 && self.rng.unit() < 0.4 {
                // Enough. It may come back when they have calmed down.
                self.moves.clear();
                self.hand = Hand::Free;
                m.put_down(SCREEN);
                m.sent_away();
                days.sent_away += 1;
            }
            return;
        }
        let quick = self.bother.is_some_and(|(secs, from)| secs > 0.2 && secs < 3.0 && from.dist(at) > 90.0 * SCALE);
        // Making way is nice of it, but nobody is grateful for long to someone who keeps coming back to
        // do it again.
        let thanks = if quick { 0.2 * self.temper.fondness.min(1.0) / (1.0 + 2.0 * self.made_way) } else { 0.0 };
        let grateful = self.rng.unit() < thanks;
        if quick {
            self.made_way += 1.0;
            self.bother = None;
        }
        let liking = if nuisance < 0.4 { self.temper.fondness * self.charm(at, m) * DT / 450.0 } else { 0.0 };
        let taken = self.rng.unit() < liking;
        if m.carried() {
            return;
        }
        if m.pet_counts() {
            self.earned += thanks + liking;
        }
        if grateful || taken {
            self.hand = Hand::Petting { t: 0.0 };
        }
    }
}

/// A grown spider on this person's desktop, with or without a brain.
pub fn spider(brain: Option<Brain>, seed: u32) -> Mind {
    let mut m = Mind::new(SCREEN, SCALE, seed);
    m.hunt.on = true;
    m.climbs = true;
    m.weave_after = Some(120.0);
    m.wits.brain = brain.map(Box::new);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lived(brain: impl Fn() -> Option<Brain> + Sync, temper: impl Fn(u32) -> Temper + Sync, warm_up: f32) -> [f32; 3] {
        let mut all = Days::default();
        std::thread::scope(|s| {
            let (brain, temper) = (&brain, &temper);
            let lives: Vec<_> = (0..8).map(|i| s.spawn(move || {
                let mut m = spider(brain(), 40_000 + i);
                let mut p = Person::new(temper(i), 40_000 + i);
                p.live_with(&mut m, warm_up);
                p.live_with(&mut m, 2.0)
            })).collect();
            lives.into_iter().for_each(|l| all += l.join().unwrap());
        });
        all.per_hour()
    }

    /// The instincts in the program were raised with the present wits; if this fails, raise again.
    #[test]
    fn instincts_beat_habits() {
        let person = |i: u32| Temper::ordinary(&mut Rng::new(5_000 + i));
        let [_, moved_by_habit, _] = lived(|| None, person, 0.0);
        let [petted, moved, _] = lived(|| Some(Brain::hatch()), person, 0.0);
        assert!(moved < moved_by_habit * 0.6, "moved {moved} against {moved_by_habit} an hour");
        assert!(petted > 0.3, "petted {petted} an hour");
    }
}
