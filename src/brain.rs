//! The part that learns. A small neural network guesses how the person will take what the spider
//! is about to do, from numbers describing the moment and the deed (`wits.rs` makes those).
//!
//! What teaches it is the person: being petted, moved or sent away, and more mildly what becomes of
//! the webs it spins and of the misspelled words it points out. Each such event is
//! credited to what the spider was doing then, and less and less to what it did before.
//! Several networks learn side by side from different shares of the lessons. Where they have seen
//! little they disagree, and since it follows a different one every few minutes it tries things out.
use crate::diary::{Diary, TAP, WARN, WEAVE};
use crate::vec2::Rng;
use crate::spelling::Outcome;
use crate::wits::{pair_of, CROSS_INPUT, INPUTS, PAIRS, TAP_INPUT, WARN_INPUT, WEB_INPUT};
use std::collections::VecDeque;
use std::path::Path;

/// How each kind of feedback feels.
pub const PETTED: f32 = 1.0;
/// A fly let out as a reward.
pub const TREATED: f32 = 2.0;
pub const MOVED: f32 = -0.35;
pub const SENT_AWAY: f32 = -1.5;

pub const HEADS: usize = 5;
const HIDDEN: usize = 24;
const PARAMS: usize = params(INPUTS);
const fn params(inputs: usize) -> usize {
    HIDDEN * inputs + HIDDEN + HIDDEN + inputs + 1
}

/// What it is to it when a web it spun is broken at once, and when one stays up. Mild, since this is
/// not something the person says.
const WEB_BROKEN: f32 = -0.15;
const WEB_LASTED: f32 = 0.1;
/// Seconds a web has to be up to be no disappointment, and those after which more is no better.
pub const WEB_SECS: [f32; 2] = [120.0, 300.0];
/// What a web that came down after so many seconds was worth to it. Only being broken disappoints,
/// not taking it down itself.
fn web_worth(secs: f32, broken: bool) -> f32 {
    if secs >= WEB_SECS[0] {
        WEB_LASTED * ((secs - WEB_SECS[0]) / (WEB_SECS[1] - WEB_SECS[0])).min(1.0)
    } else if broken {
        WEB_BROKEN * (1.0 - secs / WEB_SECS[0])
    } else {
        0.0
    }
}

/// What it is to it when a word it pointed out is put right, and when it is left as it is. The person
/// did not say anything here either, but someone who takes its advice wants more of it.
const WORD_FIXED: f32 = 0.4;
const WORD_LEFT: f32 = -0.25;

/// However much happens at once, one deed is never worth more than this either way.
const MOST: f32 = 4.0;

/// Seconds after which something it did gets half the credit for what happens now.
const HALF_LIFE: f32 = 9.0;
/// Seconds after which it gets none, and the lesson is ready.
pub const FORGOTTEN: f32 = 45.0;
/// Lessons kept: uneventful ones, and those in which something was felt.
const KEPT: [usize; 2] = [4000, 2000];
const BATCH: usize = 16;
const RATE: f32 = 0.0006;
/// Batches to go through after an uneventful lesson and after a telling one.
const HOMEWORK: [f32; 2] = [1.0, 60.0];
/// Lessons it takes to trust its own experience as much as its instincts, which is some four
/// hours of company. Before that, a handful of chance events would only confuse it.
const GROWN_UP: f32 = 1500.0;
/// The same for webs, for words it points out and for telling them to stop, which are few, but each of them says plainly how it
/// fared.
const FEW_WILL_DO: f32 = 6.0;
/// And for one button in one program, about which nothing but trying it can tell.
const ONE_OR_TWO: f32 = 1.5;
/// How strongly it is drawn back to what it was born with, so a few odd days do not undo everything.
const NATURE: f32 = 0.004;

const MAGIC: &[u8; 4] = b"SPDR";
/// Raise this when the meaning of an input changes: old memories would be nonsense. New inputs at
/// the end are fine as they are.
const LAYOUT: u32 = 1;
/// Since there were this many inputs nothing has changed about the instincts for the others, so a brain
/// from then only has to be given those that were added. Raising all of them anew ends that: make
/// this `INPUTS` then.
const SAME_SINCE: usize = 246;

/// Everything the network is told about one deed, each number from -127 to 127 for -1 to 1.
pub type Input = [i8; INPUTS];

#[derive(Clone)]
pub struct Lesson {
    pub x: Input,
    pub y: f32,
    /// Which heads learn from it, one bit each.
    pub heads: u8,
}

/// One hidden layer and a straight path past it.
#[derive(Clone)]
pub struct Net {
    w: Vec<f32>,
}
impl Net {
    pub fn random(rng: &mut Rng) -> Self {
        let mut w = vec![0.0; PARAMS];
        for x in &mut w[..HIDDEN * INPUTS] {
            *x = rng.range(-0.12, 0.12);
        }
        for x in &mut w[HIDDEN * INPUTS + HIDDEN..HIDDEN * INPUTS + 2 * HIDDEN] {
            *x = rng.range(-0.15, 0.15);
        }
        Net { w }
    }
    /// Expects this, neither more nor less, of anything that has nothing but this input about it.
    pub fn take_a_view(&mut self, input: usize, worth: f32) {
        let otherwise = self.guess(&[0; INPUTS]);
        self.w[HIDDEN * INPUTS + 2 * HIDDEN + input] = worth - otherwise;
    }
    /// Has no opinion any more on the inputs from this one on.
    pub fn forget_from(&mut self, input: usize) {
        (0..PARAMS).filter(|i| input_of(*i).is_some_and(|x| x >= input)).for_each(|i| self.w[i] = 0.0);
    }
    fn hidden(&self, x: &[f32; INPUTS]) -> [f32; HIDDEN] {
        let bias = &self.w[HIDDEN * INPUTS..];
        std::array::from_fn(|h| (dot(&self.w[h * INPUTS..(h + 1) * INPUTS], x) + bias[h]).tanh())
    }
    fn output(&self, x: &[f32; INPUTS], h: &[f32; HIDDEN]) -> f32 {
        let rest = &self.w[HIDDEN * INPUTS + HIDDEN..];
        dot(&rest[..HIDDEN], h) + dot(&rest[HIDDEN..HIDDEN + INPUTS], x) + rest[HIDDEN + INPUTS]
    }
    pub fn guess(&self, x: &Input) -> f32 {
        let x = widen(x);
        self.output(&x, &self.hidden(&x))
    }
    /// Adds to `grad` what would bring its guess for `x` closer to `y`.
    fn study(&self, x: &Input, y: f32, weight: f32, grad: &mut [f32]) {
        let x = widen(x);
        let h = self.hidden(&x);
        let miss = (self.output(&x, &h) - y).clamp(-1.0, 1.0) * weight;
        let (first, rest) = grad.split_at_mut(HIDDEN * INPUTS);
        let (bias, rest) = rest.split_at_mut(HIDDEN);
        let outward = &self.w[HIDDEN * INPUTS + HIDDEN..];
        for (i, h) in h.iter().enumerate() {
            let back = miss * outward[i] * (1.0 - h * h);
            rest[i] += miss * h;
            bias[i] += back;
            for (g, x) in first[i * INPUTS..(i + 1) * INPUTS].iter_mut().zip(&x) {
                *g += back * x;
            }
        }
        for (g, x) in rest[HIDDEN..HIDDEN + INPUTS].iter_mut().zip(&x) {
            *g += miss * x;
        }
        rest[HIDDEN + INPUTS] += miss;
    }
}
/// Which input this weight is for, if any.
fn input_of(weight: usize) -> Option<usize> {
    let past = HIDDEN * INPUTS + 2 * HIDDEN;
    if weight < HIDDEN * INPUTS { Some(weight % INPUTS) } else { weight.checked_sub(past).filter(|x| *x < INPUTS) }
}
fn widen(x: &Input) -> [f32; INPUTS] {
    std::array::from_fn(|i| x[i] as f32 * (1.0 / 127.0))
}
fn dot(a: &[f32], b: &[f32]) -> f32 {
    // In lanes, so the compiler can use the wide registers.
    let mut sums = [0.0f32; 8];
    let (a8, b8) = (a.chunks_exact(8), b.chunks_exact(8));
    let tail: f32 = a8.remainder().iter().zip(b8.remainder()).map(|(a, b)| a * b).sum();
    for (a, b) in a8.zip(b8) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    sums.iter().sum::<f32>() + tail
}

/// Adam, which copes with inputs that are rarely anything but zero.
#[derive(Clone)]
pub struct Teacher {
    mean: Vec<f32>,
    size: Vec<f32>,
    grad: Vec<f32>,
    steps: i32,
    /// If not 0, it only teaches what to make of the inputs from this one on. All else stays as it is.
    pub from: usize,
}
impl Default for Teacher {
    fn default() -> Self {
        Teacher { mean: vec![0.0; PARAMS], size: vec![0.0; PARAMS], grad: vec![0.0; PARAMS], steps: 0, from: 0 }
    }
}
impl Teacher {
    pub fn teach<'a>(&mut self, net: &mut Net, born: Option<&Net>, rate: f32, lessons: impl Iterator<Item = (&'a Lesson, f32)>) {
        self.grad.fill(0.0);
        let mut n = 0.0;
        for (lesson, weight) in lessons {
            net.study(&lesson.x, lesson.y, weight, &mut self.grad);
            n += 1.0;
        }
        if n == 0.0 {
            return;
        }
        self.steps += 1;
        let (a, b) = (1.0 - 0.9f32.powi(self.steps), 1.0 - 0.99f32.powi(self.steps));
        for i in 0..PARAMS {
            if self.from > 0 && input_of(i).is_none_or(|x| x < self.from) {
                continue;
            }
            let g = self.grad[i] / n;
            self.mean[i] += (g - self.mean[i]) * 0.1;
            self.size[i] += (g * g - self.size[i]) * 0.01;
            net.w[i] -= rate * (self.mean[i] / a) / ((self.size[i] / b).sqrt() + 1e-5);
        }
        if let Some(born) = born {
            for (w, b) in net.w.iter_mut().zip(&born.w) {
                *w += (b - *w) * NATURE * rate / RATE;
            }
        }
    }
}

/// Deeds that show how they fared of their own accord, however much later that is.
#[derive(Clone, Copy, PartialEq)]
enum Due {
    Web,
    Word,
    Button,
}

/// Something it did lately, whose outcome is still coming in.
#[derive(Clone)]
struct Recent {
    x: Input,
    since_begin: f32,
    since_end: Option<f32>,
    felt: f32,
    /// It was told to, so it is only a lesson if the person had something to say about it.
    asked: bool,
    /// What becomes of it is still to be seen.
    open: Option<Due>,
}

/// How much something it did has to do with what the person made of it `ago` seconds back.
fn credit(since_begin: f32, since_end: Option<f32>, ago: f32) -> f32 {
    let before = (since_end.unwrap_or(0.0) - ago).max(0.0);
    if since_begin < ago || before > FORGOTTEN { 0.0 } else { 0.5f32.powf(before / HALF_LIFE) }
}

/// What it has been through, for the curious.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Tally {
    pub petted: u32,
    pub moved: u32,
    pub sent_away: u32,
    pub choices: u32,
    pub treated: u32,
}

/// How long the webs it spins for itself stay up.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Webs {
    pub spun: u32,
    /// Broken before they were up for `WEB_SECS[0]`, and up for `WEB_SECS[1]` or longer.
    pub broken: u32,
    pub lasted: u32,
    /// All of them together, the longest and the last.
    pub secs: f32,
    pub longest: f32,
    pub last: f32,
    /// How the last few fared, from -1 for broken at once to 1 for lasting.
    pub lately: f32,
}

/// What became of the misspelled words it pointed out.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Words {
    pub fixed: u32,
    pub left: u32,
    /// The last few of them, from -1 for all left to 1 for all fixed.
    pub lately: f32,
}

/// How they took being told to stop.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Stops {
    pub ignored: u32,
    pub felt: u32,
    /// For nothing or worse, since they last liked it.
    pub in_vain: u32,
}

/// What became of stopping someone at a button with something misspelled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warnings {
    pub fixed: u32,
    pub left: u32,
    /// How often it has found out about each button in each program, as far as it can tell them apart.
    pub tried: [u32; PAIRS],
}
impl Default for Warnings {
    fn default() -> Self {
        Warnings { fixed: 0, left: 0, tried: [0; PAIRS] }
    }
}

#[derive(Clone)]
pub struct Brain {
    born: Vec<Net>,
    heads: Vec<Net>,
    teachers: Vec<Teacher>,
    /// Uneventful lessons and telling ones, with where the next one goes and how many there ever were.
    memory: [Vec<Lesson>; 2],
    next: [usize; 2],
    seen: [f32; 2],
    recent: VecDeque<Recent>,
    /// The web it spun some time ago and that is still up, and the same for a word.
    awaited: [Option<Recent>; 3],
    pub webs: Webs,
    pub words: Words,
    pub stops: Stops,
    pub warnings: Warnings,
    /// Batches still to go through.
    homework: u32,
    turn: usize,
    pub tally: Tally,
    /// What happened lately. Nothing is learned from this; it is part of what it goes by.
    pub diary: Diary,
    /// How much it studies; 0 never changes its mind. Only the nursery uses anything but 1.
    pub diligence: f32,
    /// At school it is told how much the person likes what it does from moment to moment, by `earn`,
    /// rather than having to wait for the rare hand that comes to pet it. Only in the nursery too.
    pub at_school: bool,
    /// Something worth writing down has happened since it was last saved.
    pub changed: bool,
}

/// What every spider hatches with: raised on simulated people by `cargo run --example raise`.
static INSTINCTS: &[u8] = include_bytes!("instincts.bin");

impl Brain {
    /// Fresh from the egg.
    pub fn hatch() -> Self {
        let mut rng = Rng::new(0x5eed);
        Self::with(read_nets(INSTINCTS).unwrap_or_else(|| (0..HEADS).map(|_| Net::random(&mut rng)).collect()))
    }
    pub fn instincts(self) -> Vec<Net> {
        self.born
    }
    pub fn with(born: Vec<Net>) -> Self {
        Brain {
            heads: born.clone(),
            born,
            teachers: vec![Teacher::default(); HEADS],
            memory: [vec![], vec![]],
            next: [0; 2],
            seen: [0.0; 2],
            recent: VecDeque::new(),
            awaited: [None, None, None],
            webs: Webs::default(),
            words: Words::default(),
            stops: Stops::default(),
            warnings: Warnings::default(),
            homework: 0,
            turn: 0,
            tally: Tally::default(),
            diary: Diary::default(),
            diligence: 1.0,
            at_school: false,
            changed: false,
        }
    }

    /// How one of its heads expects the person to take it.
    pub fn guess(&self, head: usize, x: &Input) -> f32 {
        self.heads[head % HEADS].guess(x)
    }

    /// It starts doing this, and is done with whatever came before.
    pub fn begin(&mut self, x: Input) {
        self.end();
        self.tally.choices += 1;
        self.changed = true;
        self.recent.push_back(Recent { x, since_begin: 0.0, since_end: None, felt: 0.0, asked: false, open: None });
    }
    /// It starts doing this because it was asked to.
    pub fn begin_asked(&mut self, x: Input) {
        self.end();
        self.recent.push_back(Recent { x, since_begin: 0.0, since_end: None, felt: 0.0, asked: true, open: None });
    }
    /// What it just began with is a web of its own. How long that stays up counts for it, however
    /// much later that is known.
    pub fn spins(&mut self, rng: &mut Rng) {
        self.expect(Due::Web, rng);
    }
    /// What it just began with is pointing out a misspelled word. The same goes for that.
    pub fn points_out(&mut self, rng: &mut Rng) {
        self.expect(Due::Word, rng);
    }
    /// This became of the word.
    pub fn word_fared(&mut self, how: Outcome, rng: &mut Rng) {
        let w = &mut self.words;
        let worth = match how {
            Outcome::Fixed => WORD_FIXED,
            Outcome::Left => WORD_LEFT,
            Outcome::Unclear => return self.settle(Due::Word, 0.0, rng),
        };
        w.fixed += (how == Outcome::Fixed) as u32;
        w.left += (how == Outcome::Left) as u32;
        w.lately += (worth.signum() - w.lately) * 0.25;
        self.changed = true;
        self.settle(Due::Word, worth, rng);
    }
    /// What it just began with is stopping them at a button. The same goes for that.
    pub fn warns(&mut self, rng: &mut Rng) {
        self.expect(Due::Button, rng);
    }
    pub fn warning_fared(&mut self, how: Outcome, rng: &mut Rng) {
        let worth = match how {
            Outcome::Fixed => WORD_FIXED,
            Outcome::Left => WORD_LEFT,
            Outcome::Unclear => 0.0,
        };
        self.warnings.fixed += (how == Outcome::Fixed) as u32;
        self.warnings.left += (how == Outcome::Left) as u32;
        self.changed = true;
        self.settle(Due::Button, worth, rng);
    }
    fn expect(&mut self, due: Due, rng: &mut Rng) {
        self.settle(due, 0.0, rng);
        if let Some(r) = self.recent.back_mut() {
            r.open = Some(due);
        }
    }
    /// The last web it spun has been up as long as makes a difference.
    pub fn web_lasts(&mut self, rng: &mut Rng) {
        self.settle(Due::Web, WEB_LASTED, rng);
    }
    /// The last web it spun came down after so many seconds.
    pub fn web_ended(&mut self, secs: f32, broken: bool, rng: &mut Rng) {
        if broken || secs > 0.0 {
            let worth = web_worth(secs, broken);
            let w = &mut self.webs;
            w.spun += 1;
            w.broken += (broken && secs < WEB_SECS[0]) as u32;
            w.lasted += (secs >= WEB_SECS[1]) as u32;
            w.secs += secs;
            w.longest = w.longest.max(secs);
            w.last = secs;
            w.lately += (worth / if worth < 0.0 { -WEB_BROKEN } else { WEB_LASTED } - w.lately) * 0.3;
            self.changed = true;
        }
        self.settle(Due::Web, web_worth(secs, broken), rng);
    }
    fn settle(&mut self, due: Due, worth: f32, rng: &mut Rng) {
        if let Some(r) = self.recent.iter_mut().find(|r| r.open == Some(due)) {
            (r.open, r.felt) = (None, r.felt + worth);
        } else if let Some(mut r) = self.awaited[due as usize].take() {
            r.felt += worth;
            self.take_in(r, rng);
        } else {
            return;
        }
        self.diary.fared([WEAVE, TAP, WARN][due as usize], worth);
    }
    /// If the last thing it did was asked of it: how long ago it began with that.
    pub fn on_request(&self) -> Option<f32> {
        self.recent.back().filter(|r| r.asked).map(|r| r.since_begin)
    }
    /// It is no longer acting on its own choice.
    pub fn end(&mut self) {
        self.diary.end();
        if let Some(last) = self.recent.back_mut() {
            last.since_end.get_or_insert(0.0);
        }
    }
    /// The person let it know what they think.
    pub fn feel(&mut self, what: f32) {
        self.feel_about(what, 0.0);
    }
    /// The same about something from `ago` seconds back. What it began since has no part in it,
    /// unless it did nothing before.
    pub fn feel_about(&mut self, what: f32, ago: f32) {
        self.changed = true;
        let ago = ago.min(self.recent.front().map_or(0.0, |r| r.since_begin));
        if !(self.at_school && what == PETTED) {
            self.credit(what, ago);
        }
        self.diary.feel(what, ago);
    }
    /// The same when it came by hand, which takes the person a moment. After a trick on request it is
    /// for that, however quick they are.
    pub fn feel_hand(&mut self, what: f32, ago: f32) {
        self.feel_about(what, self.on_request().map_or(ago, |since| ago.min(since)));
    }
    fn credit(&mut self, what: f32, ago: f32) {
        for r in self.recent.iter_mut().rev() {
            r.felt += what * credit(r.since_begin, r.since_end, ago);
            if r.asked && r.since_begin >= ago {
                // What it was up to before it was told to do something else did not lead to this.
                break;
            }
        }
    }
    /// The petting it can expect for this moment, going by how much the person likes it.
    pub(crate) fn earn(&mut self, what: f32) {
        if self.at_school && what > 0.0 {
            self.credit(what * PETTED, 0.0);
        }
    }
    pub fn tick(&mut self, dt: f32, rng: &mut Rng) {
        self.diary.tick(dt);
        for r in &mut self.recent {
            r.since_begin += dt;
            if let Some(t) = &mut r.since_end {
                *t += dt;
            }
        }
        while self.recent.front().and_then(|r| r.since_end).is_some_and(|t| t > FORGOTTEN) {
            self.remember(rng);
        }
    }
    /// Whatever happens next has nothing to do with what it did.
    pub fn close_the_day(&mut self, rng: &mut Rng) {
        self.end();
        while !self.recent.is_empty() {
            self.remember(rng);
        }
    }
    fn remember(&mut self, rng: &mut Rng) {
        let Some(r) = self.recent.pop_front() else { return };
        match r.open {
            Some(due) => self.awaited[due as usize] = Some(r),
            None => self.take_in(r, rng),
        }
    }
    fn take_in(&mut self, r: Recent, rng: &mut Rng) {
        let telling = (r.felt.abs() > 0.02) as usize;
        if r.asked && telling == 0 {
            return;
        }
        let heads = (0..HEADS).filter(|_| rng.unit() < 0.7).fold(0u8, |bits, h| bits | 1 << h);
        let lesson = Lesson { x: r.x, y: r.felt.clamp(-MOST, MOST), heads };
        let shelf = &mut self.memory[telling];
        if shelf.len() < KEPT[telling] {
            shelf.push(lesson);
        } else {
            shelf[self.next[telling]] = lesson;
        }
        if let Some(i) = pair_of(&r.x) {
            self.warnings.tried[i] += 1;
        }
        if r.x[CROSS_INPUT] != 0 {
            let s = &mut self.stops;
            *[&mut s.ignored, &mut s.felt][telling] += 1;
            s.in_vain = if r.felt > 0.02 { 0 } else { s.in_vain + 1 };
        }
        self.next[telling] = (self.next[telling] + 1) % KEPT[telling];
        self.seen[telling] += 1.0;
        if self.seen[0] > 20000.0 {
            // Recent habits count for more than old ones.
            self.seen = self.seen.map(|n| n * 0.5);
        }
        self.homework = (self.homework + (HOMEWORK[telling] * self.diligence) as u32).min(1500);
        self.changed = true;
    }

    /// One small helping of homework, light enough for every frame. False when there is none.
    pub fn learn(&mut self, rng: &mut Rng) -> bool {
        if self.homework == 0 {
            return false;
        }
        self.homework -= 1;
        self.turn = (self.turn + 1) % HEADS;
        let head = self.turn;
        // Half of every batch is telling, though those are rare; the weights put that right again,
        // but only partly, so that rare things are not drowned out either.
        let all = self.seen[0] + self.seen[1];
        let mut picks: Vec<(usize, usize, f32)> = Vec::with_capacity(BATCH);
        for i in 0..BATCH {
            let shelf = if self.memory[1].is_empty() { 0 } else if self.memory[0].is_empty() { 1 } else { i % 2 };
            let share = if self.memory[1 - shelf].is_empty() { 1.0 } else { 0.5 };
            let n = self.memory[shelf].len();
            if n > 0 {
                let at = ((rng.unit() * n as f32) as usize).min(n - 1);
                picks.push((shelf, at, (self.seen[shelf] / all / share).sqrt()));
            }
        }
        let trust = |l: &Lesson| {
            let (n, enough) = if l.x[WEB_INPUT] != 0 {
                (self.webs.spun as f32, FEW_WILL_DO)
            } else if l.x[TAP_INPUT] != 0 {
                ((self.words.fixed + self.words.left) as f32, FEW_WILL_DO)
            } else if l.x[WARN_INPUT] != 0 {
                (pair_of(&l.x).map_or(0, |i| self.warnings.tried[i]) as f32, ONE_OR_TWO)
            } else if l.x[CROSS_INPUT] != 0 {
                ((self.stops.ignored + self.stops.felt) as f32, FEW_WILL_DO)
            } else {
                (all, GROWN_UP)
            };
            n / (n + enough)
        };
        let lessons: Vec<(Lesson, f32)> = picks
            .iter()
            .map(|&(shelf, at, weight)| (&self.memory[shelf][at], weight))
            .filter(|(l, _)| l.heads >> head & 1 == 1)
            .map(|(l, weight)| {
                let expected = self.born[head].guess(&l.x);
                (Lesson { y: expected + (l.y - expected) * trust(l), ..l.clone() }, weight)
            })
            .collect();
        self.teachers[head].teach(&mut self.heads[head], Some(&self.born[head]), RATE, lessons.iter().map(|(l, w)| (l, *w)));
        true
    }
    /// Lessons kept, and how many of them were telling.
    pub fn lessons(&self) -> (usize, usize) {
        (self.memory[0].len() + self.memory[1].len(), self.memory[1].len())
    }
    /// Its memories, for raising the next generation.
    pub fn take_lessons(&mut self) -> Vec<Lesson> {
        self.next = [0; 2];
        self.homework = 0;
        self.memory.iter_mut().flat_map(std::mem::take).collect()
    }

    /// A copy as it would be written down now, with what it did so far settled. It goes on itself
    /// as if nothing had happened.
    pub fn settled(&self, rng: &mut Rng) -> Self {
        let mut copy = self.clone();
        copy.close_the_day(rng);
        copy
    }
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = header();
        write_nets(&mut out, &self.heads);
        let t = &self.tally;
        for n in [t.petted, t.moved, t.sent_away, t.choices, self.homework] {
            out.extend(n.to_le_bytes());
        }
        for shelf in 0..2 {
            out.extend(self.seen[shelf].to_le_bytes());
            out.extend((self.next[shelf] as u32).to_le_bytes());
            out.extend((self.memory[shelf].len() as u32).to_le_bytes());
            for l in &self.memory[shelf] {
                out.extend(l.x.iter().map(|x| *x as u8));
                out.extend(l.y.to_le_bytes());
                out.push(l.heads);
            }
        }
        // At the end, where a file from before there were treats just stops.
        out.extend(t.treated.to_le_bytes());
        // And one from before there was a diary stops here.
        self.diary.write(&mut out, now());
        // And one from before it knew how its webs fared here.
        let w = &self.webs;
        for n in [w.spun, w.broken, w.lasted] {
            out.extend(n.to_le_bytes());
        }
        for n in [w.secs, w.longest, w.last, w.lately] {
            out.extend(n.to_le_bytes());
        }
        // And one from before it knew a misspelled word when it saw one.
        let w = &self.words;
        out.extend(w.fixed.to_le_bytes());
        out.extend(w.left.to_le_bytes());
        out.extend(w.lately.to_le_bytes());
        // And one from before it could tell anybody to stop here.
        let s = &self.stops;
        out.extend([s.ignored, s.felt, s.in_vain].iter().flat_map(|n| n.to_le_bytes()));
        // And one from before it minded the buttons here.
        let w = &self.warnings;
        out.extend([w.fixed, w.left].iter().chain(&w.tried).flat_map(|n| n.to_le_bytes()));
        out
    }
    pub fn save(&mut self, file: &Path) -> std::io::Result<()> {
        // Never half a brain, even if the power goes.
        let fresh = file.with_extension("new");
        std::fs::write(&fresh, self.bytes())?;
        std::fs::rename(&fresh, file)?;
        self.changed = false;
        Ok(())
    }
    /// The brain it had, or a new one if there is none or it no longer fits.
    pub fn load(file: &Path) -> Self {
        let mut brain = Self::hatch();
        if let Some(old) = std::fs::read(file).ok().and_then(|bytes| Self::read(&bytes, brain.born.clone())) {
            brain = old;
        }
        brain
    }
    /// One that was written down with `bytes`, here or elsewhere. None if it is no sound brain.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        Self::read(bytes, Self::hatch().born).filter(|b| b.heads.iter().flat_map(|n| &n.w).all(|w| w.abs() < 100.0))
    }
    fn read(bytes: &[u8], born: Vec<Net>) -> Option<Self> {
        let mut brain = Self::with(born);
        let inputs = inputs_of(bytes)?;
        let instincts = inputs_of(INSTINCTS).unwrap_or(INPUTS);
        let grown = inputs < instincts.min(SAME_SINCE);
        if !grown {
            brain.heads = read_nets(bytes)?;
            // What it was born with about things it never heard of before.
            for (head, born) in brain.heads.iter_mut().zip(&brain.born) {
                (0..PARAMS).filter(|i| input_of(*i).is_some_and(|x| x >= inputs)).for_each(|i| head.w[i] = born.w[i]);
            }
        }
        let mut r = Reader(bytes.get(HEADER + HEADS * params(inputs) * 4..)?);
        brain.tally = Tally { petted: r.u32()?, moved: r.u32()?, sent_away: r.u32()?, choices: r.u32()?, treated: 0 };
        brain.homework = r.u32()?.min(1500);
        for shelf in 0..2 {
            brain.seen[shelf] = r.f32()?.max(0.0);
            brain.next[shelf] = r.u32()? as usize % KEPT[shelf];
            for _ in 0..(r.u32()? as usize).min(KEPT[shelf]) {
                let x = r.take(inputs)?;
                brain.memory[shelf].push(Lesson { x: std::array::from_fn(|i| x.get(i).map_or(0, |x| *x as i8)), y: r.f32()?.clamp(-MOST, MOST), heads: r.take(1)?[0] });
            }
        }
        brain.tally.treated = r.u32().unwrap_or(0);
        if let Some(diary) = Diary::read(&mut r, now()) {
            brain.diary = diary;
            brain.webs = Webs::read(&mut r).unwrap_or_default();
            brain.words = Words::read(&mut r).unwrap_or_default();
            brain.stops = Stops::read(&mut r).unwrap_or_default();
            brain.warnings = Warnings::read(&mut r).unwrap_or_default();
        }
        if grown {
            // There are instincts about more things now than it was born with. It starts from those, and
            // goes over all that happened to it again.
            let mut rng = Rng::new(0xb00c);
            brain.homework = (0..2).map(|i| brain.memory[i].len() as f32 * HOMEWORK[i]).sum::<f32>().min(20_000.0) as u32;
            while brain.learn(&mut rng) {}
            brain.changed = true;
        }
        Some(brain)
    }
}

impl Webs {
    fn read(r: &mut Reader) -> Option<Self> {
        Some(Webs { spun: r.u32()?, broken: r.u32()?, lasted: r.u32()?, secs: r.f32()?, longest: r.f32()?, last: r.f32()?, lately: r.f32()?.clamp(-1.0, 1.0) })
    }
}

impl Warnings {
    fn read(r: &mut Reader) -> Option<Self> {
        let mut w = Warnings { fixed: r.u32()?, left: r.u32()?, tried: [0; PAIRS] };
        for n in &mut w.tried {
            *n = r.u32()?;
        }
        Some(w)
    }
}

impl Stops {
    fn read(r: &mut Reader) -> Option<Self> {
        Some(Stops { ignored: r.u32()?, felt: r.u32()?, in_vain: r.u32()? })
    }
}

impl Words {
    fn read(r: &mut Reader) -> Option<Self> {
        Some(Words { fixed: r.u32()?, left: r.u32()?, lately: r.f32()?.clamp(-1.0, 1.0) })
    }
}

/// Seconds on the clock on the wall.
fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

const HEADER: usize = 16;
fn header() -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    for n in [LAYOUT, INPUTS as u32, HIDDEN as u32] {
        out.extend(n.to_le_bytes());
    }
    out
}
fn write_nets(out: &mut Vec<u8>, nets: &[Net]) {
    out.extend(nets.iter().flat_map(|n| &n.w).flat_map(|w| w.to_le_bytes()));
}
pub fn instincts_file(nets: &[Net]) -> Vec<u8> {
    let mut out = header();
    write_nets(&mut out, nets);
    out
}
/// How many things the brain in this file noticed; None if it is no brain, or one from the future.
fn inputs_of(bytes: &[u8]) -> Option<usize> {
    let head = bytes.get(..HEADER)?;
    let inputs = u32::from_le_bytes(head[8..12].try_into().ok()?) as usize;
    let ours = header();
    (head[..8] == ours[..8] && head[12..] == ours[12..] && (1..=INPUTS).contains(&inputs)).then_some(inputs)
}
fn read_nets(bytes: &[u8]) -> Option<Vec<Net>> {
    let inputs = inputs_of(bytes)?;
    let mut r = Reader(&bytes[HEADER..]);
    (0..HEADS).map(|_| (0..params(inputs)).map(|_| r.f32()).collect::<Option<Vec<f32>>>().map(|w| widened(&w, inputs))).collect()
}
/// A network from when there were fewer inputs. It works just as it did: those since have no effect
/// until it learns something about them.
fn widened(old: &[f32], inputs: usize) -> Net {
    let mut w = vec![0.0; PARAMS];
    for h in 0..HIDDEN {
        w[h * INPUTS..][..inputs].copy_from_slice(&old[h * inputs..][..inputs]);
    }
    let (from, to) = (&old[HIDDEN * inputs..], &mut w[HIDDEN * INPUTS..]);
    // Two numbers for each hidden unit, then the straight path, then one for everything.
    to[..2 * HIDDEN + inputs].copy_from_slice(&from[..2 * HIDDEN + inputs]);
    to[2 * HIDDEN + INPUTS] = from[2 * HIDDEN + inputs];
    Net { w }
}
pub(crate) struct Reader<'a>(pub &'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn f32(&mut self) -> Option<f32> {
        self.take(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).filter(|f| f.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(on: &[usize]) -> Input {
        let mut x = [0i8; INPUTS];
        on.iter().for_each(|i| x[*i] = 127);
        x
    }
    fn blank(seed: u32) -> Brain {
        let mut rng = Rng::new(seed);
        Brain::with((0..HEADS).map(|_| Net::random(&mut rng)).collect())
    }
    fn opinion(b: &Brain, x: &Input) -> f32 {
        (0..HEADS).map(|h| b.guess(h, x)).sum::<f32>() / HEADS as f32
    }

    #[test]
    fn credit_goes_to_what_it_was_doing_then_less_to_what_came_before() {
        let mut rng = Rng::new(3);
        let mut b = blank(1);
        for i in 0..3 {
            b.begin(moment(&[i]));
            b.tick(HALF_LIFE, &mut rng);
        }
        b.feel(MOVED);
        b.close_the_day(&mut rng);
        let felt: Vec<f32> = (0..3).map(|i| b.memory[1].iter().find(|l| l.x == moment(&[i])).unwrap().y / MOVED).collect();
        assert!((felt[2] - 1.0).abs() < 0.01 && (felt[1] - 0.5).abs() < 0.01 && (felt[0] - 0.25).abs() < 0.01, "{felt:?}");
    }
    #[test]
    fn a_late_reward_goes_to_what_it_was_for() {
        let mut rng = Rng::new(3);
        let mut b = blank(1);
        for i in 0..3 {
            b.begin(moment(&[i]));
            b.tick(HALF_LIFE, &mut rng);
        }
        // For something halfway through the second.
        b.feel_about(TREATED, HALF_LIFE * 1.5);
        b.close_the_day(&mut rng);
        let felt = |i: usize| b.memory.iter().flatten().find(|l| l.x == moment(&[i])).unwrap().y / TREATED;
        assert!((felt(1) - 1.0).abs() < 0.01 && (felt(0) - 0.707).abs() < 0.01 && felt(2) == 0.0, "{} {} {}", felt(0), felt(1), felt(2));
        // It has done one thing only, just now: then that is what it is for.
        b.begin(moment(&[5]));
        b.tick(1.0, &mut rng);
        b.feel_about(TREATED, 20.0);
        b.close_the_day(&mut rng);
        assert_eq!(b.memory[1].iter().find(|l| l.x == moment(&[5])).unwrap().y, TREATED);
    }
    #[test]
    fn a_trick_it_was_asked_for_only_counts_when_the_person_responds() {
        let mut rng = Rng::new(3);
        let lessons = |reward: Option<f32>, rng: &mut Rng| {
            let mut b = blank(1);
            b.begin(moment(&[0]));
            b.tick(5.0, rng);
            b.begin_asked(moment(&[1]));
            b.tick(3.0, rng);
            reward.into_iter().for_each(|r| b.feel(r));
            b.close_the_day(rng);
            let felt = |i: usize| b.memory.iter().flatten().find(|l| l.x == moment(&[i])).map(|l| l.y);
            (felt(0), felt(1), b.tally.choices)
        };
        assert_eq!(lessons(None, &mut rng), (Some(0.0), None, 1), "nothing said, nothing learned");
        assert_eq!(lessons(Some(PETTED), &mut rng), (Some(0.0), Some(PETTED), 1), "all of it for the trick");
        assert_eq!(lessons(Some(MOVED), &mut rng), (Some(0.0), Some(MOVED), 1));
    }
    #[test]
    fn a_web_is_worth_a_little_for_lasting_and_costs_a_little_when_broken_early() {
        let broken = [0.0, 60.0, 120.0, 210.0, 300.0, 9000.0].map(|secs| web_worth(secs, true));
        for (got, want) in broken.into_iter().zip([-0.15, -0.075, 0.0, 0.05, 0.1, 0.1]) {
            assert!((got - want).abs() < 1e-5, "{broken:?}");
        }
        assert_eq!([0.0, 60.0, 119.0].map(|secs| web_worth(secs, false)), [0.0; 3], "it may take it down itself");
        assert_eq!(web_worth(210.0, false), web_worth(210.0, true));
    }
    #[test]
    fn what_becomes_of_a_web_is_a_lesson_about_spinning_it_and_nothing_else() {
        let mut rng = Rng::new(3);
        // It spins a web, does four other things, and then the web meets its fate.
        let lessons = |secs: f32, fate: &dyn Fn(&mut Brain, &mut Rng), rng: &mut Rng| {
            let mut b = blank(1);
            b.begin(moment(&[0]));
            b.tick(5.0, rng);
            b.begin(moment(&[1]));
            b.spins(rng);
            for i in 2..6 {
                b.tick(secs / 4.0, rng);
                b.begin(moment(&[i]));
            }
            fate(&mut b, rng);
            b.close_the_day(rng);
            assert_eq!(b.lessons().0, 6, "each once");
            let felt: Vec<f32> = (0..6).map(|i| b.memory.iter().flatten().find(|l| l.x == moment(&[i])).unwrap().y).collect();
            assert!(felt.iter().enumerate().all(|(i, y)| i == 1 || *y == 0.0), "{felt:?}");
            (felt[1], b.webs)
        };
        // Whether its turn to be remembered has come by then or not.
        let (at_once, webs) = lessons(4.0, &|b, rng| b.web_ended(0.0, true, rng), &mut rng);
        assert_eq!((at_once, webs.spun, webs.broken, webs.lasted), (WEB_BROKEN, 1, 1, 0));
        assert!(webs.lately < -0.2);
        let (late, webs) = lessons(400.0, &|b, rng| {
            b.web_lasts(rng);
            // That was all there is to be had, however it ends.
            b.web_ended(1000.0, true, rng);
        }, &mut rng);
        assert_eq!((late, webs), (WEB_LASTED, Webs { spun: 1, broken: 0, lasted: 1, secs: 1000.0, longest: 1000.0, last: 1000.0, lately: 0.3 }));
        // Never finished and taken down again: it did not count.
        assert_eq!(lessons(80.0, &|b, rng| b.web_ended(0.0, false, rng), &mut rng), (0.0, Webs::default()));
    }
    #[test]
    fn learns_which_deeds_are_liked_and_that_it_depends() {
        // Input 0 is typing, 1 is standing on the text, 2 is waving.
        let mut rng = Rng::new(5);
        let mut b = blank(2);
        for round in 0..4000 {
            let deed = [moment(&[0, 1]), moment(&[1]), moment(&[2]), moment(&[0])][round % 4];
            b.begin(deed);
            b.tick(1.0, &mut rng);
            match round % 4 {
                0 => b.feel(MOVED),
                2 if round % 8 == 2 => b.feel(PETTED),
                _ => {}
            }
            b.close_the_day(&mut rng);
            for _ in 0..2 {
                b.learn(&mut rng);
            }
        }
        let [bad, fine, liked] = [moment(&[0, 1]), moment(&[1]), moment(&[2])].map(|x| opinion(&b, &x));
        assert!(bad < fine - 0.1 && liked > fine + 0.1, "{bad} {fine} {liked}");
    }
    #[test]
    fn a_brain_that_noticed_less_keeps_its_memories() {
        let mut rng = Rng::new(11);
        let mut b = Brain::hatch();
        let liked = moment(&[2, 30]);
        for _ in 0..400 {
            b.begin(liked);
            b.feel(PETTED);
            b.close_the_day(&mut rng);
        }
        b.tally.petted = 400;
        // The same as it would have been written with eleven inputs fewer than its instincts know of.
        let few = SAME_SINCE - 11;
        let mut old = MAGIC.to_vec();
        for n in [LAYOUT, few as u32, HIDDEN as u32] {
            old.extend(n.to_le_bytes());
        }
        old.extend(vec![0u8; HEADS * params(few) * 4]);
        for n in [400u32, 0, 0, 400, 0] {
            old.extend(n.to_le_bytes());
        }
        for shelf in 0..2 {
            old.extend(b.seen[shelf].to_le_bytes());
            old.extend((b.next[shelf] as u32).to_le_bytes());
            old.extend((b.memory[shelf].len() as u32).to_le_bytes());
            for l in &b.memory[shelf] {
                old.extend(l.x[..few].iter().map(|x| *x as u8));
                old.extend(l.y.to_le_bytes());
                old.push(l.heads);
            }
        }
        let again = Brain::read(&old, Brain::hatch().born).unwrap();
        assert_eq!((again.tally.petted, again.lessons(), again.homework, again.changed), (400, (400, 400), 0, true));
        for head in 0..HEADS {
            let (before, after) = (Brain::hatch().guess(head, &liked), again.guess(head, &liked));
            assert!(after > before + 0.1, "head {head}: {before} then {after}");
        }
    }
    #[test]
    fn a_brain_from_before_only_gains_what_is_new() {
        // One written when it could not yet tell how the PC is doing.
        const FEW: usize = crate::wits::TELL_INPUT;
        assert!((SAME_SINCE..INPUTS).contains(&FEW));
        let mut rng = Rng::new(11);
        let mut old = MAGIC.to_vec();
        for n in [LAYOUT, FEW as u32, HIDDEN as u32] {
            old.extend(n.to_le_bytes());
        }
        let learned: Vec<Vec<f32>> = (0..HEADS).map(|_| (0..params(FEW)).map(|_| rng.range(-0.3, 0.3)).collect()).collect();
        old.extend(learned.iter().flatten().flat_map(|w| w.to_le_bytes()));
        for n in [81u32, 23, 0, 2415, 0] {
            old.extend(n.to_le_bytes());
        }
        for _ in 0..2 {
            old.extend([0u8; 12]);
        }
        let again = Brain::read(&old, Brain::hatch().born).unwrap();
        assert_eq!((again.tally.petted, again.tally.choices, again.homework), (81, 2415, 0));
        for (head, was) in learned.iter().enumerate() {
            let (now, was, born) = (&again.heads[head], widened(was, FEW), &again.born[head]);
            let mut x = moment(&[3, 40, 200]);
            assert_eq!(now.guess(&x), was.guess(&x), "all it had learned is as it was");
            x[FEW..].fill(60);
            assert_ne!(now.guess(&x), was.guess(&x), "and it has a notion of the new trick");
            assert!((0..PARAMS).all(|i| now.w[i] == if input_of(i).is_some_and(|x| x >= FEW) { born.w[i] } else { was.w[i] }));
        }
    }
    #[test]
    fn a_network_works_as_before_when_there_is_more_to_notice() {
        const FEW: usize = INPUTS - 7;
        let mut rng = Rng::new(9);
        let old: Vec<f32> = (0..params(FEW)).map(|_| rng.range(-0.5, 0.5)).collect();
        let net = widened(&old, FEW);
        let mut x = [0i8; INPUTS];
        x[..FEW].iter_mut().for_each(|x| *x = rng.range(-127.0, 127.0) as i8);
        // Worked out by hand.
        let at = |i: usize| x[i] as f32 / 127.0;
        let (bias, rest) = old[HIDDEN * FEW..].split_at(HIDDEN);
        let hidden = |h: usize| ((0..FEW).map(|i| old[h * FEW + i] * at(i)).sum::<f32>() + bias[h]).tanh();
        let want = (0..HIDDEN).map(|h| rest[h] * hidden(h)).sum::<f32>() + (0..FEW).map(|i| rest[HIDDEN + i] * at(i)).sum::<f32>() + rest[HIDDEN + FEW];
        assert!((net.guess(&x) - want).abs() < 1e-3, "{} {want}", net.guess(&x));
        let before = net.guess(&x);
        x[FEW..].fill(127);
        assert_eq!(net.guess(&x), before, "no opinion on the new ones");
    }
    #[test]
    fn remembers_across_a_restart_and_survives_a_broken_file() {
        let mut rng = Rng::new(7);
        let mut b = Brain::hatch();
        for i in 0..40 {
            b.begin(moment(&[i % 9]));
            b.diary.begin(i % 9, crate::vec2::v(i as f32, 0.0));
            b.tick(2.0, &mut rng);
            if i % 5 == 0 {
                b.feel(PETTED);
                b.tally.petted += 1;
                b.tally.treated += 1;
            }
        }
        b.web_ended(77.0, true, &mut rng);
        b.word_fared(Outcome::Fixed, &mut rng);
        b.close_the_day(&mut rng);
        b.warnings.tried[5] = 9;
        b.stops = Stops { ignored: 4, felt: 3, in_vain: 2 };
        for _ in 0..50 {
            b.learn(&mut rng);
        }
        let file = std::env::temp_dir().join(format!("spider_brain_{}.bin", std::process::id()));
        b.save(&file).unwrap();
        assert!(!b.changed);
        let again = Brain::load(&file);
        assert_eq!((again.tally, again.lessons(), again.homework), (b.tally, b.lessons(), b.homework));
        assert_eq!(again.guess(3, &moment(&[4])), b.guess(3, &moment(&[4])));
        let deeds = |b: &Brain| b.diary.latest().map(|p| (p.deed, p.felt)).collect::<Vec<_>>();
        assert_eq!((deeds(&again), deeds(&again).len()), (deeds(&b), 4));
        assert_eq!((again.webs, again.webs.last), (b.webs, 77.0));
        assert_eq!((again.words, again.words.fixed, again.stops), (b.words, 1, Stops { ignored: 4, felt: 3, in_vain: 2 }));
        assert_eq!(again.warnings, b.warnings);
        let whole = std::fs::read(&file).unwrap();
        b.feel(TREATED);
        assert!(b.changed, "worth keeping, even if there was nothing it was for");
        let mut diary = vec![];
        b.diary.write(&mut diary, 0);
        // Written before it could tell anybody to stop, before it knew about misspelled words, before it kept count of its webs, before there was
        // a diary, and before there were treats.
        const BUTTONS: usize = (2 + PAIRS) * 4;
        const STOPS: usize = BUTTONS + 3 * 4;
        const WORDS: usize = STOPS + 3 * 4;
        const WEBS: usize = WORDS + 7 * 4;
        for (less, treated, past, webs) in [(WORDS, b.tally.treated, 4, b.webs), (WEBS, b.tally.treated, 4, Webs::default()), (WEBS + diary.len(), b.tally.treated, 0, Webs::default()), (WEBS + diary.len() + 4, 0, 0, Webs::default())] {
            std::fs::write(&file, &whole[..whole.len() - less]).unwrap();
            let old = Brain::load(&file);
            assert_eq!((old.tally, old.lessons()), (Tally { treated, ..b.tally }, b.lessons()));
            assert_eq!((old.diary.latest().count(), old.webs, old.words, old.stops), (past, webs, Words::default(), Stops::default()));
        }
        std::fs::write(&file, &whole[..whole.len() - STOPS]).unwrap();
        let old = Brain::load(&file);
        assert_eq!((old.tally, old.words, old.stops), (b.tally, b.words, Stops::default()));
        for damaged in [&whole[..whole.len() / 2], &whole[..10], b"nonsense".as_slice()] {
            std::fs::write(&file, damaged).unwrap();
            assert_eq!(Brain::load(&file).tally, Tally::default());
        }
        let _ = std::fs::remove_file(&file);
    }
}
