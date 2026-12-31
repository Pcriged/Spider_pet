//! Making up its own mind: what it notices of the person and the screen, the deeds it can think
//! of, and how both are put to its brain. Nothing here knows what was typed or what a text says,
//! only where things are, what sort they are and how busy the person is.
use crate::body::Stance;
use crate::brain::{Brain, Input, MOVED, PETTED, SENT_AWAY, TREATED, WEB_SECS};
use crate::buttons::{Button, Buttons};
use crate::diary::{CHECK, CROSS, NAMES, NOTES, TAP, WARN, WEAVE};
use crate::mind::{Act, Fx, Mind, Mood, Rect, Senses};
use crate::scenery::{top_at, Window};
use crate::spelling::{Outcome, Proof, Proofs, Reply};
use crate::vec2::{v, V};
use crate::vitals::{Rounds, Topic, TOPICS};
use crate::web::Web;

/// What there is at a spot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Unknown,
    Desktop,
    /// Somewhere to type.
    Field,
    Text,
    /// Buttons, links, sliders: things to click.
    Button,
    /// Rows of files, messages, cells.
    List,
    Picture,
    /// Title bars, tabs, toolbars.
    Frame,
    /// The empty parts of a window.
    Blank,
}
const KINDS: usize = 9;

#[derive(Clone, Copy, Debug, Default)]
pub struct Sight {
    pub kind: Kind,
    /// It has the keyboard.
    pub focused: bool,
}

/// What the app can tell about the moment.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// Stands for the program in front; its name is not kept.
    pub app: u32,
    pub app_secs: f32,
    /// Where typed text goes.
    pub caret: Option<V>,
    /// The text box that has the keyboard.
    pub field: Option<Rect>,
    /// 0 to 24.
    pub hour: f32,
    pub weekend: bool,
    pub microphone: bool,
    pub camera: bool,
    /// The pointer is over something to type in or select.
    pub over_text: bool,
    pub dragging: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    Sneak,
    Stroll,
    Dash,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Stay,
    Go { to: V, pace: Pace },
    Wave,
    Hop,
    Stalk,
    Climb,
    /// Roll up a web of its own.
    CleanUp,
    /// Dangle from the title bar of this window; `to` is where that puts it.
    Hang { window: isize, along: f32, length: f32, to: V },
    /// Spin a web around `to`. Not one of the things it thinks of all the time, only when the PC has
    /// not been used for a while.
    Weave { to: V, plan: Plan },
    /// Go and tell how this is doing.
    Check { to: V, topic: Topic },
    /// Point out this misspelled word. Decided on the spot when there is one, like webs.
    Tap { to: V, word: Rect },
    /// Cross its front legs at the pointer: stop. `told` if that was somebody else's idea.
    Cross { to: V, told: bool },
    /// The same because of the button they are on, with something misspelled in what they wrote.
    Warn { to: V, button: u32 },
}
/// A web it might spin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plan {
    /// How much it would be over the text cursor, the pointer and the window in front.
    over: [f32; 3],
    /// Windows it would hang from.
    hosts: usize,
    radius: f32,
}
impl Deed {
    /// Which of `diary::NAMES` it is.
    fn number(&self) -> usize {
        match self {
            Deed::Stay => 0,
            Deed::Go { pace: Pace::Sneak, .. } => 1,
            Deed::Go { pace: Pace::Stroll, .. } => 2,
            Deed::Go { pace: Pace::Dash, .. } => 3,
            Deed::Wave => 4,
            Deed::Hop => 5,
            Deed::Stalk => 6,
            Deed::Climb => 7,
            Deed::CleanUp => 8,
            Deed::Hang { .. } => 9,
            Deed::Weave { .. } => WEAVE,
            Deed::Check { .. } => CHECK,
            Deed::Tap { .. } => TAP,
            Deed::Cross { .. } => CROSS,
            Deed::Warn { .. } => WARN,
        }
    }
    pub fn name(&self) -> &'static str {
        NAMES[self.number()]
    }
}

/// The last thing it decided, for the curious.
#[derive(Clone, Copy, Debug)]
pub struct Thought {
    pub deed: Deed,
    pub onto: Kind,
    /// How well it expects that to go down, and how well staying put would.
    pub hopes: f32,
    pub staying: f32,
    pub considered: usize,
}

/// Its web, as far as the person may care.
#[derive(Clone, Copy, Default)]
struct Cobweb {
    up: bool,
    torn: bool,
    over_caret: f32,
    over_pointer: f32,
    over_front: f32,
}

enum Musing {
    /// Content for this many seconds.
    Rest(f32),
    /// Waiting to hear what is at the spots it likes; the first is where it stands.
    Looking { deeds: Vec<Deed>, spots: Vec<V>, since: f32 },
    Hunting(f32),
}

/// A pointer going back and forth over the body.
#[derive(Default)]
struct Stroke {
    inside: bool,
    /// The hand came to the spider rather than the other way about.
    by_hand: bool,
    turn: V,
    way: V,
    turns: u32,
    secs: f32,
    rest: f32,
    /// Since the hand got here.
    here: f32,
}

pub struct Wits {
    /// None for a spider that only follows its habits.
    pub brain: Option<Box<Brain>>,
    pub scene: Scene,
    /// Out of sight, so nothing it does can be liked or disliked.
    pub hidden: bool,
    /// The screen it is on, less the taskbar. None means the main one.
    pub range: Option<Rect>,
    /// Spots it wants to know more about; whoever can look takes this and answers with `Mind::saw`.
    pub curious: Option<Vec<V>>,
    pub thought: Option<Thought>,
    sights: Option<Vec<Sight>>,
    here: Sight,
    musing: Musing,
    typing: f32,
    typed_lately: f32,
    since_key: f32,
    /// Since the first key of the present, or last, stretch of typing.
    since_first_key: f32,
    clicks: f32,
    clicked: Option<V>,
    scrolling: f32,
    pointer: Option<V>,
    pointer_speed: f32,
    was_typing: bool,
    since_startled: f32,
    since_petted: f32,
    since_counted: f32,
    since_moved: f32,
    since_sent_away: f32,
    since_trip: f32,
    /// Since the person came back from being away.
    since_back: f32,
    was_away: bool,
    /// Since the person tore a web. That is neither good nor bad in itself; what it means shows in
    /// what they do next.
    since_torn: f32,
    cobweb: Cobweb,
    /// How long the web it spun for itself has been up, 0 while it is not finished.
    web_up: Option<f32>,
    /// Seconds before it thinks about spinning one again.
    web_doubts: f32,
    pub(crate) rounds: Rounds,
    pub(crate) proofs: Proofs,
    pub(crate) buttons: Buttons,
    /// Seconds before it minds a button again.
    warn_doubts: f32,
    /// Seconds since it last told them to stop, and before it thinks about that again.
    since_cross: f32,
    cross_doubts: f32,
    /// How long they have been at the PC without a real break, as far as it has seen.
    at_it: f32,
    /// Tricks somebody asked for that are still in the queue, whether it is at one now, and how
    /// long since the last was asked for.
    pub(crate) wanted: Vec<Act>,
    pub(crate) asked: bool,
    since_asked: f32,
    /// Which head it follows, and for how much longer.
    head: usize,
    head_secs: f32,
    stroke: Stroke,
}
impl Wits {
    /// Typing or dragging something this very moment.
    pub(crate) fn hands_full(&self) -> bool {
        self.since_key < 0.5 || self.scene.dragging
    }
}
impl Default for Wits {
    fn default() -> Self {
        Wits {
            brain: None,
            scene: Scene::default(),
            hidden: false,
            range: None,
            curious: None,
            thought: None,
            sights: None,
            here: Sight::default(),
            musing: Musing::Rest(3.0),
            typing: 0.0,
            typed_lately: 0.0,
            since_key: 1e6,
            since_first_key: 1e6,
            clicks: 0.0,
            clicked: None,
            scrolling: 0.0,
            pointer: None,
            pointer_speed: 0.0,
            was_typing: false,
            since_startled: 9.0,
            since_petted: 1e6,
            since_counted: 1e6,
            since_moved: 1e6,
            since_sent_away: 1e6,
            since_trip: 0.0,
            since_back: 1e6,
            since_cross: 1e6,
            buttons: Buttons::default(),
            warn_doubts: 0.0,
            cross_doubts: CROSS_DOUBT_SECS[1],
            at_it: 0.0,
            was_away: false,
            since_torn: 1e6,
            cobweb: Cobweb::default(),
            web_up: None,
            web_doubts: 0.0,
            rounds: Rounds::default(),
            proofs: Proofs::default(),
            wanted: vec![],
            asked: false,
            since_asked: 1e6,
            head: 0,
            head_secs: 0.0,
            stroke: Stroke::default(),
        }
    }
}

impl Wits {
    /// Keys are coming one after the other.
    pub(crate) fn busy_writing(&self) -> bool {
        self.typing > 0.6
    }
}

const APPS: usize = 16;
const PLACES: usize = 24;
const APP_KINDS: usize = 16;
const WEBS: usize = 11;
const TITLES: usize = 7;
const WEB_APPS: usize = 8;
/// Screens besides the main one that it can tell apart.
const SCREENS: usize = 3;
const WEAVING: usize = 15 + WEB_APPS + SCREENS + 2;
const TELL_APPS: usize = 8;
const TELLING: usize = 1 + 2 * TOPICS.len() + 9 + TELL_APPS;
const TAP_APPS: usize = 8;
const TAPPING: usize = 15 + TAP_APPS;
const CROSS_APPS: usize = 8;
const CROSSING: usize = 15 + CROSS_APPS;
/// The first of those about spinning a web, on for that and off for everything else.
pub const WEB_INPUT: usize = 24 + APPS + 8 + KINDS + 9 + 17 + KINDS + 8 + PLACES + APP_KINDS + WEBS + TITLES + NOTES;
/// The same for telling how the PC is doing.
pub const TELL_INPUT: usize = WEB_INPUT + WEAVING;
/// And for pointing out a misspelled word.
pub const TAP_INPUT: usize = TELL_INPUT + TELLING;
/// And for telling them to stop.
pub const CROSS_INPUT: usize = TAP_INPUT + TAPPING;
/// And for telling them so at a button.
pub const WARN_INPUT: usize = CROSS_INPUT + CROSSING;
const WARN_APPS: usize = 8;
const BUTTONS: usize = 16;
/// Buttons in programs it can tell apart. With more of them some share a place.
pub const PAIRS: usize = 48;
const PAIR_INPUT: usize = WARN_INPUT + 8 + WARN_APPS + BUTTONS;
pub const INPUTS: usize = PAIR_INPUT + PAIRS;
/// Which button in which program this is about, if it is about one.
pub fn pair_of(x: &Input) -> Option<usize> {
    x[PAIR_INPUT..].iter().position(|x| *x != 0)
}
fn pair(app: u32, button: u32) -> usize {
    mix(app, button) as usize % PAIRS
}

/// Pointer distance, in body units, that counts as touching it.
const TOUCH: f32 = 34.0;
/// Seconds from liking or minding what it does to having a hand on it, at least and at most. What
/// it began since, perhaps because it saw the hand coming, is not what they mean.
const REACTION: [f32; 2] = [1.0, 3.0];
/// Seconds between pettings that count, so one long cuddle is one.
const COUNT_SECS: f32 = 20.0;
/// How many spots it has a closer look at before deciding.
const LOOKS: usize = 6;
const LOOK_SECS: f32 = 0.3;
/// Room for doubt: how far a second-best idea may be behind and still get its turn.
const WHIMSY: f32 = 0.02;
/// What getting up is worth to it, and what a trip across the screen adds. Without this it would
/// always be on its way somewhere, since of forty equally good ideas only one is to stay.
const EFFORT: [f32; 2] = [0.025, 0.015];
/// Seconds before it reconsiders spinning a web, when it would rather not.
const WEB_DOUBT_SECS: [f32; 2] = [40.0, 80.0];
/// The same for a misspelled word, and how long after a key it may still be welcome.
const WORD_DOUBT_SECS: [f32; 2] = [7.0, 15.0];
const WORD_SECS: [f32; 2] = [1.1, 45.0];
/// The same for telling them to stop, how long it leaves them alone once it has, and how long their hands
/// have to be off the keys, and may be off everything, for it to be worth it.
const CROSS_DOUBT_SECS: [f32; 2] = [40.0, 80.0];
const CROSS_AGAIN_SECS: f32 = 900.0;
/// That doubles every time it gets nothing for it, up to so many times.
const CROSS_PATIENCE: u32 = 4;
/// How much less it likes to right after it has, and seconds in which that goes down to a third. Said too
/// often it means nothing.
const CROSS_NAGGING: (f32, f32) = (0.3, 2400.0);
const CROSS_SECS: [f32; 2] = [4.0, 60.0];
/// What it expects of minding a button. It keeps trying some it knows nothing about, since there is no other
/// way to find out: between these, whatever it makes of others.
pub const WARN_SHY: f32 = -0.03;
const WARN_NEW: [f32; 2] = [-0.06, 0.0];
/// Seconds between two of them.
const WARN_AGAIN_SECS: f32 = 12.0;
/// Seconds off the PC that count as a break.
const BREAK_SECS: f32 = 180.0;
/// Even with no idea how it will be taken it does not come up to anyone's hand lightly.
pub const CROSS_SHY: f32 = -0.07;
/// Seconds without the person after which there is nobody to please.
const ALONE_SECS: f32 = 90.0;

/// Writes inputs one after the other.
struct Pen {
    x: Input,
    n: usize,
}
impl Pen {
    fn put(&mut self, value: f32) {
        self.x[self.n] = (value.clamp(-1.0, 1.0) * 127.0).round() as i8;
        self.n += 1;
    }
    fn yes(&mut self, on: bool) {
        self.put(on as u8 as f32);
    }
    fn one_of(&mut self, which: usize, of: usize) {
        (0..of).for_each(|i| self.yes(i == which));
    }
}
/// 0 at nothing, 1 at `full` or more, most sensitive near nothing.
fn log(value: f32, full: f32) -> f32 {
    (1.0 + value.max(0.0)).ln() / (1.0 + full).ln()
}
fn mix(a: u32, b: u32) -> u32 {
    let h = (a ^ b.wrapping_mul(0x9e37_79b9)).wrapping_mul(0x85eb_ca6b);
    h ^ h >> 15
}
/// Nearest distance from the line between `a` and `b` to `p`.
fn passes(a: V, b: V, p: V) -> f32 {
    let along = b - a;
    let t = ((p.x - a.x) * along.x + (p.y - a.y) * along.y) / (along.x * along.x + along.y * along.y).max(1.0);
    a.lerp(b, t.clamp(0.0, 1.0)).dist(p)
}
fn crosses(a: V, b: V, r: &Rect) -> bool {
    (0..=8).any(|i| r.contains(a.lerp(b, i as f32 / 8.0)))
}
fn grown(r: &Rect, by: f32) -> Rect {
    Rect { min: r.min - v(by, by), max: r.max + v(by, by) }
}

impl Mind {
    /// One key went down somewhere. Which one is neither known nor asked.
    pub fn person_typed(&mut self) {
        self.wits.typing = (self.wits.typing + 0.3).min(1.0);
        self.wits.typed_lately = 1.0;
        if self.wits.since_key > 2.0 {
            self.wits.since_first_key = 0.0;
        }
        self.wits.since_key = 0.0;
        self.wits.proofs.touched();
    }
    /// Whether somebody should look for misspelled words in what is being written, and answer with
    /// `looked_over`. That may be a page rather than a box, but there is a text cursor in either.
    pub fn wants_to_look_over(&mut self) -> bool {
        let writing = self.wits.brain.is_some() && (self.wits.scene.field.is_some() || self.wits.scene.caret.is_some());
        !self.wits.hidden && (writing || self.on_typo_request()) && self.wits.proofs.curious()
    }
    /// The person wants to know where something is misspelled. Unlike when it thinks of that by itself,
    /// it is not up to it whether, when or which.
    pub fn asked_for_typos(&mut self) {
        self.queue.retain(|a| !matches!(a, Act::Tap { .. }));
        if matches!(self.now, Some(Act::Tap { .. })) {
            self.abandon();
        }
        self.wits.proofs.ask();
    }
    /// That is not over yet, so it may look even if it is not to do so by itself.
    pub fn on_typo_request(&self) -> bool {
        self.wits.proofs.on_request() || self.now.iter().chain(&self.queue).any(|a| matches!(a, Act::Tap { .. }))
    }
    fn reply_about_typos(&mut self, pointer: V) {
        let Some(reply) = self.wits.proofs.reply() else { return };
        let text = match reply {
            Reply::Word(word) => {
                let to = self.beside_word(word, pointer);
                self.push(Act::Tap { word, to });
                return self.asked_for();
            }
            Reply::AllRight => {
                if self.now.is_none() || self.whim && !matches!(self.now, Some(Act::Hop)) {
                    self.abandon();
                    self.cheer();
                }
                return;
            }
            Reply::OutOfSight(1) => "There is one, further up or down".into(),
            Reply::OutOfSight(n) => format!("There are {n}, further up or down"),
            Reply::NoTelling => "I cannot see any squiggles here".into(),
        };
        self.push(Act::Say { text, secs: 3.0 });
    }
    /// Misspelled words in that box; None if there is no telling.
    pub fn typos_in_sight(&self) -> Option<usize> {
        self.wits.proofs.in_sight()
    }
    /// None if there is no telling.
    pub fn looked_over(&mut self, proof: Option<Proof>) {
        let how = self.wits.proofs.looked(proof);
        self.word_fared(how);
        let (how, unsure) = self.wits.buttons.looked(self.wits.proofs.page());
        self.warning_fared(how);
        if unsure {
            self.wits.proofs.once_more();
        }
    }
    fn word_fared(&mut self, how: Option<Outcome>) {
        let Some(how) = how else { return };
        if let Some(brain) = &mut self.wits.brain {
            brain.word_fared(how, &mut self.rng);
        }
        self.wits.proofs.doubts = if how == Outcome::Fixed { 0.0 } else { 8.0 };
        let free = self.now.is_none() || self.whim && matches!(self.now, Some(Act::Wander { .. } | Act::Tap { .. }));
        if how == Outcome::Fixed && self.wits.proofs.left_over() == 0 && free && self.body.stance == Stance::Ground && self.queue.is_empty() && self.alert.is_none() {
            self.abandon();
            self.cheer();
            self.wits.musing = Musing::Rest(3.0);
        }
    }
    /// Whether to point out a misspelled word, now that the person has paused, and which.
    fn feels_like_tapping(&mut self, senses: Senses) -> bool {
        let w = &self.wits;
        // Where it was put it stays, and in a call others may be looking on.
        if w.proofs.doubts > 0.0 || self.staying > 0.0 || w.since_key < WORD_SECS[0] || w.since_key > WORD_SECS[1] || w.scene.microphone || w.scene.camera || w.scene.dragging {
            return false;
        }
        let Some(word) = w.proofs.next(self.body.pos) else { return false };
        // There are too few of these to stay of one mind for long.
        self.wits.head = (self.rng.unit() * crate::brain::HEADS as f32) as usize;
        let to = self.beside_word(word, senses.pointer);
        let (deed, sight) = (Deed::Tap { to, word }, self.glance(to));
        let hopes = self.hope(&deed, sight, senses);
        // Against leaving it, which is worth nothing either way.
        if hopes + self.whim_of_the_moment() < self.whim_of_the_moment() {
            self.wits.proofs.doubts = self.rng.range(WORD_DOUBT_SECS[0], WORD_DOUBT_SECS[1]);
            return false;
        }
        let x = self.describe(&deed, sight, senses);
        self.wits.thought = Some(Thought { deed, onto: sight.kind, hopes, staying: 0.0, considered: 2 });
        if let Some(brain) = &mut self.wits.brain {
            brain.begin(x);
            brain.diary.begin(TAP, to);
            brain.points_out(&mut self.rng);
        }
        self.wits.proofs.set_out(word, false);
        self.wits.here = sight;
        self.wits.since_trip = 0.0;
        self.wits.musing = Musing::Rest(self.rng.range(1.5, 4.0));
        self.quiet = 0.0;
        self.start_whim(Act::Tap { word, to });
        true
    }
    /// Sometimes it thinks it is time they stopped. True if it is on its way to tell them.
    fn feels_like_crossing(&mut self, senses: Senses) -> bool {
        let w = &self.wits;
        let busy = w.since_key < CROSS_SECS[0] || w.scene.microphone || w.scene.camera || w.scene.dragging || senses.fullscreen;
        let stops = w.brain.as_ref().map(|b| b.stops).unwrap_or_default();
        let again = CROSS_AGAIN_SECS * 2f32.powi(stops.in_vain.min(CROSS_PATIENCE) as i32);
        if w.cross_doubts > 0.0 || w.since_cross < again || busy || self.staying > 0.0 || !senses.human || senses.untouched > CROSS_SECS[1] || self.over_buttons(self.body.pos) {
            return false;
        }
        let to = self.at_the_hand(senses.pointer);
        let (deed, sight) = (Deed::Cross { to, told: false }, self.glance(to));
        let effort = EFFORT[0] + EFFORT[1] * (to.dist(self.body.pos) / (1500.0 * self.body.s)).min(1.0);
        let mut hopes = self.hope(&deed, sight, senses);
        if stops.felt == 0 {
            // That they are nice to it otherwise says nothing about this.
            hopes = hopes.min(CROSS_SHY);
        }
        let nagging = CROSS_NAGGING.0 * (-self.wits.since_cross / CROSS_NAGGING.1).exp();
        // Against leaving them to it, which is worth nothing either way.
        if hopes - effort - nagging + self.whim_of_the_moment() < self.whim_of_the_moment() {
            self.wits.cross_doubts = self.rng.range(CROSS_DOUBT_SECS[0], CROSS_DOUBT_SECS[1]);
            return false;
        }
        let x = self.describe(&deed, sight, senses);
        self.wits.thought = Some(Thought { deed, onto: sight.kind, hopes, staying: 0.0, considered: 2 });
        if let Some(brain) = &mut self.wits.brain {
            brain.begin(x);
            brain.diary.begin(CROSS, to);
        }
        self.wits.here = sight;
        self.wits.since_trip = 0.0;
        self.wits.since_cross = 0.0;
        self.wits.musing = Musing::Rest(self.rng.range(2.0, 5.0));
        self.quiet = 0.0;
        self.start_whim(Act::Cross { to, tries: 0, warn: false });
        true
    }
    /// Whether somebody should tell what button the pointer is on, with `on_button`. Only while there is
    /// something misspelled, and once the pointer has come to rest.
    pub fn wants_to_know_button(&mut self, pointer: V) -> bool {
        let w = &mut self.wits;
        w.brain.is_some() && !w.hidden && w.proofs.left_over() > 0 && w.pointer_speed < 160.0 && !w.scene.dragging && w.buttons.curious(pointer)
    }
    pub fn on_button(&mut self, button: Option<Button>) {
        self.wits.buttons.is(button);
    }
    pub fn minds_button(&self) -> bool {
        self.wits.buttons.under.is_some()
    }
    /// They are on a button, with something misspelled in what they wrote. It decides at once, and once.
    fn mind_the_button(&mut self, senses: Senses) {
        let w = &self.wits;
        let Some(button) = w.buttons.under.filter(|_| !w.buttons.weighed) else { return };
        let idle = self.now.is_none() || self.whim && matches!(self.now, Some(Act::Wander { .. } | Act::Wave | Act::Hop | Act::Check { .. }));
        let free = idle && self.queue.is_empty() && self.body.stance == Stance::Ground && self.alert.is_none() && self.job.is_none() && self.agent.is_none() && self.fly.is_none();
        if !free || w.brain.is_none() || w.proofs.left_over() == 0 || w.warn_doubts > 0.0 || w.buttons.waiting() || w.hands_full() || w.scene.microphone || w.scene.camera || self.staying > 0.0 || !senses.human || senses.fullscreen || self.alone(senses) {
            return;
        }
        self.wits.buttons.weighed = true;
        self.wits.head = (self.rng.unit() * crate::brain::HEADS as f32) as usize;
        let to = self.at_the_hand(senses.pointer);
        let (deed, sight) = (Deed::Warn { to, button: button.number }, self.glance(to));
        let mut hopes = self.hope(&deed, sight, senses);
        if self.wits.brain.as_ref().is_some_and(|b| b.warnings.tried[pair(self.wits.scene.app, button.number)] == 0) {
            hopes = hopes.clamp(WARN_NEW[0], WARN_NEW[1]);
        }
        if hopes + self.whim_of_the_moment() < self.whim_of_the_moment() {
            return;
        }
        self.abandon();
        let x = self.describe(&deed, sight, senses);
        self.wits.thought = Some(Thought { deed, onto: sight.kind, hopes, staying: 0.0, considered: 2 });
        if let Some(brain) = &mut self.wits.brain {
            brain.begin(x);
            brain.diary.begin(WARN, to);
            brain.warns(&mut self.rng);
        }
        self.about_button(button, false);
        self.wits.here = sight;
        self.wits.since_trip = 0.0;
        self.wits.musing = Musing::Rest(self.rng.range(2.0, 5.0));
        self.quiet = 0.0;
        self.start_whim(Act::Cross { to, tries: 0, warn: true });
    }
    fn about_button(&mut self, button: Button, asked: bool) {
        let (total, length) = self.wits.proofs.extent();
        self.wits.buttons.set_out(button.frame, self.wits.scene.app, total, length, asked);
        self.wits.warn_doubts = WARN_AGAIN_SECS;
    }
    fn warning_fared(&mut self, how: Option<Outcome>) {
        let Some(how) = how else { return };
        if let Some(brain) = &mut self.wits.brain {
            brain.warning_fared(how, &mut self.rng);
        }
    }
    pub fn person_clicked(&mut self, at: V) {
        let how = self.wits.buttons.clicked(at);
        self.warning_fared(how);
        self.wits.clicks = (self.wits.clicks + 0.35).min(1.0);
        self.wits.clicked = Some(at);
        // Perhaps on a better spelling.
        self.wits.proofs.touched();
        if at.dist(self.body.pos) < 130.0 * self.body.s {
            self.startle();
        }
    }
    pub fn person_scrolled(&mut self) {
        self.wits.scrolling = 1.0;
        self.wits.proofs.touched();
    }
    pub fn person_switched(&mut self) {
        self.wits.scene.app_secs = 0.0;
        self.startle();
    }
    /// The person sent it off the screen, which hurts more than being moved.
    pub fn sent_away(&mut self) {
        self.wits.since_sent_away = 0.0;
        if let Some(brain) = &mut self.wits.brain {
            brain.tally.sent_away += 1;
            brain.diary.mark(self.body.pos, SENT_AWAY);
            brain.feel(SENT_AWAY);
        }
        self.close_the_day();
    }
    /// A fly for good behaviour, worth more than petting. Whoever orders one had to turn to a
    /// terminal and type first, so it is for what the spider was doing before that.
    pub fn treat(&mut self) {
        let w = &mut self.wits;
        let mut ago = if w.since_key < 3.0 { w.since_first_key } else { 0.0 };
        if (ago..ago + 5.0).contains(&w.scene.app_secs) && w.since_asked > w.scene.app_secs {
            ago = w.scene.app_secs;
        }
        if let Some(brain) = &mut w.brain {
            brain.tally.treated += 1;
            let ago = ago.min(brain.on_request().unwrap_or(15.0)).min(15.0);
            brain.diary.mark(brain.diary.place(ago).unwrap_or(self.body.pos), TREATED);
            brain.feel_hand(TREATED, ago);
        }
        self.hearts();
        if self.fly.is_none() {
            self.release_fly();
        }
    }
    /// What was just put in the queue is a trick somebody wants to see. If they like it, that is
    /// what they like, just as if it had thought of it by itself.
    pub fn asked_for(&mut self) {
        let Some(act) = self.queue.back().filter(|_| self.wits.brain.is_some()) else { return };
        if matches!(act, Act::Wave | Act::Hop | Act::Ride | Act::Hang { .. } | Act::CleanUp | Act::Weave | Act::Check { .. } | Act::Tap { .. } | Act::Cross { .. }) {
            self.wits.wanted.push(act.clone());
            self.wits.since_asked = 0.0;
            // Whatever is typed from now on is about what comes of this.
            self.wits.since_key = 1e6;
        }
    }
    /// It begins with something from the queue. If that was asked for, its brain should know.
    pub(crate) fn oblige(&mut self, act: &Act, senses: Senses) {
        if let Act::Tap { word, .. } = *act {
            self.wits.proofs.set_out(word, true);
        }
        let asked = self.wits.wanted.iter().position(|w| w == act).map(|i| self.wits.wanted.remove(i)).is_some();
        if self.queue.is_empty() {
            self.wits.wanted.clear();
        }
        let busy = self.alert.is_some() || self.job.is_some() || self.agent.is_some() || self.fly.is_some();
        if !asked || busy || self.alone(senses) || senses.fullscreen {
            return;
        }
        if matches!(act, Act::Weave) && self.message.is_none() && self.web.as_ref().is_none_or(|w| w.torn) {
            // Where it is, since whoever asked wants to see it.
            let here = self.screen_at(self.body.pos);
            self.web = self.web_ideas(&[here]).into_iter().next();
        }
        let deed = match *act {
            // Not one it was only told to carry on with.
            Act::Weave => match self.web.as_ref().filter(|w| w.of_its_own() && !w.begun()) {
                Some(w) => self.weaving(w, senses.pointer),
                None => return,
            },
            Act::Wave => Deed::Wave,
            Act::Hop => Deed::Hop,
            Act::Ride => Deed::Climb,
            Act::CleanUp if self.own_web() => Deed::CleanUp,
            Act::Check { to, topic } => Deed::Check { to, topic },
            Act::Tap { word, to } => Deed::Tap { to, word },
            Act::Cross { to, warn: true, .. } if self.wits.buttons.under.is_some() => Deed::Warn { to, button: self.wits.buttons.under.map_or(0, |b| b.number) },
            Act::Cross { to, .. } => Deed::Cross { to, told: true },
            Act::Hang { window, along, length, .. } => {
                let Some(w) = self.windows.iter().find(|w| w.id == window) else { return };
                Deed::Hang { window, along, length, to: self.knot(w, along) + v(0.0, length * self.body.s) }
            }
            _ => return,
        };
        self.wits.cobweb = self.look_at_web(senses.pointer);
        let to = self.bound_for(&deed);
        let sight = if to == self.body.pos { self.wits.here } else { self.glance(to) };
        let x = self.describe(&deed, sight, senses);
        if let Some(brain) = &mut self.wits.brain {
            brain.begin_asked(x);
            brain.diary.begin_asked(deed.number(), to);
            if deed.number() == WEAVE {
                brain.spins(&mut self.rng);
            } else if deed.number() == TAP {
                brain.points_out(&mut self.rng);
            } else if deed.number() == WARN {
                brain.warns(&mut self.rng);
            }
        }
        if let (Deed::Warn { .. }, Some(button)) = (deed, self.wits.buttons.under) {
            self.about_button(button, true);
        }
        if deed.number() == CROSS {
            self.wits.since_cross = 0.0;
        }
        self.wits.asked = true;
        // Once it is done it waits a moment to see how that went down.
        self.wits.musing = Musing::Rest(6.0);
    }
    fn hearts(&mut self) {
        for dx in [-16.0, 2.0, 18.0] {
            let at = self.body.pos + v(dx, -22.0 - dx.abs() * 0.4) * self.body.s;
            self.emit(Fx::Heart { at }, 1.1);
        }
    }
    /// Goes on with this brain. What the one before made of things is settled, and stays with that.
    pub fn change_mind(&mut self, brain: Brain) {
        self.close_the_day();
        let w = &mut self.wits;
        w.brain = Some(Box::new(brain));
        w.thought = None;
        w.musing = Musing::Rest(2.0);
        w.wanted.clear();
        (w.asked, w.head, w.stroke) = (false, 0, Stroke::default());
    }
    /// The brain as it is now, for keeping. This one carries on undisturbed.
    pub fn brain_to_keep(&mut self) -> Option<Brain> {
        self.wits.brain.as_ref().map(|b| b.settled(&mut self.rng))
    }
    pub fn close_the_day(&mut self) {
        self.web_ended(false);
        if let Some(brain) = &mut self.wits.brain {
            brain.close_the_day(&mut self.rng);
        }
    }
    pub(crate) fn taken_in_hand(&mut self) {
        self.wits.stroke = Stroke::default();
        if let Some(brain) = &mut self.wits.brain {
            brain.end();
        }
    }
    pub(crate) fn was_moved(&mut self, from: V) {
        self.wits.since_moved = 0.0;
        self.wits.here = Sight::default();
        self.wits.musing = Musing::Rest(4.0);
        if let Some(brain) = &mut self.wits.brain {
            brain.tally.moved += 1;
            brain.diary.mark(from, MOVED);
            // Time stood still for it while it was carried.
            brain.feel_hand(MOVED, REACTION[0]);
        }
    }

    pub fn typed_just_now(&self) -> bool {
        self.wits.typing > 0.05
    }
    /// Whoever can look at the screen answers what was asked in `Wits::curious`, in the same order.
    pub fn saw(&mut self, sights: Vec<Sight>) {
        self.wits.sights = Some(sights);
    }
    pub(crate) fn saw_web_tear(&mut self, by_hand: bool) {
        if by_hand {
            self.wits.since_torn = 0.0;
        }
        if matches!(self.wits.musing, Musing::Rest(_)) {
            self.wits.musing = Musing::Rest(0.0);
        }
    }
    /// A web it spun for itself, whole or not. Words, gauges and calls for attention are not its
    /// to take down.
    fn own_web(&self) -> bool {
        self.message.is_none() && self.job.is_none() && self.alert.is_none() && self.web.as_ref().is_some_and(|w| w.of_its_own() && w.threads_left() > 0)
    }
    /// Keeps track of how long a web of its own stays up. Runs every frame, `broke` when that was the
    /// end of it.
    pub(crate) fn watch_web(&mut self, broke: bool) {
        let up = self.web.as_ref().filter(|w| w.of_its_own() && !w.torn && !w.settled && !self.wits.hidden).map(|w| w.up);
        if up.is_none() {
            return self.web_ended(broke);
        }
        let lasts = |up: Option<f32>| up.is_some_and(|secs| secs >= WEB_SECS[1]);
        if !lasts(std::mem::replace(&mut self.wits.web_up, up)) && lasts(up) {
            if let Some(brain) = &mut self.wits.brain {
                brain.web_lasts(&mut self.rng);
            }
        }
    }
    /// The web it was keeping track of, if any, is no more, or no more its concern.
    fn web_ended(&mut self, broke: bool) {
        let Some(secs) = self.wits.web_up.take() else { return };
        if let Some(web) = &mut self.web {
            web.settled = true;
        }
        if let Some(brain) = &mut self.wits.brain {
            brain.web_ended(secs, broke, &mut self.rng);
        }
    }
    /// How much a web is over the text cursor, the pointer and the window in front, 0 to 1.
    fn lies_over(&self, web: &Web, pointer: V) -> [f32; 3] {
        let over = |p: Option<V>| p.map_or(0.0, |p| (1.3 - web.reach(p) / (100.0 * self.body.s)).clamp(0.0, 1.0));
        [over(self.wits.scene.caret), over(Some(pointer)), self.windows.iter().find(|w| !w.covered).map_or(0.0, |w| web.across(&w.frame))]
    }
    fn weaving(&self, web: &Web, pointer: V) -> Deed {
        Deed::Weave { to: web.hub, plan: Plan { over: self.lies_over(web, pointer), hosts: web.hosts(), radius: web.radius() } }
    }
    /// Every screen there is, the main one first.
    pub(crate) fn screens(&self) -> impl Iterator<Item = Rect> + '_ {
        [self.work_area].into_iter().chain(self.other_screens.iter().copied())
    }
    /// The screen a spot is on, or else the main one.
    pub(crate) fn screen_at(&self, at: V) -> Rect {
        self.screens().find(|r| r.contains(at)).unwrap_or(self.work_area)
    }
    /// A few webs it could spin on each of these screens, or one in a corner if there is no gap for any.
    pub(crate) fn web_ideas(&mut self, screens: &[Rect]) -> Vec<Web> {
        let s = self.body.s;
        let mut webs = vec![];
        for area in screens {
            webs.extend((0..4).filter_map(|_| Web::plan_between(*area, &self.windows, s, &mut self.rng)));
        }
        if webs.is_empty() {
            let area = screens.first().unwrap_or(&self.work_area);
            webs.push(Web::plan(area.min, area.max, s, &mut self.rng));
        }
        webs
    }
    /// Whether to spin a web now that the PC has been left alone for a while, and which. One that is
    /// half done it carries on with.
    pub(crate) fn feels_like_weaving(&mut self, senses: Senses) -> bool {
        if self.wits.brain.is_none() || self.wits.hidden || self.web.as_ref().is_some_and(|w| !w.torn) {
            return true;
        }
        if self.wits.web_doubts > 0.0 {
            return false;
        }
        // There are too few of these to stay of one mind for long.
        self.wits.head = (self.rng.unit() * crate::brain::HEADS as f32) as usize;
        let mut webs = self.web_ideas(&self.screens().collect::<Vec<_>>());
        let deeds: Vec<Deed> = webs.iter().map(|w| self.weaving(w, senses.pointer)).collect();
        let hopes: Vec<f32> = deeds.iter().map(|d| self.hope(d, Sight::default(), senses)).collect();
        let drawn: Vec<f32> = hopes.iter().map(|h| h + self.whim_of_the_moment()).collect();
        let i = (0..webs.len()).max_by(|&i, &j| drawn[i].total_cmp(&drawn[j])).unwrap_or(0);
        // The best of them against leaving it, which is worth nothing either way.
        if hopes[i] + self.whim_of_the_moment() < self.whim_of_the_moment() {
            self.wits.web_doubts = self.rng.range(WEB_DOUBT_SECS[0], WEB_DOUBT_SECS[1]);
            return false;
        }
        let (deed, to, hopes) = (deeds[i], webs[i].hub, hopes[i]);
        let sight = self.glance(to);
        let x = self.describe(&deed, sight, senses);
        self.wits.thought = Some(Thought { deed, onto: sight.kind, hopes, staying: 0.0, considered: deeds.len() + 1 });
        if let Some(brain) = &mut self.wits.brain {
            brain.begin(x);
            brain.diary.begin(WEAVE, to);
            brain.spins(&mut self.rng);
        }
        self.web = Some(webs.swap_remove(i));
        true
    }
    /// What makes it do the second-best thing now and then.
    fn whim_of_the_moment(&mut self) -> f32 {
        -(-self.rng.unit().max(1e-6).ln()).max(1e-6).ln() * WHIMSY
    }
    fn look_at_web(&self, pointer: V) -> Cobweb {
        let Some(web) = self.web.as_ref().filter(|w| w.threads_left() > 0) else { return Cobweb::default() };
        let [over_caret, over_pointer, over_front] = self.lies_over(web, pointer);
        Cobweb { up: true, torn: web.torn, over_caret, over_pointer, over_front }
    }
    /// Something happened that is worth another thought.
    fn startle(&mut self) {
        if self.wits.brain.is_none() || self.wits.since_startled < 1.2 || !(self.now.is_none() || self.whim && matches!(self.now, Some(Act::Wander { .. } | Act::Hang { .. }))) {
            return;
        }
        self.wits.since_startled = 0.0;
        if matches!(self.wits.musing, Musing::Rest(_)) {
            if self.silk.is_some() {
                // It cannot walk off in mid-air.
                self.stop_hanging();
            } else if self.now.is_some() {
                self.abandon();
            }
            self.wits.musing = Musing::Rest(0.0);
        }
    }

    /// Runs every frame, whatever else it is doing.
    pub(crate) fn notice(&mut self, dt: f32, senses: Senses) {
        let s = self.body.s;
        let fade = |x: &mut f32, half: f32| *x *= 0.5f32.powf(dt / half);
        let w = &mut self.wits;
        fade(&mut w.typing, 0.9);
        fade(&mut w.typed_lately, 12.0);
        fade(&mut w.clicks, 6.0);
        fade(&mut w.scrolling, 4.0);
        for t in [&mut w.since_key, &mut w.since_first_key, &mut w.since_startled, &mut w.since_petted, &mut w.since_counted, &mut w.since_moved, &mut w.since_sent_away, &mut w.since_trip, &mut w.since_back, &mut w.since_torn, &mut w.since_asked, &mut w.since_cross, &mut w.at_it, &mut w.scene.app_secs] {
            *t += dt;
        }
        w.web_doubts -= dt;
        w.cross_doubts -= dt;
        w.warn_doubts -= dt;
        if senses.away > BREAK_SECS {
            w.at_it = 0.0;
        }
        w.rounds.tick(dt);
        if senses.away > 60.0 {
            w.was_away = true;
        } else if senses.away < 1.0 && std::mem::take(&mut w.was_away) {
            w.since_back = 0.0;
        }
        let was = w.pointer.replace(senses.pointer).unwrap_or(senses.pointer);
        w.pointer_speed += (was.dist(senses.pointer) / (dt.max(1e-3) * s) - w.pointer_speed) * (1.0 - (-6.0 * dt).exp());
        let typing = w.typing > 0.45;
        let began = typing && !std::mem::replace(&mut w.was_typing, typing);
        let in_reach = |p: V| p.dist(self.body.pos) < 170.0 * s;
        let near_words = w.scene.caret.is_some_and(in_reach) || w.scene.field.is_some_and(|f| grown(&f, 45.0 * s).contains(self.body.pos));
        // After a trick on request that is the hand it has been waiting for.
        let expecting = w.brain.as_ref().is_some_and(|b| b.on_request().is_some());
        let rushed = !expecting && senses.human && w.pointer_speed > 500.0 && senses.pointer.dist(self.body.pos) < 100.0 * s;
        if self.feel_stroke(was, senses, dt) {
            self.petted();
        }
        let on_its_way = matches!(self.now, Some(Act::Tap { .. }));
        let how = self.wits.proofs.tick(dt, self.wits.scene.app, senses.untouched < 8.0, on_its_way);
        self.word_fared(how);
        self.reply_about_typos(senses.pointer);
        let how = self.wits.buttons.tick(dt, senses.pointer, self.wits.scene.app);
        self.warning_fared(how);
        self.mind_the_button(senses);
        if (began && near_words) || rushed {
            self.startle();
        }
        // Work, company of its own kind and an empty room are not its own choices.
        let own = (self.now.is_none() || self.whim || self.wits.asked) && self.alert.is_none() && self.job.is_none() && self.agent.is_none() && self.fly.is_none();
        let alone = self.alone(senses) || senses.fullscreen;
        let carried = self.carried();
        if let Some(brain) = self.wits.brain.as_mut().filter(|_| !carried) {
            if !own || alone {
                brain.end();
            }
            brain.tick(dt, &mut self.rng);
            brain.learn(&mut self.rng);
        }
    }

    /// Nobody there to please.
    pub(crate) fn alone(&self, senses: Senses) -> bool {
        senses.away > ALONE_SECS || self.wits.hidden
    }

    /// True when the pointer has gone back and forth over it often enough to be petting.
    fn feel_stroke(&mut self, was: V, senses: Senses, dt: f32) -> bool {
        let s = self.body.s;
        let at = senses.pointer;
        let k = &mut self.wits.stroke;
        k.rest -= dt;
        if !senses.human || self.wits.scene.dragging || matches!(self.now, Some(Act::Carried)) || at.dist(self.body.pos) > TOUCH * s {
            k.inside = false;
            return false;
        }
        if !k.inside {
            let hand = at.dist(was) > self.body.vel.len() * dt;
            *k = Stroke { inside: true, by_hand: hand, turn: at, rest: k.rest, ..Stroke::default() };
        }
        k.secs += dt;
        k.here += dt;
        if k.secs > 4.0 {
            // Too slow to be anything but a hand at rest; start counting again.
            (k.secs, k.turns) = (0.0, 0);
        }
        let step = at - k.turn;
        if step.len() > 7.0 * s {
            let way = step.norm_or(v(1.0, 0.0));
            if way.x * k.way.x + way.y * k.way.y < -0.2 {
                k.turns += 1;
            }
            k.way = way;
            k.turn = at;
        } else if step.x * k.way.x + step.y * k.way.y > 0.0 {
            k.turn = at;
        }
        if k.turns >= 2 && k.by_hand && k.rest <= 0.0 {
            (k.turns, k.secs, k.rest) = (0, 0.0, 1.5);
            return true;
        }
        false
    }
    fn petted(&mut self) {
        self.hearts();
        self.wits.since_petted = 0.0;
        if std::mem::replace(&mut self.wits.since_counted, 0.0) > COUNT_SECS {
            if let Some(brain) = &mut self.wits.brain {
                brain.tally.petted += 1;
                brain.diary.mark(self.body.pos, PETTED);
                brain.feel_hand(PETTED, (self.wits.stroke.here + 0.5).clamp(REACTION[0], REACTION[1]));
            }
        }
        self.quiet = self.quiet.min(20.0);
        if self.body.stance == Stance::Ground && self.queue.is_empty() && self.alert.is_none() && (self.now.is_none() || self.whim && matches!(self.now, Some(Act::Wander { .. }))) {
            self.abandon();
            self.mood = Mood::Idle;
            self.start_whim(Act::Hop);
            if self.wits.brain.is_some() {
                // Nobody walks off while being petted.
                self.wits.musing = Musing::Rest(5.0);
            }
        }
    }
    /// Whether being petted now would count, or only be more of the same.
    pub(crate) fn pet_counts(&self) -> bool {
        self.wits.since_counted > COUNT_SECS
    }
    /// Petted within the last frame, in a way that counts.
    pub(crate) fn just_petted(&self) -> bool {
        self.wits.since_petted == 0.0 && self.wits.since_counted == 0.0
    }
    /// Someone's pointer is on it, so it should not doze between frames.
    pub(crate) fn touched(&self) -> bool {
        self.wits.stroke.inside
    }

    /// Its own life, one frame at a time; the brain's side of `idle`.
    pub(crate) fn think(&mut self, dt: f32, senses: Senses) {
        self.mood = if self.quiet > 150.0 { Mood::Asleep } else { Mood::Idle };
        if self.mood == Mood::Asleep && self.next_whim <= 0.0 {
            self.next_whim = 1.6;
            let at = self.body.pos + v(20.0, -20.0) * self.body.s;
            self.emit(Fx::Zzz { at }, 2.4);
        }
        self.wits.head_secs -= dt;
        if self.wits.head_secs <= 0.0 {
            self.wits.head = (self.rng.unit() * crate::brain::HEADS as f32) as usize;
            self.wits.head_secs = self.rng.range(120.0, 400.0);
        }
        if !matches!(self.wits.musing, Musing::Looking { .. }) && self.feels_like_tapping(senses) {
            return;
        }
        let in_the_way = self.staying <= 0.0 && self.over_buttons(self.body.pos);
        match &mut self.wits.musing {
            Musing::Rest(left) => {
                // Nobody should have to wait to close a window.
                *left = if in_the_way { left.min(0.2) } else { *left } - dt;
                if *left <= 0.0 {
                    self.consider(senses);
                }
            }
            Musing::Looking { since, .. } => {
                *since += dt;
                if *since > LOOK_SECS || self.wits.sights.is_some() {
                    self.decide(senses);
                }
            }
            Musing::Hunting(left) => {
                *left -= dt;
                if *left <= 0.0 || !senses.human || !self.stalk(senses.pointer, dt) {
                    self.wits.musing = Musing::Rest(self.rng.range(2.0, 5.0));
                }
            }
        }
    }

    /// Thinks of things to do, and asks what is at the most tempting spots.
    fn consider(&mut self, senses: Senses) {
        if self.feels_like_crossing(senses) {
            return;
        }
        self.wits.cobweb = self.look_at_web(senses.pointer);
        let mut deeds = vec![Deed::Stay, Deed::Wave, Deed::Hop];
        deeds.extend(self.something_to_tell(senses));
        if self.staying <= 0.0 {
            if self.own_web() {
                deeds.push(Deed::CleanUp);
            }
            if self.hunt.on && senses.human && !self.hunt.content() {
                deeds.push(Deed::Stalk);
            }
            if self.climbs && senses.ledge.is_some() {
                deeds.push(Deed::Climb);
            }
            deeds.extend(self.places_to_hang());
            let mut paces = &[Pace::Sneak, Pace::Stroll, Pace::Dash][..];
            if self.over_buttons(self.body.pos) {
                // Off, and no dawdling.
                deeds.clear();
                paces = &paces[1..];
            }
            for to in self.ideas(senses.pointer) {
                deeds.extend(paces.iter().map(|&pace| Deed::Go { to, pace }));
            }
        }
        let mut ranked: Vec<(f32, V)> = deeds
            .iter()
            .filter_map(|d| if let Deed::Go { to, .. } = d { Some((self.hope(d, self.glance(*to), senses), *to)) } else { None })
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut spots = vec![self.body.pos];
        for (_, at) in ranked {
            if spots.len() <= LOOKS && !spots.contains(&at) {
                spots.push(at);
            }
        }
        deeds.retain(|d| if let Deed::Go { to, .. } = d { spots.contains(to) } else { true });
        self.wits.sights = None;
        self.wits.curious = Some(spots.clone());
        self.wits.musing = Musing::Looking { deeds, spots, since: 0.0 };
    }
    /// The most welcome of the things it could tell about the PC, if there is any. One only, or it would
    /// be doing little else.
    fn something_to_tell(&mut self, senses: Senses) -> Option<Deed> {
        // Not during a call, when others may be looking on.
        let topics = self.vitals.filter(|_| !self.wits.scene.microphone && !self.wits.scene.camera).map_or(vec![], |v| self.wits.rounds.worth_telling(&v));
        let to = self.beside(senses.pointer);
        let drawn: Vec<f32> = topics.iter().map(|t| self.hope_to_tell(*t, to, senses)).collect::<Vec<_>>().into_iter().map(|h| h + self.whim_of_the_moment()).collect();
        let best = (0..topics.len()).max_by(|&i, &j| drawn[i].total_cmp(&drawn[j]))?;
        Some(Deed::Check { to, topic: topics[best] })
    }
    pub(crate) fn hope_to_tell(&self, topic: Topic, to: V, senses: Senses) -> f32 {
        self.hope(&Deed::Check { to, topic }, self.glance(to), senses)
    }
    /// One spot on each title bar where there is room below it.
    fn places_to_hang(&mut self) -> Vec<Deed> {
        let s = self.body.s;
        let mut found = vec![];
        for (w, from, to) in self.title_bars() {
            let (along, length) = (self.rng.range(from, to) - w.frame.min.x, self.rng.range(55.0, 100.0));
            let to = self.knot(&w, along) + v(0.0, length * s);
            if to.y + 30.0 * s < w.frame.max.y.min(self.work_area.max.y) {
                found.push(Deed::Hang { window: w.id, along, length, to });
            }
        }
        found
    }
    /// Places it might go.
    fn ideas(&mut self, pointer: V) -> Vec<V> {
        let s = self.body.s;
        let range = self.wits.range.unwrap_or(self.work_area);
        let here = self.body.pos;
        let mut spots = vec![self.home()];
        for _ in 0..3 {
            spots.push(v(self.rng.range(range.min.x, range.max.x), self.rng.range(range.min.y, range.max.y)));
        }
        for (w, from, to) in self.title_bars() {
            spots.push(v(self.rng.range(from, to), w.frame.min.y));
        }
        let round = self.rng.range(0.0, std::f32::consts::TAU);
        spots.push(pointer + V::from_angle(round) * (self.rng.range(90.0, 210.0) * s));
        // Out of the way of whatever the person is at.
        let busy_at = if self.wits.typing > 0.2 { self.wits.scene.caret } else { None }.unwrap_or(pointer);
        let away = (here - busy_at).norm_or(v(0.0, 1.0));
        for turn in [-0.9, 0.0, 0.9] {
            spots.push(here + away.rot(turn) * (self.rng.range(100.0, 280.0) * s));
        }
        if let Some(f) = self.wits.scene.field {
            let x = self.rng.range(f.min.x, f.max.x);
            spots.push(v(x, if self.rng.unit() < 0.5 { f.min.y - 45.0 * s } else { f.max.y + 45.0 * s }));
        }
        let side = if self.rng.unit() < 0.5 { range.min.x } else { range.max.x };
        spots.push(v(side, here.y));
        spots.push(v(side, if self.rng.unit() < 0.5 { range.min.y } else { range.max.y }));
        spots.iter().map(|p| self.off_buttons(range.clamp(*p, 40.0 * s))).collect()
    }
    /// What can be told about a spot without looking closely.
    fn glance(&self, at: V) -> Sight {
        let kind = match top_at(&self.windows, at, 0.0) {
            None => Kind::Desktop,
            Some(w) if at.y < w.frame.min.y + 30.0 * self.body.s => Kind::Frame,
            Some(_) if self.wits.scene.field.is_some_and(|f| f.contains(at)) => Kind::Field,
            Some(_) => Kind::Unknown,
        };
        Sight { kind, focused: kind == Kind::Field }
    }

    /// Settles on something, now that it knows what is there or has waited long enough.
    fn decide(&mut self, senses: Senses) {
        let Musing::Looking { deeds, spots, .. } = std::mem::replace(&mut self.wits.musing, Musing::Rest(1.0)) else { return };
        let mut sights: Vec<Sight> = spots.iter().map(|p| self.glance(*p)).collect();
        for (sight, seen) in sights.iter_mut().zip(self.wits.sights.take().unwrap_or_default()) {
            if seen.kind != Kind::Unknown {
                *sight = seen;
            }
        }
        self.wits.here = sights[0];
        let hung: Vec<(V, Sight)> = deeds.iter().filter_map(|d| if let Deed::Hang { to, .. } = d { Some((*to, self.glance(*to))) } else { None }).collect();
        let at_web = self.web.as_ref().map_or(sights[0], |w| self.glance(w.hub));
        let beside = deeds.iter().find_map(|d| if let Deed::Check { to, .. } = d { Some(*to) } else { None }).filter(|to| *to != self.body.pos).map_or(sights[0], |to| self.glance(to));
        let at = |d: &Deed| match d {
            Deed::Go { to, .. } => spots.iter().position(|p| p == to).map_or(Sight::default(), |i| sights[i]),
            Deed::CleanUp => at_web,
            Deed::Check { .. } => beside,
            Deed::Hang { to, .. } => hung.iter().find(|h| h.0 == *to).map_or(Sight::default(), |h| h.1),
            _ => sights[0],
        };
        let hopes: Vec<f32> = deeds.iter().map(|d| self.hope(d, at(d), senses)).collect();
        // What staying would be like is worth knowing even when that is not on the table.
        let staying = self.hope(&Deed::Stay, sights[0], senses);
        let mut best = (f32::MIN, 0);
        for (i, hope) in hopes.iter().enumerate() {
            let whim = self.whim_of_the_moment();
            let effort = match deeds[i] {
                Deed::Stay => 0.0,
                Deed::Go { to, .. } | Deed::Hang { to, .. } | Deed::Check { to, .. } => EFFORT[0] + EFFORT[1] * (to.dist(self.body.pos) / (1500.0 * self.body.s)).min(1.0),
                _ => EFFORT[0],
            };
            if hope + whim - effort > best.0 {
                best = (hope + whim - effort, i);
            }
        }
        let deed = deeds[best.1];
        let (x, to) = (self.describe(&deed, at(&deed), senses), self.bound_for(&deed));
        self.wits.thought = Some(Thought { deed, onto: at(&deed).kind, hopes: hopes[best.1], staying, considered: deeds.len() });
        if let Some(brain) = &mut self.wits.brain {
            brain.begin(x);
            brain.diary.begin(deed.number(), to);
        }
        if deed != Deed::Stay {
            self.quiet = 0.0;
        }
        let rest = match deed {
            Deed::Stay => self.rng.range(5.0, 11.0),
            Deed::Go { .. } => self.rng.range(3.0, 8.0),
            _ => self.rng.range(3.0, 6.0),
        };
        self.wits.musing = Musing::Rest(rest);
        match deed {
            Deed::Stay => {}
            Deed::Go { to, pace } => {
                self.wits.here = at(&deed);
                self.wits.since_trip = 0.0;
                self.start_whim(Act::Wander { to, pace });
            }
            Deed::Wave => self.start_whim(Act::Wave),
            Deed::Hop => self.start_whim(Act::Hop),
            Deed::Stalk => self.wits.musing = Musing::Hunting(self.rng.range(8.0, 18.0)),
            Deed::Climb => {
                self.wits.since_trip = 0.0;
                self.start_whim(Act::Ride);
            }
            // Someone may have asked for words while it was thinking.
            Deed::CleanUp if self.own_web() => self.start_whim(Act::CleanUp),
            Deed::CleanUp => {}
            Deed::Check { to, topic } => self.start_whim(Act::Check { to, topic }),
            // Decided elsewhere.
            Deed::Weave { .. } | Deed::Tap { .. } | Deed::Cross { .. } | Deed::Warn { .. } => {}
            Deed::Hang { window, along, length, .. } => {
                self.wits.since_trip = 0.0;
                let secs = self.rng.range(6.0, 11.0);
                self.start_whim(Act::Hang { window, along, length, secs });
            }
        }
    }

    fn hope(&self, deed: &Deed, sight: Sight, senses: Senses) -> f32 {
        self.wits.brain.as_ref().map_or(0.0, |b| b.guess(self.wits.head, &self.describe(deed, sight, senses)))
    }
    /// Where a deed would put it.
    fn bound_for(&self, deed: &Deed) -> V {
        match deed {
            Deed::Go { to, .. } | Deed::Hang { to, .. } | Deed::Weave { to, .. } | Deed::Check { to, .. } | Deed::Tap { to, .. } | Deed::Cross { to, .. } | Deed::Warn { to, .. } => *to,
            Deed::CleanUp => self.web.as_ref().map_or(self.body.pos, |w| w.hub),
            _ => self.body.pos,
        }
    }
    /// The moment and a deed as numbers. New ones go at the end and need new instincts; changing
    /// what any of them means needs a new `brain::LAYOUT` too.
    fn describe(&self, deed: &Deed, sight: Sight, senses: Senses) -> Input {
        if let Deed::Weave { to, plan } = deed {
            return self.describe_web(*to, plan, senses);
        }
        if let Deed::Tap { to, word } = deed {
            return self.describe_tap(*to, word, senses);
        }
        if let Deed::Warn { button, .. } = deed {
            return self.describe_warning(*button);
        }
        if let Deed::Cross { told, .. } = deed {
            return self.describe_cross(*told, senses);
        }
        let (s, w, scene) = (self.body.s, &self.wits, &self.wits.scene);
        let (here, pointer) = (self.body.pos, senses.pointer);
        let to = self.bound_for(deed);
        let range = w.range.unwrap_or(self.work_area);
        // 1 when the body would hide it, and a longer reach for being close to it.
        let covers = |p: Option<V>, at: V| p.map_or(0.0, |p| (1.6 - p.dist(at) / (45.0 * s)).clamp(0.0, 1.0));
        let near = |p: Option<V>, at: V| p.map_or(0.0, |p| (-p.dist(at) / (240.0 * s)).exp());
        let front = self.windows.iter().find(|w| !w.covered);
        let in_front = |at: V| front.is_some_and(|w: &Window| w.frame.contains(at));
        let on_field = |at: V| scene.field.is_some_and(|f| grown(&f, 28.0 * s).contains(at));
        let hand = Some(pointer);
        let pace = if let Deed::Go { pace, .. } = deed { Some(*pace) } else { None };
        let busy_hand = log(w.pointer_speed, 1500.0);

        let mut p = Pen { x: [0; INPUTS], n: 0 };
        // The moment: 24.
        p.put(w.typing);
        p.put(w.typed_lately);
        p.put(busy_hand);
        p.put(w.clicks);
        p.put(w.scrolling);
        p.yes(scene.dragging);
        p.put(log(senses.away, ALONE_SECS));
        p.put(log(senses.untouched, ALONE_SECS));
        p.put((-scene.app_secs / 8.0).exp());
        p.put(log(scene.app_secs, 3600.0));
        let turn = scene.hour / 24.0 * std::f32::consts::TAU;
        p.put(turn.sin());
        p.put(turn.cos());
        p.yes(scene.weekend);
        p.yes(scene.microphone);
        p.yes(scene.camera);
        p.yes(scene.over_text);
        p.yes(front.is_some_and(|w| w.filled));
        p.yes(self.health.tired);
        p.yes(self.health.hot);
        p.put((-w.since_petted / 300.0).exp());
        p.put((-w.since_moved / 300.0).exp());
        p.put((-w.since_sent_away / 3600.0).exp());
        p.put(log(w.since_trip, 600.0));
        p.yes(scene.field.is_some());
        p.one_of(mix(scene.app, 1) as usize % APPS, APPS);
        // Where it is: 8 and the kind.
        p.yes(on_field(here));
        p.put(covers(scene.caret, here));
        p.put(near(scene.caret, here));
        p.put(covers(hand, here));
        p.put(near(hand, here));
        p.yes(in_front(here));
        p.put(covers(w.clicked, here));
        p.yes(w.here.focused);
        p.one_of(w.here.kind as usize, KINDS);
        // The deed: 9.
        for on in [*deed == Deed::Stay, pace.is_some(), *deed == Deed::Wave, *deed == Deed::Hop, *deed == Deed::Stalk, *deed == Deed::Climb, pace == Some(Pace::Sneak), pace == Some(Pace::Stroll), pace == Some(Pace::Dash)] {
            p.yes(on);
        }
        // Where it would be: 17 and the kind.
        let (width, height) = (range.max.x - range.min.x, range.max.y - range.min.y);
        let place = v((to.x - range.min.x) / width.max(1.0), (to.y - range.min.y) / height.max(1.0));
        let (side, end) = ((to.x - range.min.x).min(range.max.x - to.x), (to.y - range.min.y).min(range.max.y - to.y));
        let brim = |d: f32| (1.0 - d / (140.0 * s)).clamp(0.0, 1.0);
        p.yes(on_field(to));
        p.put(covers(scene.caret, to));
        p.put(near(scene.caret, to));
        p.put(covers(hand, to));
        p.put(near(hand, to));
        p.yes(in_front(to));
        p.yes(self.windows.iter().any(|w| w.solid() && (to.y - w.frame.min.y).abs() < 12.0 * s && to.x > w.frame.min.x && to.x < w.frame.max.x));
        p.put(place.x * 2.0 - 1.0);
        p.put(place.y * 2.0 - 1.0);
        p.put(brim(side.min(end)));
        p.put(brim(side) * brim(end));
        p.put(near(Some(self.home()), to));
        p.put(covers(w.clicked, to));
        p.put(log(here.dist(to) / s, 1500.0));
        p.yes(pace.is_some() && scene.field.is_some_and(|f| crosses(here, to, &f)));
        p.put(covers(scene.caret.filter(|_| pace.is_some()), scene.caret.map_or(to, |c| c + v(passes(here, to, c), 0.0))));
        p.put(covers(hand.filter(|_| pace.is_some()), pointer + v(passes(here, to, pointer), 0.0)));
        p.one_of(sight.kind as usize, KINDS);
        // Things that matter together: 8.
        let words = |at: V| if on_field(at) { 1.0 } else { covers(scene.caret, at) };
        p.put(w.typing * words(to));
        p.put(w.typing * covers(scene.caret, to));
        p.put(busy_hand * covers(hand, to));
        p.put(w.clicks * in_front(to) as u8 as f32);
        p.put(w.typing * words(here) * (to == here) as u8 as f32);
        p.put(w.typing * words(here) * (pace == Some(Pace::Dash)) as u8 as f32);
        p.put(w.typing * words(here) * (pace == Some(Pace::Sneak)) as u8 as f32);
        p.put((1.0 - w.typed_lately) * (1.0 - busy_hand) * near(hand, to));
        // What it is like there in this very program.
        let zone = (place.x * 3.99) as u32 + 4 * (place.y * 2.99) as u32;
        p.one_of(mix(scene.app, 100 + zone) as usize % PLACES, PLACES);
        p.one_of(mix(scene.app, 200 + sight.kind as u32) as usize % APP_KINDS, APP_KINDS);
        // Its web: 11. Whatever is added after this goes at the end, so that what it learned before
        // still fits.
        let c = &w.cobweb;
        let (cleaning, back, tore) = ((*deed == Deed::CleanUp) as u8 as f32, (-w.since_back / 60.0).exp(), (-w.since_torn / 60.0).exp());
        for value in [c.up as u8 as f32, c.torn as u8 as f32, c.over_caret, c.over_pointer, c.over_front, back, tore] {
            p.put(value);
        }
        for value in [1.0, tore, c.over_caret.max(c.over_pointer).max(c.over_front), back] {
            p.put(cleaning * value);
        }
        // Title bars: 7.
        let (title, hang) = (self.on_title(to), matches!(deed, Deed::Hang { .. }) as u8 as f32);
        p.yes(title.is_some());
        p.yes(title.is_some_and(|w| w.filled));
        p.yes(self.on_title(here).is_some());
        p.put(hang);
        p.put(hang * w.typing);
        p.put(hang * covers(scene.caret, to).max(covers(hand, to)).max(0.5 * near(hand, to)));
        p.yes(to == here && title.is_some());
        // What happened lately.
        let notes = w.brain.as_ref().map_or([0.0; NOTES], |b| b.diary.notes(deed.number(), to, here, s));
        notes.into_iter().for_each(|x| p.put(x));
        debug_assert_eq!(p.n, WEB_INPUT);
        // Telling how the PC is doing: all 0 for anything else, as is what is about webs for this.
        let (Deed::Check { topic, .. }, Some(vitals)) = (deed, self.vitals) else { return p.x };
        p.n = TELL_INPUT;
        let level = vitals.level(*topic).unwrap_or(0.0);
        p.yes(true);
        p.one_of(*topic as usize, TOPICS.len());
        TOPICS.iter().for_each(|t| p.put(if t == topic { level } else { 0.0 }));
        p.put(w.rounds.news(*topic, level));
        p.put((-w.rounds.since(*topic) / 1800.0).exp());
        p.put(w.typing);
        p.put(busy_hand);
        p.put((1.0 - w.typed_lately) * (1.0 - busy_hand));
        p.put(back);
        p.yes(*topic == Topic::Battery && vitals.battery.is_some_and(|b| b.1));
        p.put(turn.sin());
        p.put(turn.cos());
        p.one_of(mix(scene.app, 400) as usize % TELL_APPS, TELL_APPS);
        debug_assert_eq!(p.n, TAP_INPUT);
        p.x
    }
    /// And for pointing out a word. Whether that is of any use to them is what matters.
    fn describe_tap(&self, to: V, word: &Rect, senses: Senses) -> Input {
        let (s, w, scene) = (self.body.s, &self.wits, &self.wits.scene);
        let near = |p: Option<V>, at: V, reach: f32| p.map_or(0.0, |p| (-p.dist(at) / (reach * s)).exp());
        let turn = scene.hour / 24.0 * std::f32::consts::TAU;
        let mut p = Pen { x: [0; INPUTS], n: TAP_INPUT };
        p.yes(true);
        p.put(w.brain.as_ref().map_or(0.0, |b| b.words.lately));
        p.put(log(w.proofs.left_over() as f32, 12.0));
        p.put(log(w.since_key, WORD_SECS[1]));
        p.put(near(scene.caret, (word.min + word.max) * 0.5, 240.0));
        p.put(near(scene.caret, to, 60.0));
        p.put(near(Some(senses.pointer), to, 60.0));
        p.put(log(w.pointer_speed, 1500.0));
        p.put(log(self.body.pos.dist(to) / s, 1500.0));
        // A line for a message, or a whole page.
        p.put(scene.field.map_or(0.0, |f| (f.max.y - f.min.y) / (700.0 * s)).min(1.0));
        p.yes(self.windows.iter().find(|w| !w.covered).is_some_and(|w| w.filled));
        p.put((-w.since_moved / 300.0).exp());
        p.put(turn.sin());
        p.put(turn.cos());
        p.yes(scene.weekend);
        p.one_of(mix(scene.app, 500) as usize % TAP_APPS, TAP_APPS);
        debug_assert_eq!(p.n, CROSS_INPUT);
        p.x
    }
    /// And for telling them to stop: what they are up to, and for how long.
    fn describe_cross(&self, told: bool, senses: Senses) -> Input {
        let (w, scene) = (&self.wits, &self.wits.scene);
        let turn = scene.hour / 24.0 * std::f32::consts::TAU;
        let mut p = Pen { x: [0; INPUTS], n: CROSS_INPUT };
        p.yes(true);
        p.put((-w.since_cross / 1800.0).exp());
        p.put(log(w.at_it, 10_800.0));
        p.put(log(w.since_key, 600.0));
        p.put(w.scrolling);
        p.put(w.clicks);
        p.put(log(w.pointer_speed, 1500.0));
        p.put(log(senses.untouched, CROSS_SECS[1]));
        p.put((-w.since_moved / 300.0).exp());
        p.put(turn.sin());
        p.put(turn.cos());
        p.yes(scene.weekend);
        // Whoever asks has just turned to a terminal for that. What comes of it is no matter of that
        // program but goes for all of them.
        if !told {
            p.yes(self.windows.iter().find(|w| !w.covered).is_some_and(|w| w.filled));
            p.yes(scene.over_text);
            p.put(log(scene.app_secs, 3600.0));
            p.one_of(mix(scene.app, 600) as usize % CROSS_APPS, CROSS_APPS);
            debug_assert_eq!(p.n, WARN_INPUT);
        }
        p.x
    }
    /// And at a button: which it is, in which program, and how much is wrong.
    fn describe_warning(&self, button: u32) -> Input {
        let (w, scene) = (&self.wits, &self.wits.scene);
        let turn = scene.hour / 24.0 * std::f32::consts::TAU;
        let (_, length) = w.proofs.extent();
        let mut p = Pen { x: [0; INPUTS], n: WARN_INPUT };
        p.yes(true);
        p.put(log(w.proofs.left_over() as f32, 12.0));
        p.put(length as f32 / crate::spelling::COUNTED as f32);
        p.put(log(w.since_key, 60.0));
        p.put(turn.sin());
        p.put(turn.cos());
        p.yes(scene.weekend);
        p.yes(self.windows.iter().find(|w| !w.covered).is_some_and(|w| w.filled));
        p.one_of(mix(scene.app, 700) as usize % WARN_APPS, WARN_APPS);
        p.one_of(mix(button, 800) as usize % BUTTONS, BUTTONS);
        p.one_of(pair(scene.app, button), PAIRS);
        debug_assert_eq!(p.n, INPUTS);
        p.x
    }
    /// The same for spinning a web. How long that will stay up has nothing to do with how welcome it is
    /// itself just now, so all the rest is left at 0, as all of this is for any other deed.
    fn describe_web(&self, to: V, plan: &Plan, senses: Senses) -> Input {
        let (w, scene) = (&self.wits, &self.wits.scene);
        let which = self.screens().position(|r| r.contains(to)).unwrap_or(0);
        let room = self.screens().nth(which).unwrap_or(self.work_area);
        let across = |x: f32, lo: f32, hi: f32| (x - lo) / (hi - lo).max(1.0) * 2.0 - 1.0;
        let place = [across(to.x, room.min.x, room.max.x), across(to.y, room.min.y, room.max.y)];
        // What it learns about the left of one screen says nothing about the left of another.
        let (on_main, elsewhere) = if which == 0 { (place, [0.0; 2]) } else { ([0.0; 2], place) };
        let turn = scene.hour / 24.0 * std::f32::consts::TAU;
        let mut p = Pen { x: [0; INPUTS], n: WEB_INPUT };
        p.yes(true);
        // Whoever has been gone for long may not be back soon.
        p.put(log(senses.untouched / 60.0, 120.0));
        plan.over.into_iter().for_each(|x| p.put(x));
        p.put(plan.hosts as f32 / 3.0);
        p.put(plan.radius / (300.0 * self.body.s));
        on_main.into_iter().for_each(|x| p.put(x));
        p.put(w.brain.as_ref().map_or(0.0, |b| b.webs.lately));
        p.put(turn.sin());
        p.put(turn.cos());
        p.yes(scene.weekend);
        p.yes(scene.microphone || scene.camera);
        p.yes(self.windows.iter().find(|w| !w.covered).is_some_and(|w| w.filled));
        p.one_of(mix(scene.app, 300) as usize % WEB_APPS, WEB_APPS);
        // Which other screen, if it is not the main one. Simulated people have only one, so there are no
        // instincts about this.
        (1..=SCREENS).for_each(|i| p.yes(which.min(SCREENS) == i));
        elsewhere.into_iter().for_each(|x| p.put(x));
        debug_assert_eq!(p.n, TELL_INPUT);
        p.x
    }

    /// Off to a spot of its own choosing; true once there.
    pub(crate) fn wander(&mut self, to: V, pace: Pace, dt: f32) -> bool {
        match pace {
            Pace::Dash => self.travel_to(to, dt),
            _ => {
                self.travel = None;
                let speed = if pace == Pace::Sneak { 80.0 } else { 190.0 };
                self.body.run_to(to, speed * self.body.s * if self.health.tired { 0.5 } else { 1.0 }, dt)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nursery::{spider, SCREEN};
    use crate::brain::{Stops, HEADS};
    use crate::vec2::Rng;
    use crate::vitals::Vitals;

    fn senses(pointer: V) -> Senses {
        Senses { pointer, human: true, untouched: 0.0, away: 0.0, fullscreen: false, ledge: None }
    }
    fn thinker() -> Mind {
        let mut m = spider(Some(Brain::hatch()), 5);
        m.hunt.on = false;
        m.climbs = false;
        m.body.pos = v(900.0, 600.0);
        m
    }
    fn petted(m: &Mind) -> u32 {
        m.wits.brain.as_ref().unwrap().tally.petted
    }
    /// Runs it with the pointer following `path` relative to the body, for so many seconds.
    fn stroke(m: &mut Mind, secs: f32, path: impl Fn(f32) -> V) {
        for i in 0..(secs * 60.0) as i32 {
            let at = m.body.pos + path(i as f32 / 60.0);
            m.tick(1.0 / 60.0, senses(at));
        }
    }

    #[test]
    fn strokes_are_petting_and_nothing_else_is() {
        let mut m = thinker();
        stroke(&mut m, 0.3, |_| v(300.0, 0.0));
        stroke(&mut m, 1.2, |t| v((t * 14.0).sin() * 25.0, 0.0));
        assert_eq!(petted(&m), 1, "back and forth over it");
        stroke(&mut m, 4.0, |t| v((t * 14.0).sin() * 25.0, 0.0));
        assert_eq!(petted(&m), 1, "one long cuddle counts once");

        let mut m = thinker();
        stroke(&mut m, 0.3, |_| v(-300.0, 0.0));
        stroke(&mut m, 0.6, |t| v(-300.0 + t * 1000.0, 5.0));
        assert_eq!(petted(&m), 0, "passing over it");
        stroke(&mut m, 5.0, |_| v(4.0, 4.0));
        assert_eq!(petted(&m), 0, "resting on it");

        let mut m = thinker();
        for i in 0..90 {
            let t = i as f32 / 60.0;
            let at = m.body.pos + if t < 0.2 { v(300.0, 0.0) } else { v((t * 14.0).sin() * 25.0, 0.0) };
            m.tick(1.0 / 60.0, Senses { human: false, ..senses(at) });
        }
        assert_eq!(petted(&m), 0, "software moving the pointer");
    }

    #[test]
    fn it_cannot_pet_itself() {
        // The pointer lies still and the spider runs to and fro under it.
        let mut m = thinker();
        let still = v(900.0, 600.0);
        for i in 0..1200 {
            m.body.pos = still + v((i as f32 / 60.0 * 9.0).sin() * 120.0, 0.0);
            m.body.vel = v((i as f32 / 60.0 * 9.0).cos() * 1080.0, 0.0);
            m.tick(1.0 / 60.0, senses(still));
        }
        assert_eq!(petted(&m), 0);
    }

    #[test]
    fn being_moved_and_sent_away_are_noted() {
        let mut m = thinker();
        stroke(&mut m, 6.0, |_| v(500.0, 200.0));
        let from = m.body.pos;
        m.pick_up(from);
        assert!(m.carried());
        for i in 0..60 {
            m.carry_to(from + v(i as f32 * 6.0, 0.0));
            m.tick(1.0 / 60.0, senses(from));
        }
        m.put_down(SCREEN);
        assert_eq!(m.wits.brain.as_ref().unwrap().tally.moved, 1);
        // Picked up and put back where it was: a look, not a complaint.
        stroke(&mut m, 20.0, |_| v(500.0, 200.0));
        let at = m.body.pos;
        m.pick_up(at);
        assert!(m.carried());
        m.tick(1.0 / 60.0, senses(at));
        m.put_down(SCREEN);
        assert_eq!(m.wits.brain.as_ref().unwrap().tally.moved, 1);
        m.sent_away();
        assert_eq!(m.wits.brain.as_ref().unwrap().tally.sent_away, 1);
    }

    #[test]
    fn a_treat_is_for_what_it_did_before_the_person_turned_to_the_terminal() {
        let mut m = thinker();
        let far = |_: f32| v(500.0, 200.0);
        stroke(&mut m, 5.0, far);
        m.abandon();
        m.wits.musing = Musing::Rest(60.0);
        let (good, later) = ([1i8; INPUTS], [2i8; INPUTS]);
        let brain = |m: &mut Mind, x| m.wits.brain.as_mut().unwrap().begin(x);
        m.close_the_day();
        m.wits.brain.as_mut().unwrap().take_lessons();
        brain(&mut m, good);
        stroke(&mut m, 3.0, far);
        // They click the terminal, and it thinks of something else while they type.
        m.person_switched();
        m.wits.musing = Musing::Rest(60.0);
        stroke(&mut m, 0.5, far);
        brain(&mut m, later);
        for _ in 0..12 {
            m.person_typed();
            stroke(&mut m, 0.25, far);
        }
        m.treat();
        assert!(m.fly.is_some());
        assert_eq!(m.wits.brain.as_ref().unwrap().tally.treated, 1);
        m.close_the_day();
        let lessons = m.wits.brain.as_mut().unwrap().take_lessons();
        let felt = |x: Input| lessons.iter().find(|l| l.x == x).unwrap().y;
        assert_eq!((felt(good), felt(later)), (TREATED, 0.0));
    }

    fn with_web(message: Option<&str>) -> Mind {
        let mut m = thinker();
        let s = m.body.s;
        let mut web = match message {
            Some(text) => crate::web::Web::plan_message(text, SCREEN.min, SCREEN.max, s).unwrap(),
            None => crate::web::Web::plan(SCREEN.min, SCREEN.max, s, &mut crate::vec2::Rng::new(4)),
        };
        while web.next_stop().is_some() {
            web.arrived();
        }
        m.web = Some(web);
        m.look_now();
        m
    }
    impl Mind {
        fn look_now(&mut self) {
            self.wits.cobweb = self.look_at_web(v(500.0, 200.0));
        }
        /// What it would think of doing just now.
        fn options(&mut self) -> Vec<Deed> {
            self.wits.musing = Musing::Rest(0.0);
            self.consider(senses(v(500.0, 200.0)));
            let Musing::Looking { deeds, .. } = &self.wits.musing else { unreachable!() };
            deeds.clone()
        }
    }

    #[test]
    fn only_a_web_of_its_own_is_its_to_clean() {
        assert!(!thinker().options().contains(&Deed::CleanUp), "no web");
        let mut m = with_web(None);
        assert!(m.wits.cobweb.up && m.options().contains(&Deed::CleanUp));
        assert!(!with_web(Some("SOME PIG")).options().contains(&Deed::CleanUp), "words someone asked for");
        m.staying = 10.0;
        assert!(!m.options().contains(&Deed::CleanUp), "just been put down");
    }

    #[test]
    fn it_rolls_its_web_up_when_it_chooses_to() {
        let mut m = with_web(None);
        m.wits.musing = Musing::Looking { deeds: vec![Deed::CleanUp], spots: vec![m.body.pos], since: 9.0 };
        m.decide(senses(v(100.0, 900.0)));
        assert_eq!((m.doing(), m.wits.thought.unwrap().deed.name()), ("clean", "clean"));
        for _ in 0..1200 {
            m.tick(1.0 / 60.0, senses(v(100.0, 900.0)));
        }
        assert!(m.web.is_none());
        // Words ordered while it was making up its mind stay.
        let mut m = with_web(Some("SOME PIG"));
        m.wits.musing = Musing::Looking { deeds: vec![Deed::CleanUp], spots: vec![m.body.pos], since: 9.0 };
        m.decide(senses(v(100.0, 900.0)));
        assert_ne!(m.doing(), "clean");
        assert!(m.has_message());
    }

    #[test]
    fn tearing_a_web_is_noticed_but_neither_good_nor_bad() {
        let mut m = with_web(None);
        let hub = m.web.as_ref().unwrap().hub;
        m.wits.brain.as_mut().unwrap().begin([1; INPUTS]);
        for i in 0..60 {
            m.tick(1.0 / 60.0, senses(hub + v(i as f32 * 14.0 - 420.0, 40.0)));
        }
        assert!(m.web.as_ref().is_none_or(|w| w.torn) && m.wits.since_torn < 2.0);
        m.close_the_day();
        let lessons = m.wits.brain.as_mut().unwrap().take_lessons();
        assert!(!lessons.is_empty() && lessons.iter().all(|l| l.y == 0.0));
        // The same web torn by software is not the person's doing.
        let mut m = with_web(None);
        for i in 0..60 {
            m.tick(1.0 / 60.0, Senses { human: false, ..senses(hub + v(i as f32 * 14.0 - 420.0, 40.0)) });
        }
        assert!(m.wits.since_torn > 100.0);
    }

    /// Has left the PC alone for `secs`, the pointer resting in a corner.
    fn gone(secs: f32) -> Senses {
        Senses { untouched: secs, away: secs, ..senses(v(5.0, 1130.0)) }
    }
    /// Lets it decide until it has finished a web.
    fn weaver() -> Mind {
        let mut m = thinker();
        for i in 0..60 * 900 {
            m.tick(1.0 / 60.0, gone(130.0 + i as f32 / 60.0));
            if m.web.as_ref().is_some_and(Web::intact) {
                return m;
            }
        }
        panic!("no web in a quarter of an hour");
    }
    /// Every lesson about spinning a web, once all is settled.
    fn web_lessons(m: &mut Mind) -> Vec<f32> {
        m.close_the_day();
        m.wits.brain.as_mut().unwrap().take_lessons().iter().filter(|l| l.x[WEB_INPUT] != 0).map(|l| l.y).collect()
    }
    fn webs(m: &Mind) -> crate::brain::Webs {
        m.wits.brain.as_ref().unwrap().webs
    }

    #[test]
    fn it_learns_from_how_long_its_web_stays_up() {
        // Back after a minute, right through it.
        let mut m = weaver();
        assert_eq!(m.wits.thought.unwrap().deed.name(), "weave");
        for i in 0..60 * 60 {
            m.tick(1.0 / 60.0, gone(400.0 + i as f32 / 60.0));
        }
        let hub = m.web.as_ref().unwrap().hub;
        for i in 0..60 {
            m.tick(1.0 / 60.0, senses(hub + v(i as f32 * 14.0 - 420.0, 40.0)));
        }
        let w = webs(&m);
        assert!((w.spun, w.broken, w.lasted) == (1, 1, 0) && (w.last - 60.5).abs() < 1.0, "{w:?}");
        let felt = web_lessons(&mut m);
        assert!(felt.len() == 1 && (felt[0] + 0.075).abs() < 0.005, "{felt:?}");

        // Up for more than five minutes, and torn after that.
        let mut m = weaver();
        for i in 0..60 * 330 {
            m.tick(1.0 / 60.0, gone(400.0 + i as f32 / 60.0));
        }
        assert_eq!(m.wits.brain.as_ref().unwrap().diary.latest().find(|p| p.deed == WEAVE).unwrap().felt, 0.1, "it does not have to wait for the end");
        let hub = m.web.as_ref().unwrap().hub;
        for i in 0..60 {
            m.tick(1.0 / 60.0, senses(hub + v(i as f32 * 14.0 - 420.0, 40.0)));
        }
        let w = webs(&m);
        assert!((w.spun, w.broken, w.lasted) == (1, 0, 1) && (w.last - 330.5).abs() < 1.0, "{w:?}");
        assert_eq!(web_lessons(&mut m), [0.1]);

        // Taken down soon, but not by them.
        let mut m = weaver();
        m.drop_web();
        m.tick(1.0 / 60.0, gone(400.0));
        assert_eq!((webs(&m).spun, webs(&m).broken, web_lessons(&mut m)), (0, 0, vec![0.0]));
    }

    #[test]
    fn it_only_keeps_track_of_webs_of_its_own() {
        let mut m = with_web(Some("SOME PIG"));
        let hub = m.web.as_ref().unwrap().hub;
        for i in 0..60 {
            m.tick(1.0 / 60.0, senses(hub + v(i as f32 * 20.0 - 600.0, 0.0)));
        }
        assert!(m.web.as_ref().is_none_or(|w| w.torn));
        assert_eq!(webs(&m), Default::default());
    }

    /// A second screen above the main one, somewhat smaller.
    const UPSTAIRS: Rect = Rect { min: v(0.0, -1080.0), max: v(1700.0, -48.0) };
    fn two_screens(seed: u32) -> Mind {
        let mut m = spider(Some(Brain::hatch()), seed);
        (m.hunt.on, m.climbs, m.other_screens) = (false, false, vec![UPSTAIRS]);
        m.windows = [SCREEN, UPSTAIRS].iter().zip(1..).map(|(r, id)| Window { id, frame: Rect { min: r.min + v(300.0, 200.0), max: r.max - v(400.0, 250.0) }, filled: false, covered: false, buttons: V::default() }).collect();
        m
    }

    #[test]
    fn it_hangs_webs_on_any_screen_and_in_one_piece() {
        let mut m = two_screens(1);
        let webs = m.web_ideas(&[SCREEN, UPSTAIRS]);
        assert_eq!(webs.iter().filter(|w| UPSTAIRS.contains(w.hub)).count(), 4);
        assert_eq!(webs.iter().filter(|w| SCREEN.contains(w.hub)).count(), 4);
        for w in &webs {
            let room = m.screen_at(w.hub);
            assert!(w.nodes.iter().all(|n| Rect { min: room.min - v(1.0, 1.0), max: room.max + v(1.0, 1.0) }.contains(n.at)), "it stays on its own screen");
        }
        // Left to itself it uses both, and can finish one up there.
        let mut upstairs = 0;
        for seed in 0..40 {
            let mut m = two_screens(seed);
            m.feels_like_weaving(gone(200.0));
            upstairs += m.web.as_ref().is_some_and(|w| UPSTAIRS.contains(w.hub)) as u32;
        }
        assert!((8..=32).contains(&upstairs), "{upstairs} of 40");
        let mut m = two_screens(3);
        m.web = m.web_ideas(&[UPSTAIRS]).pop();
        m.start_whim(Act::Weave);
        for i in 0..60 * 90 {
            m.tick(1.0 / 60.0, gone(200.0 + i as f32 / 60.0));
        }
        assert!(m.web.as_ref().unwrap().intact() && UPSTAIRS.contains(m.body.pos), "{:?} {}", m.body.pos, m.doing());
        // Rolled up, the ball stays up there as well.
        m.weave_after = None;
        assert!(m.tidy());
        let mut lowest = f32::MIN;
        for _ in 0..60 * 20 {
            m.tick(1.0 / 60.0, gone(400.0));
            lowest = m.ball.as_ref().map_or(lowest, |b| lowest.max(b.pos.y));
        }
        assert!(m.web.is_none() && m.ball.is_none() && lowest > -1000.0 && lowest < UPSTAIRS.max.y, "{lowest}");
    }

    #[test]
    fn a_web_on_request_is_spun_where_it_is() {
        for (at, room) in [(v(900.0, 600.0), SCREEN), (v(900.0, -500.0), UPSTAIRS)] {
            let mut m = two_screens(4);
            // It has already arrived.
            m.stop();
            m.body.pos = at;
            m.push(Act::Weave);
            m.asked_for();
            for _ in 0..30 {
                m.tick(1.0 / 60.0, senses(v(5.0, 1130.0)));
            }
            assert!(m.web.as_ref().is_some_and(|w| room.contains(w.hub)), "{at:?} {} {:?}", m.doing(), m.web.as_ref().map(|w| w.hub));
        }
    }

    #[test]
    fn a_web_goes_when_its_screen_does() {
        let mut m = two_screens(2);
        let mut web = m.web_ideas(&[UPSTAIRS]).pop().unwrap();
        while web.next_stop().is_some() {
            web.arrived();
        }
        m.web = Some(web);
        for i in 0..60 * 200 {
            m.tick(1.0 / 60.0, gone(200.0 + i as f32 / 60.0));
        }
        assert!(m.web.as_ref().unwrap().intact());
        m.other_screens.clear();
        m.weave_after = None;
        for _ in 0..180 {
            m.tick(1.0 / 60.0, gone(500.0));
        }
        let w = webs(&m);
        assert!(m.web.is_none() && (w.spun, w.broken) == (1, 0) && (w.last - 200.0).abs() < 1.0, "nobody broke it: {w:?}");
    }

    #[test]
    fn it_tells_the_screens_apart() {
        let mut m = two_screens(5);
        let mut told = |room: Rect| {
            let web = m.web_ideas(&[room]).remove(0);
            m.describe(&m.weaving(&web, v(5.0, 1130.0)), Sight::default(), gone(200.0))
        };
        let (main, up) = (told(SCREEN), told(UPSTAIRS));
        let new = TELL_INPUT - SCREENS - 2;
        assert!(main[new..].iter().all(|x| *x == 0) && main[WEB_INPUT + 7] != 0);
        assert!(up[new..new + SCREENS] == [127, 0, 0] && up[new + SCREENS] != 0);
        assert_eq!(up[WEB_INPUT + 7..WEB_INPUT + 9], [0, 0], "its left is not the left of the main one");
    }

    #[test]
    fn whether_it_weaves_is_up_to_it() {
        // Left alone for a quarter of an hour, by someone who has torn every web at once or none.
        let spun = |secs: f32| {
            let mut m = thinker();
            let there = gone(200.0);
            for _ in 0..40 {
                let web = m.web_ideas(&[SCREEN]).remove(0);
                let deed = m.weaving(&web, there.pointer);
                let x = m.describe(&deed, Sight::default(), there);
                let (brain, rng) = (m.wits.brain.as_mut().unwrap(), &mut m.rng);
                brain.begin(x);
                brain.spins(rng);
                brain.web_ended(secs, true, rng);
                brain.close_the_day(rng);
                while brain.learn(rng) {}
            }
            (0..200).filter(|_| {
                (m.web, m.wits.web_doubts) = (None, 0.0);
                let does = m.feels_like_weaving(there);
                assert!(m.web.is_some() == does && (m.wits.web_doubts > 0.0) == !does);
                assert!(does || !m.feels_like_weaving(there), "it does not go back on that at once");
                does
            }).count() as f32 / 200.0
        };
        let (never, always) = (spun(0.0), spun(400.0));
        assert!(never < 0.4 && always > 0.8, "{never} {always}");
        // Without a brain it is a habit.
        let mut m = spider(None, 5);
        assert!(m.feels_like_weaving(gone(200.0)) && m.web.is_none());
    }

    #[test]
    fn what_happened_lately_is_part_of_what_it_goes_by() {
        let mut m = thinker();
        let there = v(500.0, 200.0);
        let told = |m: &Mind, deed: Deed| m.describe(&deed, Sight::default(), senses(there))[WEB_INPUT - NOTES..WEB_INPUT].to_vec();
        assert!(told(&m, Deed::Wave).iter().all(|x| *x == 0), "nothing has happened yet");
        for _ in 0..3 {
            m.wits.musing = Musing::Looking { deeds: vec![Deed::Wave], spots: vec![m.body.pos], since: 9.0 };
            m.decide(senses(there));
            stroke(&mut m, 2.0, |_| v(500.0, 200.0));
            m.abandon();
        }
        assert_ne!(told(&m, Deed::Wave), told(&m, Deed::Hop), "it has only waved");
        assert_eq!(m.wits.brain.as_ref().unwrap().diary.ignored(), 3);

        // Carried off from here, it knows about this place wherever it is.
        let from = m.body.pos;
        let back = Deed::Go { to: from, pace: Pace::Stroll };
        let before = told(&m, back);
        m.pick_up(from);
        for i in 0..40 {
            m.carry_to(from + v(i as f32 * 14.0, 0.0));
            m.tick(1.0 / 60.0, senses(from));
        }
        m.put_down(SCREEN);
        let near_a_bad_place = NOTES - 4 - 3;
        let after = told(&m, back);
        assert!(before[near_a_bad_place] == 0 && after[near_a_bad_place] > 110, "{after:?}");
        let elsewhere = told(&m, Deed::Go { to: v(1700.0, 1000.0), pace: Pace::Stroll });
        assert!(elsewhere[near_a_bad_place] < 10);
        assert_eq!(m.wits.brain.as_ref().unwrap().diary.ignored(), 0, "being moved is a response too");
    }

    #[test]
    fn a_reward_for_a_trick_goes_to_the_trick() {
        let far = |_: f32| v(500.0, 200.0);
        // It has just decided something by itself, and then does as it is told.
        let ready = |act: Option<Act>, asked: bool| {
            let mut m = thinker();
            m.wits.musing = Musing::Looking { deeds: vec![Deed::Stay], spots: vec![m.body.pos], since: 9.0 };
            m.decide(senses(v(500.0, 200.0)));
            stroke(&mut m, 2.0, far);
            if let Some(act) = act {
                m.push(act);
            }
            if asked {
                m.asked_for();
            }
            stroke(&mut m, 2.0, far);
            m
        };
        let lately = |m: &Mind| m.wits.brain.as_ref().unwrap().diary.latest().map(|p| (NAMES[p.deed], p.felt)).collect::<Vec<_>>();
        let felt = |m: &mut Mind| {
            m.close_the_day();
            m.wits.brain.as_mut().unwrap().take_lessons().iter().map(|l| l.y).filter(|y| *y != 0.0).collect::<Vec<_>>()
        };

        let mut m = ready(Some(Act::Wave), true);
        stroke(&mut m, 1.2, |t| v((t * 14.0).sin() * 25.0, 0.0));
        assert_eq!(petted(&m), 1);
        assert_eq!((lately(&m), felt(&mut m)), (vec![("wave", PETTED), ("stay", 0.0)], vec![PETTED]));

        // The same with a treat, however quickly that is typed after the order, from a terminal
        // they had only just switched to.
        let mut m = ready(None, false);
        m.person_switched();
        for i in 0..24 {
            m.person_typed();
            stroke(&mut m, 0.15, far);
            if i == 10 {
                m.push(Act::Hop);
                m.asked_for();
            }
        }
        m.treat();
        assert_eq!((lately(&m)[0], felt(&mut m)), (("hop", TREATED), vec![TREATED]));

        // A web on request, however long that takes.
        let mut m = ready(Some(Act::Weave), true);
        assert!(m.web.as_ref().is_some_and(|w| w.of_its_own()) && m.doing() == "weave");
        m.treat();
        assert_eq!((lately(&m)[0], felt(&mut m)), (("weave", TREATED), vec![TREATED]));

        // No response, no lesson, and a hop of joy or a wave to a guest is no trick.
        let mut m = ready(Some(Act::Wave), true);
        assert_eq!((lately(&m), felt(&mut m)), (vec![("stay", 0.0)], vec![]));
        let mut m = ready(Some(Act::Hop), false);
        m.wits.brain.as_mut().unwrap().feel(PETTED);
        assert_eq!(lately(&m), vec![("stay", PETTED)]);
        assert!(felt(&mut m)[0] < PETTED);

        // One that was called off leaves nothing behind.
        let mut m = ready(None, false);
        m.push(Act::Hop);
        m.asked_for();
        m.stop();
        m.push(Act::Hop);
        stroke(&mut m, 0.2, far);
        assert!(!m.wits.asked && m.wits.wanted.is_empty());
    }

    const PC: Vitals = Vitals { cpu: 91.0, gpu: 12.0, memory: 55.0, battery: None, free_gb: 300.0, disk_gb: 1000.0 };

    #[test]
    fn it_only_offers_to_tell_what_it_may_look_at() {
        let far = senses(v(200.0, 200.0));
        let topics = |m: &mut Mind| (0..60).filter_map(|_| m.something_to_tell(far)).map(|d| if let Deed::Check { topic, .. } = d { topic } else { unreachable!() }).collect::<Vec<_>>();
        let mut m = thinker();
        assert!(topics(&mut m).is_empty(), "told not to look");
        m.vitals = Some(PC);
        let some = topics(&mut m);
        assert!(some.len() == 60 && !some.contains(&Topic::Battery), "there is no battery: {some:?}");
        m.wits.scene.microphone = true;
        assert!(topics(&mut m).is_empty(), "others may be looking on");
        m.wits.scene.microphone = false;
        m.wits.rounds.tell(Topic::Disk, 0.7);
        assert!(topics(&mut m).is_empty(), "it has only just told something");
        // It walks up to the pointer, but not onto it, and not at all from where it was put.
        let Some(Deed::Check { to, .. }) = ({ m.wits.rounds = Rounds::default(); m.something_to_tell(far) }) else { panic!() };
        assert!((200.0..300.0).contains(&to.dist(far.pointer)), "{to:?}");
        // Someone writing there wants to see what they write.
        let field = Rect { min: to - v(60.0, 30.0), max: to + v(400.0, 30.0) };
        m.wits.scene.field = Some(field);
        let round = m.beside(far.pointer);
        assert!(!field.contains(round) && (100.0..300.0).contains(&round.dist(far.pointer)), "{round:?}");
        m.staying = 5.0;
        assert_eq!(m.beside(far.pointer), m.body.pos);
    }
    /// Someone writing in a box, with these words wrong.
    fn writer(words: &[Rect]) -> Mind {
        let mut m = thinker();
        m.wits.scene.app = 3;
        m.wits.scene.field = Some(Rect { min: v(300.0, 300.0), max: v(1500.0, 800.0) });
        m.wits.scene.caret = words.last().map(|w| v(w.max.x + 60.0, w.max.y - 11.0));
        m.person_typed();
        run_writer(&mut m, words, 0.1);
        m
    }
    /// The same for so many seconds, with whoever can look at the screen saying what is there.
    fn run_writer(m: &mut Mind, words: &[Rect], secs: f32) {
        for _ in 0..(secs * 60.0) as i32 {
            if m.wants_to_look_over() {
                m.looked_over(Some(Proof { words: words.to_vec(), total: words.len(), length: 60, whole: true }));
            }
            m.tick(1.0 / 60.0, senses(v(1800.0, 100.0)));
        }
    }
    fn word(x: f32, y: f32, long: f32) -> Rect {
        Rect { min: v(x, y), max: v(x + long, y + 22.0) }
    }
    /// Runs until it has tapped on something, and gives that.
    fn until_tapped(m: &mut Mind, words: &[Rect], secs: f32) -> Option<Rect> {
        (0..(secs * 60.0) as i32).find_map(|_| {
            run_writer(m, words, 1.0 / 59.0);
            m.pointing_out()
        })
    }
    /// One that has made up its mind about this.
    fn keen(m: &mut Mind, on: bool) {
        for i in 0..40 {
            let to = v(500.0 + i as f32, 500.0);
            let x = m.describe(&Deed::Tap { to, word: word(400.0, 400.0, 60.0) }, Sight::default(), senses(v(1800.0, 100.0)));
            let (brain, rng) = (m.wits.brain.as_mut().unwrap(), &mut m.rng);
            brain.begin(x);
            brain.points_out(rng);
            brain.word_fared(if on { Outcome::Fixed } else { Outcome::Left }, rng);
            brain.close_the_day(rng);
            while brain.learn(rng) {}
        }
    }

    #[test]
    fn it_points_out_a_misspelled_word_once_they_pause() {
        let words = [word(700.0, 400.0, 64.0), word(900.0, 400.0, 85.0)];
        let mut m = writer(&words);
        keen(&mut m, true);
        for _ in 0..40 {
            m.person_typed();
            run_writer(&mut m, &words, 0.2);
            assert_ne!(m.doing(), "tap", "not in the middle of a sentence");
        }
        let first = until_tapped(&mut m, &words, 20.0).expect("it says nothing");
        let (at, s) = (m.body.pos, m.body.s);
        for w in &words {
            assert!(!grown(w, 18.0 * s).contains(at) && (at.y - w.min.y - 11.0).abs() > 40.0 * s, "stands on the line: {at:?} {w:?}");
        }
        assert!(m.wits.scene.caret.unwrap().dist(at) > 40.0 * s, "stands in their way");
        assert!(at.dist((first.min + first.max) * 0.5) < 100.0 * s, "it cannot reach it from there");
        // They put it right, and it goes on to the other one, and is glad when that was all.
        let rest: Vec<Rect> = words.iter().filter(|w| **w != first).copied().collect();
        run_writer(&mut m, &words, 4.0);
        assert!(!m.wits.scene.field.unwrap().contains(m.body.pos), "it stays in the text: {:?}", m.body.pos);
        m.person_clicked(v(720.0, 410.0));
        run_writer(&mut m, &rest, 2.6);
        assert_eq!(m.wits.brain.as_ref().unwrap().words.fixed, 41);
        assert_eq!(until_tapped(&mut m, &rest, 20.0), Some(rest[0]));
        run_writer(&mut m, &rest, 3.0);
        m.person_typed();
        let mut cheered = false;
        for _ in 0..200 {
            run_writer(&mut m, &[], 1.0 / 59.0);
            cheered |= m.doing() == "hop" && m.effects.iter().any(|e| matches!(e.fx, Fx::Confetti { .. }));
        }
        assert!(cheered && m.wits.brain.as_ref().unwrap().words.fixed == 42);
    }
    #[test]
    fn a_page_will_do_as_well_as_a_box() {
        let words = [word(700.0, 400.0, 64.0)];
        let mut m = writer(&words);
        keen(&mut m, true);
        m.wits.scene.field = None;
        let there = m.wits.scene.caret;
        assert!(until_tapped(&mut m, &words, 40.0).is_some());
        run_writer(&mut m, &words, 4.0);
        assert!(there.unwrap().dist(m.body.pos) > 150.0 * m.body.s, "it stays where they write");
        // With nothing being written there is nothing to look at.
        m.wits.scene.caret = None;
        m.person_typed();
        assert!((0..600).all(|_| { m.tick(1.0 / 60.0, senses(v(1800.0, 100.0))); !m.wants_to_look_over() }));
    }
    #[test]
    fn it_shows_where_something_is_and_stays_off_it() {
        let screen = |x, y, w, h| Rect { min: v(x, y), max: v(x + w, y + h) };
        // A button, one in the corner, and a picture that fills half the screen.
        for thing in [screen(700.0, 400.0, 80.0, 30.0), screen(1860.0, 4.0, 50.0, 24.0), screen(100.0, 100.0, 900.0, 800.0)] {
            let mut m = thinker();
            m.start_whim(Act::Wander { to: v(1500.0, 900.0), pace: Pace::Stroll });
            m.show_where(thing, v(1200.0, 700.0));
            m.push(Act::Done(7));
            let (mid, size) = ((thing.min + thing.max) * 0.5, thing.max - thing.min);
            let (mut taps, mut stood) = (0, 0);
            for _ in 0..240 {
                m.tick(1.0 / 60.0, senses(v(1200.0, 700.0)));
                taps += m.effects.iter().filter(|e| matches!(e.fx, Fx::Here { at } if e.age == 0.0 && thing.contains(at) && (at.x - mid.x).abs() < size.x * 0.25)).count();
                assert!(!m.effects.iter().any(|e| matches!(e.fx, Fx::Ripple { .. })), "that would look like a click");
                stood += (m.doing() == "show" && m.beats == 4) as i32;
            }
            assert_eq!(taps, 3, "{thing:?}");
            assert!(stood > 60 && m.doing() == "show", "it waits to be seen");
            assert_eq!(m.finished, 7, "nobody has to wait for that");
            if thing.max.x - thing.min.x < 200.0 {
                // Its body is what catches the mouse.
                let gap = m.body.pos.dist(v(m.body.pos.x.clamp(thing.min.x, thing.max.x), m.body.pos.y.clamp(thing.min.y, thing.max.y)));
                assert!(gap > 24.0 * m.body.s, "it stands in the way: {gap}");
            }
            // The next one does not have to wait, and once they are there it is done.
            m.show_where(thing, v(1200.0, 700.0));
            for _ in 0..150 { m.tick(1.0 / 60.0, senses(v(1200.0, 700.0))); }
            assert!(m.queue.is_empty() && m.doing() == "show");
            for _ in 0..120 { m.tick(1.0 / 60.0, senses((thing.min + thing.max) * 0.5)); }
            assert_ne!(m.doing(), "show");
        }
    }
    #[test]
    fn asked_for_the_words_it_goes_through_them() {
        let words = [word(700.0, 400.0, 64.0), word(900.0, 400.0, 85.0), word(600.0, 460.0, 71.0)];
        let mut m = writer(&words);
        // It would not by itself, has been put where it is, and is in the middle of something.
        keen(&mut m, false);
        m.staying = 100.0;
        m.wits.scene.microphone = true;
        m.start_whim(Act::Wander { to: v(1500.0, 900.0), pace: Pace::Stroll });
        for k in [0, 1, 2, 0] {
            m.person_typed();
            m.asked_for_typos();
            assert_eq!(until_tapped(&mut m, &words, 5.0), Some(words[k]), "press {k}");
        }
        // Keys go on, and that is no reason to turn back.
        m.asked_for_typos();
        let went = (0..300).any(|_| { m.person_typed(); run_writer(&mut m, &words, 1.0 / 59.0); m.pointing_out() == Some(words[1]) });
        assert!(went);
    }
    #[test]
    fn asking_costs_nothing_and_a_fix_still_counts() {
        let words = [word(700.0, 400.0, 64.0), word(900.0, 400.0, 85.0)];
        let mut m = writer(&words);
        let counts = |m: &Mind| m.wits.brain.as_ref().map(|b| (b.words.fixed, b.words.left)).unwrap();
        m.asked_for_typos();
        assert_eq!(until_tapped(&mut m, &words, 5.0), Some(words[0]));
        for _ in 0..70 {
            m.wits.scene.microphone = true;
            m.person_typed();
            run_writer(&mut m, &words, 1.0);
        }
        assert_eq!(counts(&m), (0, 0), "left as it is");
        m.asked_for_typos();
        let first = until_tapped(&mut m, &words, 5.0).unwrap();
        run_writer(&mut m, &words, 2.0);
        // Put right, and at once on to the next.
        let rest: Vec<Rect> = words.iter().filter(|w| **w != first).copied().collect();
        m.person_typed();
        m.asked_for_typos();
        assert_eq!(until_tapped(&mut m, &rest, 5.0), Some(rest[0]));
        assert_eq!(counts(&m), (1, 0));
        m.person_typed();
        m.asked_for_typos();
        let mut hopped = false;
        for _ in 0..300 {
            run_writer(&mut m, &[], 1.0 / 59.0);
            hopped |= m.doing() == "hop";
        }
        assert!(hopped);
        assert_eq!(counts(&m), (2, 0));
        assert!(!m.on_typo_request());
    }
    #[test]
    fn asked_where_there_is_nothing_to_tap_on_it_says_so() {
        let ask = |answer: Option<Proof>, think: bool| {
            let mut m = writer(&[]);
            if !think {
                m.wits.brain = None;
            }
            run_writer(&mut m, &[], 6.0);
            m.asked_for_typos();
            let mut did = vec![];
            for _ in 0..240 {
                if m.wants_to_look_over() && answer.as_ref().is_none_or(|a| a.length > 0) {
                    m.looked_over(answer.clone());
                }
                m.tick(1.0 / 60.0, senses(v(1800.0, 100.0)));
                did.push(m.bubble.as_ref().map_or(m.doing().to_string(), |b| b.0.clone()));
            }
            // Unless it waits to see what they make of its answer.
            assert_eq!(m.on_typo_request(), did.iter().any(|d| d == "tap"));
            did
        };
        let said = |did: &[String], what: &str| did.iter().any(|d| d.contains(what));
        let page = |words: &[Rect], total, length| Some(Proof { words: words.to_vec(), total, length, whole: true });
        for think in [true, false] {
            assert!(said(&ask(page(&[], 0, 40), think), "hop"));
            assert!(said(&ask(page(&[], 1, 40), think), "There is one, further"));
            assert!(said(&ask(page(&[], 3, 40), think), "There are 3, further"));
            assert!(said(&ask(None, think), "cannot see"));
            // Nobody answers at all.
            assert!(said(&ask(page(&[], 0, 0), think), "cannot see"));
            assert!(said(&ask(page(&[word(700.0, 400.0, 64.0)], 1, 40), think), "tap"));
        }
    }
    #[test]
    fn a_name_is_pointed_out_once() {
        let name = [word(700.0, 400.0, 64.0)];
        let mut m = writer(&name);
        keen(&mut m, true);
        assert!(until_tapped(&mut m, &name, 60.0).is_some());
        run_writer(&mut m, &name, 3.0);
        assert!(m.doing() != "tap" && until_tapped(&mut m, &name, 45.0).is_none(), "it nags");
        assert_eq!(m.wits.brain.as_ref().unwrap().words.left, 1);
        // Nor in the next message.
        m.person_typed();
        let again = [word(400.0, 600.0, 64.5)];
        assert!(until_tapped(&mut m, &again, 40.0).is_none());
    }
    #[test]
    fn it_does_not_tap_on_what_is_no_longer_there_nor_in_a_call() {
        let far = [word(320.0, 330.0, 64.0)];
        let mut m = writer(&far);
        keen(&mut m, true);
        for _ in 0..1200 {
            run_writer(&mut m, &far, 1.0 / 59.0);
            if m.doing() == "tap" {
                break;
            }
        }
        assert_eq!(m.doing(), "tap");
        // Scrolled away while it was running.
        assert!(until_tapped(&mut m, &[], 10.0).is_none());
        let w = m.wits.brain.as_ref().unwrap().words;
        assert_eq!((w.fixed, w.left), (40, 0), "that says nothing about the word");
        m.wits.scene.microphone = true;
        m.person_typed();
        assert!(until_tapped(&mut m, &far, 40.0).is_none());
        // And if nobody can look it does not keep running there.
        m.wits.scene.microphone = false;
        let mut m = writer(&far);
        keen(&mut m, true);
        m.looked_over(Some(Proof { words: far.to_vec(), total: 1, length: 60, whole: true }));
        let (mut trips, mut was) = (0, false);
        for _ in 0..60 * 40 {
            m.tick(1.0 / 60.0, senses(v(1800.0, 100.0)));
            trips += (m.doing() == "tap" && !was) as u32;
            was = m.doing() == "tap";
            assert!(m.pointing_out().is_none());
        }
        assert!(trips < 2, "{trips} trips");
    }
    #[test]
    fn whether_it_points_words_out_is_up_to_it() {
        let words = [word(700.0, 400.0, 64.0)];
        let tapped = |on: bool| (0..12).filter(|i| {
            let mut m = writer(&words);
            m.rng = Rng::new(100 + i);
            keen(&mut m, on);
            until_tapped(&mut m, &words, 12.0).is_some()
        }).count();
        let (liked, minded) = (tapped(true), tapped(false));
        assert!(liked >= 10 && minded <= 3, "{liked} and {minded} of 12");
    }
    /// Whether it comes to tell them to stop within a while of them clicking about, if `pointer` is where
    /// they are at it.
    fn stops_them(m: &mut Mind, secs: f32, each: impl Fn(&mut Mind)) -> bool {
        m.wits.cross_doubts = 0.0;
        (0..(secs * 60.0) as i32).any(|_| {
            each(m);
            m.tick(1.0 / 60.0, senses(v(1300.0, 300.0)));
            m.doing() == "cross"
        })
    }
    /// Asked for it so many times, and treated for it or carried off.
    fn trained(seed: u32, times: usize, nice: bool) -> Mind {
        let mut m = thinker();
        m.rng = Rng::new(seed);
        let far = senses(v(1300.0, 300.0));
        for _ in 0..times {
            m.stop();
            m.say_stop(far.pointer);
            m.asked_for();
            (0..60 * 4).for_each(|_| m.tick(1.0 / 60.0, far));
            if nice {
                m.treat();
            } else {
                m.pick_up(m.body.pos);
                m.carry_to(v(300.0, 900.0));
                m.put_down(SCREEN);
            }
            (m.fly, m.staying) = (None, 0.0);
            m.close_the_day();
            let (brain, rng) = (m.wits.brain.as_mut().unwrap(), &mut m.rng);
            while brain.learn(rng) {}
        }
        m
    }
    #[test]
    fn being_asked_to_say_stop_and_rewarded_makes_a_habit_of_it() {
        let of_16 = |times, nice| {
            (0..16).filter(|i| {
                let mut m = trained(300 + i, times, nice);
                assert_eq!(m.wits.brain.as_ref().unwrap().stops, Stops { felt: times as u32, ignored: 0, in_vain: if nice { 0 } else { times as u32 } });
                m.wits.since_cross = 1e5;
                stops_them(&mut m, 60.0, |_| {})
            }).count()
        };
        let got = [of_16(0, true), of_16(3, true), of_16(8, true), of_16(8, false)];
        println!("{got:?}");
        assert!(got[0] <= 2 && got[2] >= 14 && got[2] >= got[1] && got[3] <= 1, "{got:?}");
    }
    #[test]
    fn it_only_says_stop_when_that_makes_sense() {
        let keen = || {
            let mut m = trained(9, 10, true);
            m.wits.since_cross = 1e5;
            m
        };
        assert!(stops_them(&mut keen(), 60.0, |_| {}));
        for each in [
            (|m| m.wits.scene.microphone = true) as fn(&mut Mind),
            |m| m.staying = 100.0,
            |m| m.wits.since_key = 1.0,
            |m| m.wits.scene.dragging = true,
            |m| m.wits.since_cross = 100.0,
        ] {
            assert!(!stops_them(&mut keen(), 60.0, each));
        }
        // Once done it leaves them alone for a while, and it breaks off for someone who starts to type.
        let mut m = keen();
        assert!(stops_them(&mut m, 60.0, |_| {}));
        assert_eq!(m.wits.thought.unwrap().deed.name(), "cross");
        m.person_typed();
        m.tick(1.0 / 60.0, senses(v(1300.0, 300.0)));
        assert_ne!(m.doing(), "cross");
        assert!(!stops_them(&mut m, 300.0, |_| {}));
    }
    #[test]
    fn it_gives_up_saying_stop_to_someone_who_does_not() {
        let mut m = trained(9, 10, true);
        m.wits.since_cross = 1e5;
        let mut waits = vec![];
        while waits.len() < CROSS_PATIENCE as usize {
            m.wits.since_cross += 60.0;
            if stops_them(&mut m, 3.0, |_| {}) {
                m.stop();
                m.close_the_day();
                waits.push(m.wits.brain.as_ref().unwrap().stops.in_vain);
                m.wits.since_cross = CROSS_AGAIN_SECS * 2f32.powi(waits.len() as i32 - 1) + 10.0;
                assert!(!stops_them(&mut m, 60.0, |_| {}), "not for longer than the last time");
            }
        }
        assert_eq!(waits, [1, 2, 3, 4]);
    }
    const SEND: Rect = Rect { min: v(1300.0, 700.0), max: v(1380.0, 730.0) };
    /// They wrote something in that program, with a word wrong, and go to that button. Whether it stopped them.
    /// Then they put the word right, or press the button all the same.
    fn send(m: &mut Mind, app: u32, name: &str, heeds: bool, wrong: bool) -> bool {
        m.stop();
        (m.wits.scene.app, m.wits.scene.field) = (app, Some(Rect { min: v(300.0, 300.0), max: v(1200.0, 700.0) }));
        let bad = [word(700.0, 400.0, 64.0)];
        let mut words = &bad[..wrong as usize];
        // It may tap on the word, which is not what this is about.
        m.wits.proofs.doubts = 1e9;
        let at = v(1340.0, 715.0);
        let step = |m: &mut Mind, words: &[Rect], pointer: V, secs: f32| {
            let mut stopped = false;
            for _ in 0..(secs * 60.0) as i32 {
                if m.wants_to_look_over() {
                    m.looked_over(Some(Proof { words: words.to_vec(), total: words.len(), length: 60, whole: true }));
                }
                if m.wants_to_know_button(pointer) {
                    let button = SEND.contains(pointer).then(|| Button { number: crate::buttons::number_of(name).unwrap(), frame: SEND });
                    m.on_button(button);
                }
                m.tick(1.0 / 60.0, senses(pointer));
                stopped |= m.doing() == "cross" && m.body.legs[0].hand.is_some();
            }
            stopped
        };
        m.wits.cross_doubts = 1e9;
        m.wits.proofs.touched();
        step(m, words, v(700.0, 500.0), 13.0);
        let stopped = step(m, words, at, 3.0);
        if heeds {
            words = &[];
            m.wits.proofs.touched();
        } else {
            m.person_clicked(at);
        }
        step(m, words, v(700.0, 500.0), 8.0);
        if stopped {
            m.close_the_day();
            let (brain, rng) = (m.wits.brain.as_mut().unwrap(), &mut m.rng);
            while brain.learn(rng) {}
        }
        stopped
    }
    #[test]
    fn it_finds_out_by_itself_where_a_typo_matters() {
        let mut got = [0; 4];
        let mut first = [0; 2];
        for i in 0..8 {
            let mut m = thinker();
            m.rng = Rng::new(70 + i);
            m.wits.brain.as_mut().unwrap().diligence = 1.0;
            for round in 0..40 {
                // Mail, chat, and another button in mail.
                let mail = send(&mut m, 11, "Send", true, true);
                let chat = send(&mut m, 22, "Send", false, true);
                let bold = send(&mut m, 11, "Bold", false, true);
                if round < 5 {
                    (first[0], first[1]) = (first[0] + mail as i32, first[1] + chat as i32);
                }
                if round >= 30 {
                    (got[0], got[1], got[2]) = (got[0] + mail as i32, got[1] + chat as i32, got[2] + bold as i32);
                    got[3] += send(&mut m, 11, "Send", true, false) as i32;
                }
            }
        }
        println!("at first {first:?} of 40, in the end {got:?} of 80");
        assert!(got[0] >= 70 && got[1] <= 16 && got[2] <= 16 && got[3] == 0, "{first:?} {got:?}");
    }
    #[test]
    fn it_can_be_taught_at_the_button_itself() {
        let mut m = thinker();
        m.wits.scene.field = Some(Rect { min: v(300.0, 300.0), max: v(1200.0, 700.0) });
        m.wits.proofs.doubts = 1e9;
        let at = v(1340.0, 715.0);
        m.looked_over(Some(Proof { words: vec![word(700.0, 400.0, 64.0)], total: 1, length: 60, whole: true }));
        (0..30).for_each(|_| m.tick(1.0 / 60.0, senses(at)));
        m.wits.warn_doubts = 1e9;
        assert!(m.wants_to_know_button(at));
        m.on_button(Some(Button { number: 5, frame: SEND }));
        m.asked_to_stop(at);
        (0..240).for_each(|_| m.tick(1.0 / 60.0, senses(at)));
        m.treat();
        let b = m.wits.brain.as_ref().unwrap();
        assert_eq!(b.diary.latest().next().map(|p| (NAMES[p.deed], p.felt)), Some(("warn", TREATED)));
        let x = m.describe(&Deed::Warn { to: at, button: 5 }, Sight::default(), senses(at));
        assert!(x[..WARN_INPUT].iter().all(|x| *x == 0) && pair_of(&x) == Some(pair(0, 5)));
        // Anywhere else that is the plain sign.
        m.stop();
        m.tick(1.0 / 60.0, senses(v(200.0, 200.0)));
        m.asked_to_stop(v(200.0, 200.0));
        assert!(matches!(m.queue.back(), Some(Act::Cross { warn: false, .. })));
    }
    #[test]
    fn saying_stop_has_nothing_to_do_with_anything_else() {
        let mut m = thinker();
        let there = senses(v(200.0, 200.0));
        m.wits.at_it = 5000.0;
        for deed in [Deed::Stay, Deed::Wave, Deed::Go { to: v(50.0, 50.0), pace: Pace::Dash }, Deed::Tap { to: v(650.0, 470.0), word: word(700.0, 400.0, 64.0) }] {
            assert!(m.describe(&deed, Sight::default(), there)[CROSS_INPUT..].iter().all(|x| *x == 0));
        }
        let x = |told| m.describe(&Deed::Cross { to: v(300.0, 300.0), told }, Sight::default(), there);
        assert!([true, false].iter().all(|told| x(*told)[..CROSS_INPUT].iter().all(|x| *x == 0) && x(*told)[CROSS_INPUT] == 127));
        assert!(x(true)[CROSS_INPUT + 12..].iter().all(|x| *x == 0), "a terminal says nothing");
        assert!(x(false)[CROSS_INPUT + 15..].iter().filter(|x| **x != 0).count() == 1);
    }
    #[test]
    fn pointing_out_words_has_nothing_to_do_with_anything_else() {
        let m = writer(&[word(700.0, 400.0, 64.0)]);
        let there = senses(v(200.0, 200.0));
        for deed in [Deed::Stay, Deed::Wave, Deed::Go { to: v(50.0, 50.0), pace: Pace::Dash }] {
            assert!(m.describe(&deed, Sight::default(), there)[TAP_INPUT..].iter().all(|x| *x == 0));
        }
        let x = m.describe(&Deed::Tap { to: v(650.0, 470.0), word: word(700.0, 400.0, 64.0) }, Sight::default(), there);
        assert!(x[..TAP_INPUT].iter().all(|x| *x == 0) && x[TAP_INPUT] == 127);
    }

    #[test]
    fn telling_has_nothing_to_do_with_anything_else() {
        let mut m = thinker();
        let there = senses(v(200.0, 200.0));
        let all = [Deed::Stay, Deed::Wave, Deed::Go { to: v(50.0, 50.0), pace: Pace::Dash }, Deed::Climb];
        let told = |m: &Mind| all.iter().map(|d| m.describe(d, Sight::default(), there)).collect::<Vec<_>>();
        let before = told(&m);
        m.vitals = Some(PC);
        assert!(told(&m) == before && before.iter().all(|x| x[WEB_INPUT..].iter().all(|x| *x == 0)));
        let x = m.describe(&Deed::Check { to: v(300.0, 300.0), topic: Topic::Cpu }, Sight::default(), there);
        assert!(x[WEB_INPUT..TELL_INPUT].iter().all(|x| *x == 0), "it is no web");
        assert_eq!(x[TELL_INPUT..][..11], [127, 127, 0, 0, 0, 0, 116, 0, 0, 0, 0]);
    }
    #[test]
    fn how_they_take_what_it_told_teaches_it_what_to_tell() {
        let far = v(500.0, 200.0);
        for asked in [false, true] {
            let mut m = thinker();
            m.vitals = Some(Vitals { battery: Some((64, false)), ..PC });
            // It has been around for a while, so it goes by what happens to it.
            for _ in 0..1500 {
                let x = m.describe(&Deed::Stay, Sight::default(), senses(far));
                m.wits.brain.as_mut().unwrap().begin(x);
                m.close_the_day();
            }
            let mut rng = Rng::new(4);
            while m.wits.brain.as_mut().unwrap().learn(&mut rng) {}
            for (topic, words, felt) in [(Topic::Battery, "Battery at 64%", PETTED), (Topic::Cpu, "Processor at 91%. Phew!", MOVED)].repeat(10) {
                m.body.pos = v(900.0, 600.0);
                m.wits.rounds = Rounds::default();
                if asked {
                    assert!(m.check_on_pc(Some(topic), far));
                    m.asked_for();
                } else {
                    let to = m.beside(far);
                    m.wits.musing = Musing::Looking { deeds: vec![Deed::Check { to, topic }], spots: vec![m.body.pos], since: 9.0 };
                    m.decide(senses(far));
                }
                for _ in 0..600 {
                    m.tick(1.0 / 60.0, senses(far));
                    if m.telling().is_some() {
                        break;
                    }
                }
                assert_eq!((m.telling(), m.bubble.as_ref().map(|b| b.0.as_str())), (Some(topic), Some(words)));
                assert!(m.body.pos.dist(far) < 330.0, "{:?}", m.body.pos);
                m.wits.brain.as_mut().unwrap().feel(felt);
                let last = m.wits.brain.as_ref().unwrap().diary.latest().next().map(|p| (NAMES[p.deed], p.felt));
                assert_eq!(last, Some(("check", felt)));
                m.stop();
                m.close_the_day();
            }
            while m.wits.brain.as_mut().unwrap().learn(&mut rng) {}
            let mut tells = [0; TOPICS.len()];
            for _ in 0..500 {
                m.wits.rounds = Rounds::default();
                m.wits.head = (m.wits.head + 1) % HEADS;
                let Some(Deed::Check { topic, .. }) = m.something_to_tell(senses(far)) else { panic!() };
                tells[topic as usize] += 1;
            }
            assert!(tells[Topic::Battery as usize] > 250 && tells[Topic::Cpu as usize] < 25, "asked: {asked}, {tells:?}");
        }
    }

    #[test]
    fn a_hand_that_comes_fast_is_for_what_it_was_doing_before() {
        let far = |_: f32| v(500.0, 200.0);
        let ready = || {
            let mut m = thinker();
            m.wits.musing = Musing::Looking { deeds: vec![Deed::Wave], spots: vec![m.body.pos], since: 9.0 };
            m.decide(senses(v(500.0, 200.0)));
            m.wits.musing = Musing::Rest(30.0);
            stroke(&mut m, 3.0, far);
            m
        };
        let lately = |m: &Mind| m.wits.brain.as_ref().unwrap().diary.latest().map(|p| (NAMES[p.deed], p.felt)).collect::<Vec<_>>();
        let felt = |m: &mut Mind| {
            m.close_the_day();
            m.wits.brain.as_mut().unwrap().take_lessons().iter().map(|l| l.y).filter(|y| *y != 0.0).collect::<Vec<_>>()
        };
        for (secs, rate) in [(1.2, 14.0), (2.6, 5.0)] {
            let mut m = ready();
            // It sees the hand coming and has another idea.
            stroke(&mut m, 0.25, |t| v(500.0 - t * 2000.0, 200.0 - t * 800.0));
            stroke(&mut m, secs, |t| v((t * rate).sin() * 25.0, 0.0));
            assert_eq!(petted(&m), 1);
            let seen = lately(&m);
            assert!(seen.len() > 1 && seen.iter().all(|(deed, f)| *f == if *deed == "wave" { PETTED } else { 0.0 }), "{seen:?}");
            assert_eq!(felt(&mut m), vec![PETTED]);
        }
        // Taken away by a hand like that, too.
        let mut m = ready();
        stroke(&mut m, 0.25, |t| v(500.0 - t * 2000.0, 200.0 - t * 800.0));
        stroke(&mut m, 0.3, |_| v(3.0, 0.0));
        let from = m.body.pos;
        m.pick_up(from);
        for i in 0..90 {
            m.carry_to(from + v(i as f32 * 6.0, 0.0));
            m.tick(1.0 / 60.0, senses(from));
        }
        m.put_down(SCREEN);
        let seen = lately(&m);
        assert!(seen.len() > 1 && seen.iter().all(|(deed, f)| *f == if *deed == "wave" { MOVED } else { 0.0 }), "{seen:?}");
        assert_eq!(felt(&mut m), vec![MOVED]);
    }

    #[test]
    fn it_only_learns_in_company() {
        let mut m = thinker();
        let choices = |m: &Mind| m.wits.brain.as_ref().unwrap().tally.choices;
        stroke(&mut m, 60.0, |_| v(500.0, 200.0));
        let before = choices(&m);
        assert!(before > 3, "made {before} choices in a minute");
        for i in 0..3600 {
            m.tick(1.0 / 60.0, Senses { away: 200.0 + i as f32 / 60.0, ..senses(v(100.0, 100.0)) });
        }
        assert_eq!(choices(&m), before, "nobody there");
        for _ in 0..3600 {
            m.tick(1.0 / 60.0, Senses { fullscreen: true, ..senses(v(100.0, 100.0)) });
        }
        assert_eq!(choices(&m), before, "a film is on");
        m.wits.hidden = true;
        for _ in 0..3600 {
            m.tick(1.0 / 60.0, senses(v(100.0, 100.0)));
        }
        assert_eq!(choices(&m), before, "out of sight");
    }

    #[test]
    fn it_asks_before_it_goes_and_does_not_wait_for_ever() {
        let mut m = thinker();
        let mut asked = 0;
        for _ in 0..7200 {
            if let Some(spots) = m.wits.curious.take() {
                asked += 1;
                assert!(spots.len() <= LOOKS + 1 && spots[0].dist(m.body.pos) < 1.0);
                assert!(spots[1..].iter().all(|p| SCREEN.contains(*p)));
                // Every other question is never answered.
                if asked % 2 == 0 {
                    m.saw(vec![Sight { kind: Kind::Text, focused: false }; spots.len()]);
                }
            }
            m.tick(1.0 / 60.0, senses(v(200.0, 900.0)));
        }
        assert!(asked > 8, "asked {asked} times in two minutes");
        assert!(m.wits.brain.as_ref().unwrap().tally.choices >= asked - 1);
    }

    #[test]
    fn typing_at_its_feet_makes_it_think_again() {
        let mut m = thinker();
        stroke(&mut m, 8.0, |_| v(500.0, 200.0));
        m.abandon();
        m.wits.since_startled = 9.0;
        m.wits.musing = Musing::Rest(10.0);
        let here = m.body.pos;
        m.wits.scene.caret = Some(here + v(10.0, 0.0));
        m.wits.scene.field = Some(Rect { min: here - v(200.0, 20.0), max: here + v(200.0, 20.0) });
        for _ in 0..3 {
            m.person_typed();
        }
        m.tick(1.0 / 60.0, senses(here + v(500.0, 200.0)));
        m.tick(1.0 / 60.0, senses(here + v(500.0, 200.0)));
        assert!(matches!(m.wits.musing, Musing::Looking { .. }));
    }
}
