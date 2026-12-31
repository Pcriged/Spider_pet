//! What the spider is doing and why: a queue of acts, plus how it idles when nobody needs it.
//! Everything here is theatre. Nothing in this program clicks or types, and the only thing it
//! really moves is a notification pop-up, when it is allowed to kick them.
use crate::antics::Ride;
use crate::ball::Ball;
use crate::body::{Body, Stance, REACH};
use crate::carry::Carry;
use crate::duties::Job;
use crate::fly::Fly;
use crate::hunt::{Hunt, Move};
use crate::vec2::{turn_between, v, Rng, V};
use crate::vitals::{Topic, Vitals};
use crate::scenery::{top_at, Window};
use crate::web::{perch_beside, Web};
use crate::wits::{Pace, Wits};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Goto(V),
    Click { at: V, times: u32, button: Button },
    Type { at: Option<V>, text: String, secs: f32 },
    Key { at: Option<V>, label: String },
    Scroll { at: Option<V>, down: f32 },
    Drag { from: V, to: V },
    /// Hang on to the live pointer until `Mind::let_go`.
    Grip { from: V, at: V },
    Say { text: String, secs: f32 },
    Wave,
    Hop,
    Drop { to: V },
    Home,
    Sleep,
    /// Spin a web in the corner, or carry on with an unfinished one.
    Weave,
    /// Go and stand exactly there.
    Perch { at: V },
    /// Roll the web into a ball and throw it away.
    CleanUp,
    /// Leap onto the pointer.
    Pounce { at: V },
    /// Climb the window it has been given and potter about on its edges.
    Ride,
    /// Dangle on a thread from a window's title bar, `along` it from the left, then climb back up.
    Hang { window: isize, along: f32, length: f32, secs: f32 },
    /// Lose its footing and drop to the bottom of the screen.
    Fall,
    PlayDead { secs: f32 },
    /// Pounce on the fly.
    Snatch { at: V },
    /// Lower itself from the top of the screen to deliver a message.
    Remind { text: String, secs: f32 },
    /// Boot this box off the right of the screen.
    Kick { target: Rect },
    /// Go there and tell how the PC is doing.
    Check { to: V, topic: Topic },
    /// Go there and tap on this misspelled word.
    Tap { word: Rect, to: V },
    /// Go there and tap on this thing, for somebody who wants to know where it is.
    Show { thing: Rect, to: V },
    /// Go there, next to the pointer, and cross its front legs at it: stop. If the pointer has moved on by
    /// then it goes after it, but not for ever.
    /// `warn` if it is about this button while there are misspelled words.
    Cross { to: V, tries: u8, warn: bool },
    /// Go there because it wants to.
    Wander { to: V, pace: Pace },
    /// In a person's hand until `Mind::put_down`.
    Carried,
    /// Climb out of sight for good.
    Leave,
    /// Reports that everything queued before it is finished.
    Done(u64),
}

pub enum Fx {
    Ripple { at: V, button: Button },
    /// The kind that goes under a misspelled word.
    Squiggle { at: V },
    /// Look here.
    Here { at: V },
    /// Not one step further.
    Halt { at: V },
    Keycap { from: V, drift: V, label: String },
    Chevron { at: V, down: bool },
    Dust { at: V },
    Heart { at: V },
    Zzz { at: V },
    Sweat { at: V, drift: V },
    Star { at: V, phase: f32 },
    Thought { at: V },
    Confetti { at: V, fling: V, hue: u8 },
    Crumb { at: V, fling: V },
}
/// The page under its feet while it scrolls, drawn as a few lines of text going by.
#[derive(Clone, Copy)]
pub struct Page {
    pub at: V,
    /// How far it has been hauled; up is negative.
    pub offset: f32,
    pub shown: f32,
}
pub struct Effect {
    pub fx: Fx,
    pub age: f32,
    pub life: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Working,
    Idle,
    Asleep,
}

/// What the spider can sense of the PC around it.
#[derive(Clone, Copy)]
pub struct Senses {
    pub pointer: V,
    /// A person, not software, moved the pointer last.
    pub human: bool,
    /// Seconds since anyone touched the PC.
    pub untouched: f32,
    /// Seconds since a person did, whatever software has been up to.
    pub away: f32,
    /// A game, film or presentation fills the screen.
    pub fullscreen: bool,
    /// The window it is climbing, or could climb; None once that window is gone.
    pub ledge: Option<Rect>,
}

/// How the PC is feeling, which the spider takes personally.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Health {
    pub hot: bool,
    pub tired: bool,
    pub loaded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: V,
    pub max: V,
}
impl Rect {
    pub fn contains(&self, p: V) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
    pub fn clamp(&self, p: V, margin: f32) -> V {
        v(
            p.x.clamp(self.min.x + margin, (self.max.x - margin).max(self.min.x + margin)),
            p.y.clamp(self.min.y + margin, (self.max.y - margin).max(self.min.y + margin)),
        )
    }
}

/// Something on screen that is waiting for the person.
pub struct Alert {
    pub target: Rect,
    pub text: String,
    /// Any click by the person will do, because there is no particular window to answer.
    pub anywhere: bool,
    nudge: f32,
}

pub(crate) enum Travel {
    Run,
    Crouch { t: f32 },
    Leap { from: V, t: f32, secs: f32 },
    Land { t: f32 },
}

pub struct Mind {
    pub body: Body,
    pub effects: Vec<Effect>,
    pub bubble: Option<(String, f32)>,
    pub mood: Mood,
    /// Local direction the big eyes point, each axis in -1..1.
    pub gaze: V,
    pub eyelids: f32,
    /// Where the silk is attached, while hanging from it.
    pub silk: Option<V>,
    pub work_area: Rect,
    /// Other screens there are, less their taskbars. It may hang webs there too.
    pub other_screens: Vec<Rect>,
    pub finished: u64,
    pub rng: Rng,
    pub web: Option<Web>,
    /// Untouched seconds before weaving; None means never unasked.
    pub weave_after: Option<f32>,
    pub hunt: Hunt,
    pub alert: Option<Alert>,
    /// Seconds away before an alert becomes a web; None means never.
    pub call_after: Option<f32>,
    /// Shown under guests, so they can be told apart.
    pub name: Option<String>,
    /// Places to the left of the corner where this spider lives.
    pub den: f32,
    pub health: Health,
    /// The figures behind that. None if it is not to look.
    pub vitals: Option<Vitals>,
    pub fly: Option<Fly>,
    pub flies_on: bool,
    pub climbs: bool,
    pub job: Option<Job>,
    /// What the agent it stands for is busy with.
    pub agent: Option<String>,
    /// Set for one frame when a kick lands.
    pub kicked: bool,
    pub departed: bool,
    pub(crate) agent_age: f32,
    pub(crate) ride: Ride,
    pub(crate) carry: Carry,
    pub wits: Wits,
    /// Where a person put it, which is home from then on; None is its usual corner.
    pub roost: Option<V>,
    /// Seconds left of staying there without being tempted away.
    pub(crate) staying: f32,
    pub(crate) outing: f32,
    pub(crate) fly_due: f32,
    pub(crate) fly_wiggle: f32,
    pub(crate) next_drip: f32,
    /// Every window on screen, front to back.
    pub windows: Vec<Window>,
    /// The window it is standing on, where that was a moment ago, and for how long it has stood there.
    pub(crate) footing: Option<(isize, Rect, f32)>,
    pub page: Option<Page>,
    /// Seconds left of standing by while a person scrolls; 0 when acting out a scroll of its own.
    pub(crate) helping: f32,
    pub(crate) itch: f32,
    /// Seconds left of holding on tight.
    pub(crate) cling: f32,
    /// How far its body trails behind its feet.
    pub(crate) lean: V,
    pub(crate) next_whoa: f32,
    pub(crate) fall_from: f32,
    /// Words waiting to be woven, and how long they should then stay up.
    pub(crate) message: Option<String>,
    pub(crate) message_secs: Option<f32>,
    pub(crate) message_speed: f32,
    /// The web it has rolled up, in its hands or in the air.
    pub ball: Option<Ball>,
    pub(crate) web_in_the_way: f32,
    pub(crate) queue: VecDeque<Act>,
    pub(crate) now: Option<Act>,
    pub(crate) travel: Option<Travel>,
    pub(crate) clock: f32,
    pub(crate) beats: u32,
    pub(crate) last_touch: V,
    pub(crate) quiet: f32,
    pub(crate) next_whim: f32,
    pub(crate) blink: f32,
    pub(crate) whim: bool,
    pub(crate) stalking: bool,
}

const LEAP_FROM: f32 = 330.0;
const WEAVING_PACE: f32 = 460.0;
const URGENT_PACE: f32 = 1050.0;
const WRITING_PACE: f32 = 640.0;
/// How long a web may stay up once the PC is in use again.
const WEB_WELCOME_SECS: f32 = 90.0;

impl Mind {
    pub fn new(work_area: Rect, s: f32, seed: u32) -> Self {
        let home = home_of(work_area, s);
        let mut m = Mind {
            body: Body::new(home, s),
            effects: vec![],
            bubble: None,
            mood: Mood::Idle,
            gaze: V::default(),
            eyelids: 0.0,
            silk: None,
            work_area,
            other_screens: vec![],
            finished: 0,
            rng: Rng::new(seed),
            web: None,
            weave_after: None,
            hunt: Hunt::default(),
            alert: None,
            call_after: None,
            name: None,
            den: 0.0,
            health: Health::default(),
            vitals: None,
            fly: None,
            flies_on: false,
            climbs: false,
            job: None,
            agent: None,
            kicked: false,
            departed: false,
            agent_age: 0.0,
            ride: Ride::default(),
            carry: Carry::default(),
            wits: Wits::default(),
            roost: None,
            staying: 0.0,
            outing: 40.0,
            fly_due: 200.0,
            fly_wiggle: 0.0,
            next_drip: 0.0,
            windows: vec![],
            footing: None,
            page: None,
            helping: 0.0,
            itch: 0.0,
            cling: 0.0,
            lean: V::default(),
            next_whoa: 0.0,
            fall_from: 0.0,
            message: None,
            message_secs: None,
            message_speed: 1.0,
            ball: None,
            web_in_the_way: 0.0,
            queue: VecDeque::new(),
            now: None,
            travel: None,
            clock: 0.0,
            beats: 0,
            last_touch: home,
            quiet: 0.0,
            next_whim: 6.0,
            blink: 2.0,
            whim: false,
            stalking: false,
        };
        m.begin(Act::Drop { to: home });
        m
    }

    pub fn doing(&self) -> &'static str {
        match (&self.now, self.mood) {
            (None, Mood::Asleep) => "sleeping",
            (None, _) if self.alert.is_some() => "point",
            (None, _) if self.job.is_some() => "progress",
            (None, _) if self.agent.is_some() => "pace",
            (None, _) if self.cling > 0.0 => "cling",
            (None, _) if self.stalking => "stalk",
            (None, _) => "idle",
            (Some(a), _) => match a {
                Act::Goto(_) => "goto",
                Act::Click { .. } => "click",
                Act::Type { .. } => "type",
                Act::Key { .. } => "key",
                Act::Scroll { .. } => "scroll",
                Act::Drag { .. } => "drag",
                Act::Grip { .. } => "grip",
                Act::Say { .. } => "say",
                Act::Wave => "wave",
                Act::Hop => "hop",
                Act::Drop { .. } => "drop",
                Act::Home => "home",
                Act::Sleep => "sleep",
                Act::Weave => "weave",
                Act::Pounce { .. } => "pounce",
                Act::Perch { .. } => "point",
                Act::CleanUp => "clean",
                Act::Ride => "climb",
                Act::Hang { .. } => "hang",
                Act::Fall => "fall",
                Act::PlayDead { .. } => "play_dead",
                Act::Snatch { .. } => "catch_fly",
                Act::Remind { .. } => "remind",
                Act::Kick { .. } => "kick",
                Act::Check { .. } => "check",
                Act::Tap { .. } => "tap",
                Act::Show { .. } => "show",
                Act::Cross { .. } => "cross",
                Act::Wander { .. } => "wander",
                Act::Carried => "carried",
                Act::Leave => "leave",
                Act::Done(_) => "done",
            },
        }
    }
    pub fn queued(&self) -> usize {
        self.queue.len()
    }
    pub fn is_calm(&self) -> bool {
        self.now.is_none() && self.effects.is_empty() && self.bubble.is_none() && self.body.vel.len() < 1.0 && self.body.abdomen_wiggle == 0.0 && self.fly.is_none() && self.ball.is_none()
            && self.cling <= 0.0 && !self.touched() && !self.web.as_ref().is_some_and(Web::moving)
    }

    /// Queues an act, folding it into the previous one when they are really one gesture.
    pub fn push(&mut self, act: Act) {
        // Weaving takes a while, so it counts as done once under way and gives way to anything new.
        if let Act::Done(id) = act {
            if matches!(self.now, Some(Act::Weave)) && self.queue.is_empty() {
                self.finished = self.finished.max(id);
                return;
            }
            if matches!(self.queue.back(), Some(Act::Weave)) {
                self.queue.insert(self.queue.len() - 1, act);
                return;
            }
        }
        if self.whim || matches!(self.now, Some(Act::Weave)) {
            self.abandon();
        }
        if !matches!(act, Act::Done(_) | Act::Say { .. } | Act::Sleep) {
            self.quiet = 0.0;
        }
        // Newer pointer positions replace older ones the spider has not reached yet.
        if matches!(self.queue.back(), Some(Act::Goto(_)))
            && matches!(act, Act::Goto(_) | Act::Click { .. } | Act::Drag { .. } | Act::Grip { .. })
        {
            self.queue.pop_back();
        }
        if let (Act::Goto(to) | Act::Click { at: to, .. }, Some(Act::Goto(going)), true) = (&act, &mut self.now, self.queue.is_empty()) {
            *going = *to;
            if matches!(act, Act::Goto(_)) {
                return;
            }
        }
        if let Act::Click { at, times, button } = &act {
            let recent = match self.queue.back_mut() {
                Some(a) => Some(a),
                None => self.now.as_mut(),
            };
            if let Some(Act::Click { at: a, times: n, button: b }) = recent {
                if a.dist(*at) < 6.0 && b == button {
                    *n += times;
                    return;
                }
            }
        }
        if let Act::Scroll { at, down } = &act {
            let place = |at: Option<V>| self.scrolled(at).map(|w| w.id);
            let earlier = self.queue.back().or(self.now.as_ref());
            let same_page = matches!(earlier, Some(Act::Scroll { at: before, .. }) if place(*before) == place(*at));
            let recent = match self.queue.back_mut() {
                Some(a) => Some(a),
                None => self.now.as_mut(),
            };
            if let Some(Act::Scroll { down: d, .. }) = recent {
                if d.signum() == down.signum() && same_page {
                    *d = (*d + down).clamp(-8.0, 8.0);
                    return;
                }
            }
        }
        self.queue.push_back(act);
        // Fell far behind: skip stale travel, but never lose a completion report.
        while self.queue.len() > 24 {
            match self.queue.iter().position(|a| !matches!(a, Act::Done(_))) {
                Some(i) => drop(self.queue.remove(i)),
                None => break,
            }
        }
    }

    /// Typing noticed right now: start drumming, or keep drumming a little longer.
    pub fn keep_typing(&mut self) {
        if let Some(waiting) = self.queue.back() {
            if !matches!(waiting, Act::Type { .. }) {
                self.push(Act::Type { at: None, text: String::new(), secs: 0.7 });
            }
        } else if let Some(Act::Type { secs, .. }) = &mut self.now {
            *secs = secs.max(self.clock + 0.55);
        } else {
            self.push(Act::Type { at: None, text: String::new(), secs: 0.7 });
        }
    }
    pub fn grip_moved(&mut self, to: V) {
        for a in self.now.iter_mut().chain(self.queue.iter_mut()) {
            if let Act::Grip { at, .. } = a {
                *at = to;
            }
        }
    }
    pub fn let_go(&mut self) {
        if matches!(self.now, Some(Act::Grip { .. })) && self.beats > 0 {
            self.finish();
        }
        // The drag was over before the spider got there: replay it instead.
        for a in self.now.iter_mut().chain(self.queue.iter_mut()) {
            if let Act::Grip { from, at } = *a {
                *a = Act::Drag { from, to: at };
            }
        }
    }
    pub fn stop(&mut self) {
        let done = self.queue.iter().filter_map(|a| if let Act::Done(n) = a { Some(*n) } else { None }).max();
        self.queue.clear();
        self.wits.wanted.clear();
        self.abandon();
        self.stop_pointing();
        self.end_job();
        self.agent = None;
        self.bubble = None;
        self.finished = self.finished.max(done.unwrap_or(0));
    }

    pub(crate) fn abandon(&mut self) {
        if matches!(self.now, Some(Act::CleanUp)) && self.beats > 0 {
            // Half rolled up is no web at all.
            self.web = None;
            self.ball = None;
        }
        self.now = None;
        self.whim = false;
        self.travel = None;
        self.helping = 0.0;
        self.silk = None;
        self.body.altitude = 0.0;
        self.body.crouch = 0.0;
        self.body.vel = V::default();
        self.body.stance = Stance::Ground;
        self.body.free_hands();
    }
    pub(crate) fn finish(&mut self) {
        self.now = None;
        self.whim = false;
        self.travel = None;
        self.body.free_hands();
    }
    pub(crate) fn begin(&mut self, act: Act) {
        self.wits.asked = false;
        self.clock = 0.0;
        self.beats = 0;
        self.travel = None;
        if let Act::Drop { to } = act {
            let top = v(to.x, self.work_area.min.y - 90.0 * self.body.s);
            self.body.pos = top;
            self.body.heading = std::f32::consts::FRAC_PI_2;
            self.body.abdomen = self.body.heading;
            self.body.vel = V::default();
            self.body.stance = Stance::Dangle;
            self.body.plant_all();
            self.silk = Some(top);
        }
        self.now = Some(act);
    }
    pub fn emit(&mut self, fx: Fx, life: f32) {
        if self.effects.len() < 40 {
            self.effects.push(Effect { fx, age: 0.0, life });
        }
    }

    /// Weaves `text` into a web for everyone to see. False if it is needed elsewhere.
    pub fn write(&mut self, text: String, secs: Option<f32>, speed: f32) -> bool {
        if self.alert.is_some() || self.job.is_some() {
            return false;
        }
        self.message = Some(text);
        self.message_secs = secs;
        self.message_speed = speed;
        self.push(Act::Weave);
        true
    }
    /// Whether the web that is up, or half up, carries words.
    pub(crate) fn has_message(&self) -> bool {
        self.message.is_some() || self.web.as_ref().is_some_and(|w| w.message.is_some() && !w.torn)
    }

    /// Takes the web down, whole or torn.
    pub fn drop_web(&mut self) {
        if matches!(self.now, Some(Act::Weave)) {
            self.abandon();
        }
        if let Some(web) = &mut self.web {
            web.release();
        }
    }

    /// Calls the person over to `target`, which needs something only they can give.
    pub fn point_at(&mut self, target: Rect, text: String) {
        if matches!(self.now, Some(Act::Weave)) || self.whim {
            self.abandon();
        }
        self.drop_web();
        self.bubble = None;
        self.alert = Some(Alert { target, text, anywhere: false, nudge: 0.0 });
    }
    pub fn stop_pointing(&mut self) {
        if self.alert.take().is_some() {
            self.drop_web();
            self.bubble = None;
        }
    }
    /// The person dealt with it.
    pub fn answered(&mut self) {
        if self.alert.is_none() {
            return;
        }
        self.stop_pointing();
        if self.now.is_none() || self.whim {
            self.bubble = Some(("Thanks!".into(), 1.6));
            let at = self.body.pos + v(0.0, -26.0) * self.body.s;
            self.emit(Fx::Heart { at }, 1.1);
            self.next_whim = 2.0;
            self.start_whim(Act::Hop);
        }
    }
    /// Whether the web that is up now was woven for the current alert.
    pub(crate) fn calling(&self) -> bool {
        self.web.as_ref().is_some_and(|w| w.around.is_some() && !w.torn)
    }

    /// Standing by the dialog, asking for attention; louder, with a web, if nobody is around.
    pub(crate) fn call_over(&mut self, dt: f32, senses: Senses) {
        let s = self.body.s;
        let Some(alert) = &mut self.alert else { return };
        let (target, text) = (alert.target, alert.text.clone());
        alert.nudge -= dt;
        let nudge = alert.nudge <= 0.0;
        self.mood = Mood::Idle;
        self.quiet = 0.0;
        let area = self.work_area;
        let perch = perch_beside(target.min, target.max, area.min, area.max, s);
        if self.body.pos.dist(perch) > 8.0 * s {
            return self.start_whim(Act::Perch { at: perch });
        }
        let middle = (target.min + target.max) * 0.5;
        self.body.turn_to((middle - self.body.pos).angle(), 9.0, dt);
        self.bubble = Some((text, 0.6));
        let nobody = self.call_after.is_some_and(|secs| senses.away > secs) && !senses.fullscreen;
        // Let an old web finish falling before starting over.
        if nobody && self.web.is_none() {
            return self.start_whim(Act::Weave);
        }
        if nobody && self.calling() && !self.web.as_ref().is_some_and(Web::woven) {
            return self.start_whim(Act::Weave);
        }
        if nudge {
            if let Some(alert) = &mut self.alert {
                alert.nudge = 4.5;
            }
            self.start_whim(Act::Wave);
        }
    }

    /// True when the web came apart just now.
    pub(crate) fn tend_web(&mut self, dt: f32, senses: Senses) -> bool {
        if let Some(ball) = &mut self.ball {
            let bounces = ball.bounces;
            if !ball.tick(dt) {
                self.ball = None;
            } else if ball.bounces > bounces && bounces < 3 {
                let at = ball.pos + v(0.0, ball.r);
                self.emit(Fx::Dust { at }, 0.4);
            }
        }
        if matches!(self.now, Some(Act::CleanUp)) && self.beats > 0 {
            return false; // The web is in good hands.
        }
        // Software may keep working under a web that is calling for a person.
        let calling = self.alert.is_some();
        let idle_for = if calling { senses.away } else { senses.untouched };
        let in_use = idle_for < 5.0;
        let for_job = (self.job.is_some() || self.has_message()) && !calling;
        if self.whim && matches!(self.now, Some(Act::Weave)) && ((idle_for < 1.0 && !for_job) || senses.fullscreen) {
            self.abandon();
        }
        let seated = self.now.is_none() && self.on_web();
        if self.web.as_ref().is_some_and(|w| w.of_its_own() && !w.torn && !self.screens().any(|r| r.contains(w.hub))) {
            // That screen was unplugged.
            self.drop_web();
        }
        let Some(web) = &mut self.web else { return false };
        let was_torn = web.torn;
        let seat = web.perch;
        if web.follow(&self.windows) && !web.woven() && !web.torn {
            // Its anchors moved before it was finished: start again some other time.
            web.release();
        }
        // Words are safe from the mouse until they can be read.
        let unfinished = web.message.is_some() && !web.woven();
        let cut = if (calling && senses.away > 2.0) || unfinished {
            web.forget_pointer();
            0
        } else {
            web.swipe(senses.pointer, dt)
        };
        web.tick(dt);
        let (gone, standing, ripped) = (web.gone(), web.threads_left() > 0, web.torn && !was_torn);
        let give = web.perch - seat;
        if seated && give.len() > 0.0 {
            self.shift(give);
            self.cling = 0.2;
        }
        if cut > 0 || ripped {
            self.quiet = 0.0;
        }
        if ripped {
            self.saw_web_tear(cut > 0 && senses.human);
            if matches!(self.now, Some(Act::Weave)) {
                self.abandon();
            }
            if self.now.is_none() || self.whim {
                self.quiet = 0.0;
                self.bubble = Some(("!".into(), 0.9));
                self.next_whim = 1.2;
                self.start_whim(Act::Hop);
            }
        }
        // Someone is back at work: whatever is left over should not stay in the way.
        self.web_in_the_way = if in_use { self.web_in_the_way + dt } else { 0.0 };
        let read = self.web.as_ref().is_some_and(|w| w.message.is_some() && w.intact());
        if let (true, Some(left)) = (read, &mut self.message_secs) {
            *left -= dt;
            if *left <= 0.0 {
                self.message_secs = None;
                self.drop_web();
            }
        }
        let wanted = (self.job.is_some() || self.has_message()) && !calling;
        if standing && ((self.web_in_the_way > WEB_WELCOME_SECS && !wanted) || senses.fullscreen) {
            self.drop_web();
        }
        if gone {
            self.web = None;
        }
        ripped
    }

    pub(crate) fn on_web(&self) -> bool {
        self.web.as_ref().is_some_and(|w| w.intact() && w.perch.dist(self.body.pos) < 16.0 * self.body.s)
    }
    pub fn stands_on(&self) -> Option<isize> {
        self.footing.map(|f| f.0)
    }

    /// Keeps its feet on whatever window it is standing on: holds on when that moves, drops when it goes.
    fn feel_ground(&mut self, dt: f32, senses: Senses) {
        let s = self.body.s;
        self.cling = (self.cling - dt).max(0.0);
        self.next_whoa -= dt;
        // Only while pottering about on foot; in the air, on silk or at work it has other things to hold.
        let on_foot = self.body.stance == Stance::Ground
            && !matches!(self.travel, Some(Travel::Leap { .. }))
            && match &self.now {
                None => true,
                Some(Act::Goto(_) | Act::Wave | Act::Hop | Act::Say { .. } | Act::Home | Act::Click { .. } | Act::Type { .. } | Act::Key { .. } | Act::Perch { .. } | Act::Scroll { .. } | Act::Wander { .. } | Act::Check { .. } | Act::Tap { .. } | Act::Show { .. } | Act::Cross { .. }) => true,
                _ => false,
            };
        if !on_foot || senses.fullscreen || self.on_web() {
            self.footing = None;
            self.settle_lean(V::default(), dt);
            return;
        }
        let mut pull = V::default();
        if let Some((id, was, stood)) = self.footing {
            match self.windows.iter().find(|w| w.id == id) {
                None => {
                    // Closed or minimised under its feet.
                    self.footing = None;
                    if stood > 0.6 && (self.now.is_none() || self.whim) && self.queue.is_empty() && self.alert.is_none() {
                        return self.start_whim(Act::Fall);
                    }
                }
                Some(w) if !w.solid() => self.footing = None,
                Some(w) => {
                    // Measured from the nearest corner, so it also keeps its place when the window is resized.
                    let (left, top) = (self.body.pos.x * 2.0 < was.min.x + was.max.x, self.body.pos.y * 2.0 < was.min.y + was.max.y);
                    let corner = |r: &Rect| v(if left { r.min.x } else { r.max.x }, if top { r.min.y } else { r.max.y });
                    let by = corner(&w.frame) - corner(&was);
                    self.footing = Some((id, w.frame, stood + dt));
                    if by.len() > 0.4 {
                        self.move_roost(by);
                        self.shift(by);
                        self.cling = 0.45;
                        pull = by * (1.0 / dt.max(1e-3));
                        if let Some(Act::Goto(to) | Act::Wander { to, .. }) = &mut self.now {
                            *to += by;
                        }
                        if pull.len() > 1500.0 * s && self.next_whoa <= 0.0 && self.bubble.is_none() {
                            self.next_whoa = 25.0;
                            self.bubble = Some(("Whoa!".into(), 1.1));
                        }
                    }
                }
            }
        }
        self.settle_lean(pull * -0.014, dt);
        if self.cling <= 0.0 {
            let under = top_at(&self.windows, self.body.pos, 14.0 * s).filter(Window::solid);
            match (under, self.footing) {
                (Some(w), Some(f)) if w.id == f.0 => {}
                (Some(w), _) => self.footing = Some((w.id, w.frame, 0.0)),
                (None, _) => self.footing = None,
            }
        }
    }
    /// The body swings behind while the feet hold.
    pub(crate) fn settle_lean(&mut self, toward: V, dt: f32) {
        let most = 7.5 * self.body.s;
        let goal = if toward.len() > most { toward * (most / toward.len()) } else { toward };
        let next = self.lean.lerp(goal, 1.0 - (-16.0 * dt).exp());
        self.body.pos += next - self.lean;
        self.lean = next;
    }

    pub(crate) fn weave(&mut self, dt: f32) {
        let s = self.body.s;
        if self.message.is_some() && self.web.is_some() && self.alert.is_none() {
            // Clear away whatever is there first.
            if let Some(web) = &mut self.web {
                web.release();
            }
            self.body.vel = V::default();
            return;
        }
        if !self.web.as_ref().is_some_and(|w| !w.torn) {
            let area = self.work_area;
            self.web = match (&self.alert, &self.job) {
                (Some(a), _) => Web::plan_around(a.target.min, a.target.max, area.min, area.max, s),
                (None, Some(_)) => Some(Web::plan_gauge(self.gauge_center(), s)),
                (None, None) if self.message.is_some() => self.message.take().and_then(|text| Web::plan_message(&text, area.min, area.max, s)).map(|mut w| {
                    w.speed = self.message_speed;
                    w
                }),
                (None, None) => {
                    let mut webs = self.web_ideas(&self.screens().collect::<Vec<_>>());
                    let any = (self.rng.unit() * webs.len() as f32) as usize;
                    Some(webs.swap_remove(any.min(webs.len() - 1)))
                }
            };
            if self.web.is_none() {
                // The dialog fills the screen, so a web could only cover it.
                if self.alert.is_some() {
                    self.call_after = None;
                }
                return self.finish();
            }
        }
        self.set_gauge();
        let Some(first) = self.web.as_ref().and_then(Web::next_stop) else {
            self.body.vel = V::default();
            return self.finish();
        };
        if self.beats == 0 {
            if self.travel_to(first, dt) {
                self.beats = 1;
            }
            return;
        }
        let was = self.body.pos;
        // Someone is waiting to read a message, so only the letters themselves are laid with care.
        let pace = match &self.web {
            Some(w) if w.message.is_some() => if w.writing() { WRITING_PACE } else { URGENT_PACE * 1.7 },
            _ if self.alert.is_some() || self.job.is_some() => URGENT_PACE,
            _ => WEAVING_PACE,
        };
        let mut stride = pace * self.web.as_ref().map_or(1.0, |w| w.speed) * s * dt;
        while let Some(stop) = self.web.as_ref().and_then(Web::next_stop) {
            let to = stop - self.body.pos;
            if to.len() > stride {
                self.body.turn_to(to.angle(), 11.0, dt);
                self.body.pos += to * (stride / to.len());
                break;
            }
            stride -= to.len();
            self.body.pos = stop;
            self.web.as_mut().unwrap().arrived();
        }
        self.body.vel = (self.body.pos - was) * (1.0 / dt.max(1e-3));
    }

    /// Where it was just put, on its web while there is one, beside a mouse it has caught, otherwise home.
    pub(crate) fn resting_place(&self) -> V {
        match &self.web {
            _ if self.staying > 0.0 => self.home(),
            Some(w) if w.intact() => w.perch,
            _ if self.hunt.content() => self.body.pos,
            _ => self.home(),
        }
    }

    /// Advances everything by `dt`.
    pub fn tick(&mut self, dt: f32, senses: Senses) {
        let pointer = senses.pointer;
        self.kicked = false;
        self.feel_ground(dt, senses);
        self.itch *= (-5.0 * dt).exp();
        self.staying = (self.staying - dt).max(0.0);
        if let Some(page) = &mut self.page {
            page.shown -= dt * 4.0;
            if page.shown <= 0.0 {
                self.page = None;
            }
        }
        self.notice(dt, senses);
        let broke = self.tend_web(dt, senses);
        self.watch_web(broke);
        self.tend_flies(dt, senses);
        self.show_health(dt);
        self.hunt.watch(pointer, self.body.s, dt);
        self.stalking = false;
        self.body.abdomen_wiggle = 0.0;
        self.clock += dt;
        for e in &mut self.effects {
            e.age += dt;
        }
        self.effects.retain(|e| e.age < e.life);
        if let Some((_, left)) = &mut self.bubble {
            *left -= dt;
            if *left <= 0.0 {
                self.bubble = None;
            }
        }
        if self.now.is_none() {
            if let Some(next) = self.queue.pop_front() {
                self.begin(next.clone());
                self.oblige(&next, senses);
            }
        }
        if let Some(act) = self.now.clone() {
            self.mood = if self.whim { Mood::Idle } else { Mood::Working };
            self.perform(act, dt, senses);
        } else {
            self.idle(dt, senses);
        }
        // Rise again once the hunt is off; leaps manage their own crouch.
        if !self.stalking && self.travel.is_none() {
            self.body.crouch *= (-9.0 * dt).exp();
        }
        let stealth = if self.stalking { 1.0 } else { 0.0 };
        self.body.stealth += (stealth - self.body.stealth) * (1.0 - (-10.0 * dt).exp());
        let mut rng = Rng::new(self.rng.range(1.0, 1e9) as u32);
        self.body.tick(dt, &mut rng);
        self.look(dt, pointer);
    }

    pub(crate) fn haste(&self) -> f32 {
        1.0 + 0.35 * (self.queue.iter().filter(|a| !matches!(a, Act::Done(_) | Act::Say { .. })).count().min(5)) as f32
    }

    /// Out in the open there is no window to stand on, so it works the page on the spot.
    fn scroll_here(&mut self, at: V, down: f32, dt: f32) {
        let s = self.body.s;
        if self.beats == 0 {
            if !self.approach(at, dt) {
                return;
            }
            self.last_touch = at;
            self.clock = 0.0;
            self.beats = 1;
        }
        let stroke = 0.2 / self.haste();
        let t = (self.clock / stroke).min(1.0);
        // Page moves opposite to the scroll direction, as if hauled by the spider's feet.
        let pull = -down.signum();
        for (leg, phase) in [(0usize, 0.0f32), (4, 0.5)] {
            let p = (t + phase).fract();
            let side = (self.body.hip(leg) - self.body.pos) * 0.6;
            self.body.legs[leg].hand = Some(at + side + v(0.0, pull * (p - 0.5) * 34.0 * s));
        }
        if self.clock >= stroke {
            self.clock = 0.0;
            self.emit(Fx::Chevron { at, down: down > 0.0 }, 0.5);
            self.beats += 1;
            if self.beats as f32 > down.abs().clamp(2.0, 8.0) {
                self.finish();
            }
        }
    }

    /// Gets the body to where its front feet reach `target`; true once in position and facing it.
    pub(crate) fn approach(&mut self, target: V, dt: f32) -> bool {
        let s = self.body.s;
        let reach = REACH * s;
        let to = target - self.body.pos;
        let dir = to.norm_or(V::from_angle(self.body.heading));
        let stand = target - dir * reach;
        let gap = stand.dist(self.body.pos);
        let haste = self.haste();
        if self.travel.is_none() {
            if to.len() > reach * 0.72 && gap < reach * 0.3 {
                self.body.vel = V::default();
                return self.body.turn_to(to.angle(), 14.0 * haste, dt);
            }
            self.travel = Some(if gap > LEAP_FROM * s { Travel::Crouch { t: 0.0 } } else { Travel::Run });
        }
        self.advance(stand, dir.angle(), haste, dt)
    }

    pub(crate) fn travel_to(&mut self, goal: V, dt: f32) -> bool {
        if self.travel.is_none() {
            if goal.dist(self.body.pos) < 3.0 * self.body.s {
                return true;
            }
            let far = goal.dist(self.body.pos) > LEAP_FROM * self.body.s;
            self.travel = Some(if far { Travel::Crouch { t: 0.0 } } else { Travel::Run });
        }
        let facing = (goal - self.body.pos).norm_or(V::from_angle(self.body.heading)).angle();
        self.advance(goal, facing, self.haste(), dt)
    }

    pub(crate) fn advance(&mut self, goal: V, facing: f32, haste: f32, dt: f32) -> bool {
        let s = self.body.s;
        match self.travel.as_mut().unwrap() {
            Travel::Run => {
                let ambling = self.whim && self.alert.is_none() && self.job.is_none() && !matches!(self.now, Some(Act::Wander { .. }));
                let pace = if ambling { 170.0 } else { 1000.0 * haste } * if self.health.tired { 0.45 } else { 1.0 };
                if self.body.run_to(goal, pace * s, dt) {
                    self.travel = None;
                    return self.body.turn_to(facing, 14.0, dt);
                }
            }
            Travel::Crouch { t } => {
                *t += dt * haste;
                let ready = *t > 0.13;
                self.body.crouch = (*t / 0.13).min(1.0);
                self.body.vel = V::default();
                if self.body.turn_to(facing, 24.0 * haste, dt) && ready {
                    let far = goal.dist(self.body.pos);
                    let secs = (0.24 + far / (6500.0 * s)).clamp(0.26, 0.55) / haste.sqrt();
                    self.travel = Some(Travel::Leap { from: self.body.pos, t: 0.0, secs });
                    self.body.stance = Stance::Air;
                }
            }
            Travel::Leap { from, t, secs } => {
                *t = (*t + dt / *secs).min(1.0);
                let (from, t) = (*from, *t);
                self.body.crouch = (1.0 - t * 5.0).max(0.0);
                self.body.pos = from.lerp(goal, t);
                self.body.altitude = 4.0 * t * (1.0 - t);
                if t >= 1.0 {
                    self.body.stance = Stance::Ground;
                    self.body.altitude = 0.0;
                    self.body.plant_all();
                    let at = self.body.pos;
                    self.emit(Fx::Dust { at }, 0.4);
                    self.travel = Some(Travel::Land { t: 0.0 });
                }
            }
            Travel::Land { t } => {
                *t += dt * haste;
                self.body.crouch = (1.0 - *t / 0.12).max(0.0);
                if *t > 0.12 {
                    self.travel = None;
                    return true;
                }
            }
        }
        false
    }

    /// Index of the front leg better placed to touch `target`.
    pub(crate) fn hand_for(&self, target: V) -> usize {
        let lean = turn_between(self.body.heading, (target - self.body.pos).angle());
        if lean >= 0.0 { 0 } else { 4 }
    }
    /// A raised-foot position short of `target`.
    pub(crate) fn wound_up(&self, leg: usize, target: V) -> V {
        let hip = self.body.hip(leg);
        hip.lerp(target, 0.62) + V::from_angle(self.body.heading).perp() * (crate::body::side(leg) * 7.0 * self.body.s)
    }

    pub(crate) fn perform(&mut self, act: Act, dt: f32, senses: Senses) {
        let pointer = senses.pointer;
        let s = self.body.s;
        match act {
            Act::Goto(at) => {
                if self.approach(at, dt) {
                    self.last_touch = at;
                    self.finish();
                }
            }
            Act::Click { at, times, button } => {
                if self.beats == 0 {
                    if !self.approach(at, dt) {
                        return;
                    }
                    self.clock = 0.0;
                    self.beats = 1;
                }
                self.last_touch = at;
                let tap = 0.17 / self.haste();
                let hand = self.hand_for(at);
                let down = self.clock > tap * 0.55;
                self.body.legs[hand].hand = Some(if down { at } else { self.wound_up(hand, at) });
                if self.clock > tap {
                    self.emit(Fx::Ripple { at, button }, 0.45);
                    self.clock = 0.0;
                    self.beats += 1;
                    if self.beats > times.min(4) {
                        self.finish();
                    }
                }
            }
            Act::Type { at, text, secs } => {
                let at = at.unwrap_or(self.last_touch);
                if self.beats == 0 {
                    if !self.approach(at, dt) {
                        // Travel time must not eat into the drumming.
                        if let Some(Act::Type { secs, .. }) = &mut self.now {
                            *secs += dt;
                        }
                        return;
                    }
                    self.last_touch = at;
                    self.beats = 1;
                }
                let beat = self.beats;
                let side_step = V::from_angle(self.body.heading).perp() * (9.0 * s);
                for (leg, sign) in [(0usize, 1.0f32), (4, -1.0)] {
                    let key = at + side_step * sign - V::from_angle(self.body.heading) * (5.0 * s);
                    let striking = (beat % 2 == 0) == (leg == 0);
                    self.body.legs[leg].hand = Some(if striking { key } else { self.wound_up(leg, key) });
                }
                if self.clock > secs {
                    self.finish();
                } else if (self.body.clock * 13.0) as u32 != ((self.body.clock - dt) * 13.0) as u32 {
                    self.beats += 1;
                    let label = text.chars().filter(|c| !c.is_whitespace()).nth(beat as usize - 1).map(String::from).unwrap_or_default();
                    let drift = v(self.rng.range(-34.0, 34.0), self.rng.range(-62.0, -40.0)) * s;
                    if if text.is_empty() { beat % 2 == 0 } else { !label.is_empty() } {
                        self.emit(Fx::Keycap { from: at, drift, label }, 0.65);
                    }
                }
            }
            Act::Key { at, label } => {
                let at = at.unwrap_or(self.last_touch);
                if self.beats == 0 {
                    if !self.approach(at, dt) {
                        return;
                    }
                    self.last_touch = at;
                    self.clock = 0.0;
                    self.beats = 1;
                }
                let down = self.clock > 0.13;
                for leg in [0, 4] {
                    let spot = at + (self.body.hip(leg) - self.body.pos) * 0.5;
                    self.body.legs[leg].hand = Some(if down { spot } else { self.wound_up(leg, spot) });
                }
                if down && self.beats == 1 {
                    self.beats = 2;
                    self.emit(Fx::Keycap { from: at, drift: v(0.0, -46.0) * s, label }, 1.0);
                }
                if self.clock > 0.34 {
                    self.finish();
                }
            }
            Act::Scroll { at, down } => match self.scrolled(at) {
                Some(window) => self.haul(window, at, down, dt),
                None => self.scroll_here(at.unwrap_or(self.last_touch), down, dt),
            },
            Act::Drag { from, to } => {
                if self.beats == 0 {
                    if !self.approach(from, dt) {
                        return;
                    }
                    self.beats = 1;
                    self.clock = 0.0;
                    self.emit(Fx::Ripple { at: from, button: Button::Left }, 0.4);
                }
                let secs = (0.3 + from.dist(to) / (900.0 * s)).min(1.4);
                let t = (self.clock / secs).min(1.0);
                let held = from.lerp(to, t * t * (3.0 - 2.0 * t));
                self.last_touch = held;
                self.hold_onto(held, dt);
                if t >= 1.0 {
                    self.emit(Fx::Ripple { at: to, button: Button::Left }, 0.4);
                    self.finish();
                }
            }
            Act::Grip { at, .. } => {
                if self.beats == 0 {
                    if !self.approach(at, dt) {
                        return;
                    }
                    self.beats = 1;
                }
                self.last_touch = at;
                self.hold_onto(at, dt);
                if self.clock > 60.0 {
                    self.finish();
                }
            }
            Act::Say { text, secs } => {
                self.bubble = (!text.is_empty()).then_some((text, secs));
                self.finish();
            }
            Act::Wave => {
                let up = self.body.world(v(50.0, 24.0 + (self.clock * 15.0).sin() * 13.0));
                self.body.legs[0].hand = Some(up);
                if self.clock > 1.3 {
                    self.finish();
                }
            }
            Act::Hop => {
                let t = (self.clock / 0.32).fract();
                self.body.altitude = 4.0 * t * (1.0 - t) * 0.45;
                if self.clock > 0.64 {
                    self.body.altitude = 0.0;
                    self.finish();
                }
            }
            Act::Drop { to } => {
                let left = to.y - self.body.pos.y;
                let speed = (left * 3.4).clamp(50.0 * s, 1100.0 * s);
                self.body.pos.x = to.x + (self.clock * 2.6).sin() * (left * 0.02).min(9.0 * s);
                self.body.pos.y += speed * dt;
                if left <= 2.0 {
                    self.body.pos = to;
                    self.body.stance = Stance::Ground;
                    self.silk = None;
                    self.finish();
                }
            }
            Act::Home => {
                if self.travel_to(self.resting_place(), dt) {
                    self.finish();
                }
            }
            Act::Weave => self.weave(dt),
            Act::Perch { at } => {
                if self.travel_to(at, dt) {
                    self.finish();
                }
            }
            Act::Pounce { at } => self.pounce(at, dt, pointer),
            Act::CleanUp => self.clean_up(dt),
            Act::Ride => self.ride_window(dt, senses),
            Act::Hang { window, along, length, secs } => self.hang(window, along, length, secs, dt),
            Act::Fall => self.fall(dt),
            Act::PlayDead { secs } => self.play_dead(secs, dt),
            Act::Snatch { at } => self.snatch(at, dt),
            Act::Remind { text, secs } => self.remind(text, secs, dt, senses),
            Act::Kick { target } => self.kick(target, dt),
            Act::Check { to, topic } => self.tell(to, topic, dt, pointer),
            Act::Tap { word, to } => self.tap_word(word, to, dt, pointer),
            Act::Show { thing, to } => self.show(thing, to, dt, pointer),
            Act::Cross { to, tries, warn } => self.cross(to, tries, warn, dt, pointer),
            Act::Wander { to, pace } => {
                if self.wander(to, pace, dt) {
                    self.finish();
                }
            }
            Act::Carried => self.dangle(dt),
            Act::Leave => {
                if self.climb_out(dt) {
                    self.departed = true;
                }
            }
            Act::Sleep => {
                self.mood = Mood::Asleep;
                self.quiet = 1e6;
                self.finish();
            }
            Act::Done(id) => {
                self.finished = self.finished.max(id);
                self.finish();
            }
        }
    }

    pub(crate) fn hold_onto(&mut self, held: V, dt: f32) {
        let s = self.body.s;
        let back = (self.body.pos - held).norm_or(v(0.0, 1.0));
        let next = held + back * (REACH * 0.92 * s);
        let blend = 1.0 - (-24.0 * dt).exp();
        let was = self.body.pos;
        self.body.pos = was.lerp(next, blend);
        self.body.vel = (self.body.pos - was) * (1.0 / dt.max(1e-3));
        self.body.turn_to((held - self.body.pos).angle(), 16.0, dt);
        for leg in [0, 4] {
            self.body.legs[leg].hand = Some(held + (self.body.hip(leg) - self.body.pos) * 0.35);
        }
    }

    pub(crate) fn idle(&mut self, dt: f32, senses: Senses) {
        let Senses { pointer, human, .. } = senses;
        let s = self.body.s;
        self.body.vel = self.body.vel * (-14.0 * dt).exp();
        self.quiet += dt;
        self.next_whim -= dt;
        if self.alert.is_some() {
            return self.call_over(dt, senses);
        }
        if self.cling > 0.0 {
            // Not the moment for anything else.
            self.body.vel = V::default();
            self.body.crouch += (1.0 - self.body.crouch) * (1.0 - (-20.0 * dt).exp());
            self.mood = Mood::Idle;
            self.quiet = 0.0;
            return;
        }
        if self.job.is_some() {
            return self.tend_job(dt, senses);
        }
        if self.agent.is_some() {
            return self.pace_about(dt);
        }
        // Interrupted in the middle of a word.
        if self.web.as_ref().is_some_and(|w| w.message.is_some() && !w.torn && !w.woven()) && !senses.fullscreen {
            return self.start_whim(Act::Weave);
        }
        let due = self.weave_after.is_some_and(|secs| senses.untouched > secs) && !senses.fullscreen;
        if due && !self.web.as_ref().is_some_and(Web::intact) && self.feels_like_weaving(senses) {
            self.mood = Mood::Idle;
            self.quiet = 0.0;
            return self.start_whim(Act::Weave);
        }
        if self.fly.is_some() && !senses.fullscreen {
            return self.hunt_fly(dt);
        }
        if self.wits.brain.is_some() && senses.fullscreen {
            return;
        }
        if self.wits.brain.is_some() && !self.alone(senses) {
            return self.think(dt, senses);
        }
        self.outing -= dt;
        let staying = self.staying > 0.0;
        if self.climbs && !staying && self.outing <= 0.0 && senses.ledge.is_some() && !senses.fullscreen && senses.away < 90.0 && !self.web.as_ref().is_some_and(Web::intact) {
            self.outing = self.rng.range(150.0, 330.0);
            self.quiet = 0.0;
            return self.start_whim(Act::Ride);
        }
        if self.hunt.on && human && !staying && !senses.fullscreen && self.stalk(pointer, dt) {
            return;
        }
        self.mood = if self.quiet > 150.0 { Mood::Asleep } else { Mood::Idle };
        if self.next_whim > 0.0 {
            return;
        }
        if self.mood == Mood::Asleep {
            self.next_whim = 1.6;
            let at = self.body.pos + v(20.0, -20.0) * s;
            return self.emit(Fx::Zzz { at }, 2.4);
        }
        self.next_whim = self.rng.range(4.0, 11.0);
        let home = self.resting_place();
        let on_web = self.web.as_ref().is_some_and(Web::intact);
        let settled = on_web || staying || self.hunt.content();
        let startled = self.web.as_ref().is_some_and(|w| w.torn);
        let leash = if on_web { 40.0 } else { 260.0 };
        if (self.quiet > 6.0 || startled) && self.body.pos.dist(home) > leash * s {
            return self.start_whim(Act::Home);
        }
        if self.quiet < 6.0 {
            self.next_whim = 6.0 - self.quiet + 0.1;
            return;
        }
        match (self.rng.unit() * 5.0) as u32 {
            0 => self.start_whim(Act::Wave),
            1 | 2 if !settled => {
                let wander = v(self.rng.range(-230.0, 40.0), self.rng.range(-90.0, 20.0)) * s;
                let spot = self.stroll(home, wander);
                self.start_whim(Act::Goto(spot));
            }
            3 if !settled => {
                let turn = self.rng.range(-1.2, 1.2);
                let glance = self.body.pos + V::from_angle(self.body.heading + turn) * (REACH * s);
                self.start_whim(Act::Goto(glance));
            }
            _ => {}
        }
    }
    /// One moment of the hunt; false when there is nothing to hunt.
    pub(crate) fn stalk(&mut self, prey: V, dt: f32) -> bool {
        let s = self.body.s;
        let to = prey - self.body.pos;
        let next = self.hunt.next_move(to.len() / s, dt);
        if next == Move::Content {
            return false;
        }
        self.stalking = true;
        self.mood = Mood::Idle;
        self.quiet = 0.0;
        self.next_whim = 5.0;
        let low = if next == Move::Wiggle { 1.0 } else { 0.65 };
        self.body.crouch += (low - self.body.crouch) * (1.0 - (-6.0 * dt).exp());
        match next {
            Move::Creep(speed) => {
                self.body.turn_to(to.angle(), 2.2, dt);
                let aim = turn_between(self.body.heading, to.angle()).cos().max(0.0);
                self.body.vel = V::from_angle(self.body.heading) * (speed * s * aim);
                self.body.pos += self.body.vel * dt;
            }
            Move::Freeze => self.body.vel = V::default(),
            Move::Wiggle => {
                self.body.vel = V::default();
                self.body.turn_to(to.angle(), 4.0, dt);
                self.body.abdomen_wiggle = (self.body.clock * 27.0).sin() * 0.17;
            }
            Move::Pounce => {
                self.stalking = false;
                self.start_whim(Act::Pounce { at: prey });
                self.travel = Some(Travel::Crouch { t: 0.0 });
            }
            Move::Content => {}
        }
        true
    }

    pub(crate) fn pounce(&mut self, at: V, dt: f32, pointer: V) {
        let s = self.body.s;
        if self.beats == 0 {
            let dir = (at - self.body.pos).norm_or(V::from_angle(self.body.heading));
            if self.travel.is_some() && !self.advance(at - dir * (REACH * s), dir.angle(), 1.0, dt) {
                return;
            }
            self.beats = 1;
            self.clock = 0.0;
            self.last_touch = at;
            if pointer.dist(at) < 45.0 * s {
                self.hunt.caught(pointer);
                self.beats = 2;
                self.emit(Fx::Ripple { at: pointer, button: Button::Left }, 0.45);
                let above = self.body.pos + v(0.0, -26.0) * s;
                self.emit(Fx::Heart { at: above }, 1.1);
            } else {
                self.hunt.missed();
                self.bubble = Some(("?".into(), 1.0));
            }
        }
        if self.beats == 2 && pointer.dist(self.body.pos) < REACH * 1.5 * s {
            for leg in [0, 4] {
                self.body.legs[leg].hand = Some(pointer + (self.body.hip(leg) - self.body.pos) * 0.4);
            }
        }
        if self.clock > 0.8 {
            self.finish();
        }
    }

    pub(crate) fn start_whim(&mut self, act: Act) {
        self.begin(act);
        self.whim = true;
    }

    pub(crate) fn look(&mut self, dt: f32, pointer: V) {
        let at = match (&self.now, self.whim) {
            (None, _) if self.fly.is_some() => self.fly.as_ref().map_or(pointer, |f| f.pos),
            (Some(Act::Weave), _) => self.web.as_ref().and_then(Web::next_stop).unwrap_or(pointer),
            (Some(Act::Tap { word, .. }), _) if self.beats < 5 => (word.min + word.max) * 0.5,
            (Some(Act::Show { thing, .. }), _) if self.beats < 4 => (thing.min + thing.max) * 0.5,
            (Some(_), false) => self.last_touch,
            _ => pointer,
        };
        let local = (at - self.body.pos).rot(-self.body.heading);
        let want = if self.mood == Mood::Asleep { V::default() } else { local.norm_or(v(1.0, 0.0)) * (local.len() / (120.0 * self.body.s)).min(1.0) };
        self.gaze = self.gaze.lerp(want, 1.0 - (-9.0 * dt).exp());
        self.blink -= dt;
        if self.blink < -0.13 {
            self.blink = self.rng.range(2.2, 6.0);
        }
        let shut = if self.mood == Mood::Asleep || self.blink < 0.0 { 1.0 } else { 0.0 };
        self.eyelids += (shut - self.eyelids) * (1.0 - (-32.0 * dt).exp());
    }
}

pub fn home_of(area: Rect, s: f32) -> V {
    v(area.max.x - 95.0 * s, area.max.y - 70.0 * s)
}
