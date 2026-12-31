//! The button under the pointer, while there is something misspelled in what is being written, and what
//! became of stopping someone there. A button is only known by a number made from what it is called.
use crate::mind::Rect;
use crate::spelling::{Outcome, Proof};
use crate::vec2::V;

/// A number for a button that is called this, the same every time. It cannot be turned back into the name.
/// Counts and shortcuts in it, which come and go, make no difference.
pub fn number_of(name: &str) -> Option<u32> {
    let letters = name.split('(').next()?.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).take(40);
    let mut bytes = [0u8; 4];
    let (n, hash) = letters.fold((0, 0x811c_9dc5u32), |(n, h), c| (n + 1, c.encode_utf8(&mut bytes).bytes().fold(h, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))));
    (n > 0).then_some(hash)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button {
    pub number: u32,
    pub frame: Rect,
}

/// Seconds after which it no longer has to do with the stopping if a word is put right.
const LONG_AGO: f32 = 30.0;
/// Seconds between two questions about what is there.
const BETWEEN: f32 = 0.2;

struct Warning {
    button: Rect,
    app: u32,
    total: usize,
    length: usize,
    /// How long ago they were told.
    secs: Option<f32>,
    gone: bool,
    asked: bool,
}

#[derive(Default)]
pub(crate) struct Buttons {
    pub under: Option<Button>,
    /// Whether it has made up its mind about that one.
    pub weighed: bool,
    asked_at: Option<V>,
    since_asked: f32,
    warning: Option<Warning>,
}
impl Buttons {
    pub fn tick(&mut self, dt: f32, pointer: V, app: u32) -> Option<Outcome> {
        self.since_asked += dt;
        if self.under.is_some_and(|b| !b.frame.contains(pointer)) {
            self.under = None;
        }
        if self.asked_at.is_some_and(|at| at.dist(pointer) > 3.0) && self.under.is_none() {
            self.asked_at = None;
        }
        let w = self.warning.as_mut()?;
        w.secs.iter_mut().for_each(|s| *s += dt);
        let over = w.app != app || w.secs.is_some_and(|s| s > LONG_AGO);
        over.then(|| self.settle(Outcome::Unclear)).flatten()
    }
    /// Whether somebody should tell what the pointer is on, with `is`.
    pub fn curious(&mut self, pointer: V) -> bool {
        let ask = self.under.is_none() && self.asked_at.is_none() && self.since_asked > BETWEEN;
        if ask {
            (self.asked_at, self.since_asked) = (Some(pointer), 0.0);
        }
        ask
    }
    pub fn is(&mut self, button: Option<Button>) {
        // The pointer may be elsewhere by now.
        self.under = button.filter(|b| self.asked_at.is_some_and(|at| b.frame.contains(at)));
        self.weighed = false;
    }
    pub fn set_out(&mut self, button: Rect, app: u32, total: usize, length: usize, asked: bool) {
        self.warning = Some(Warning { button, app, total, length, secs: None, gone: false, asked });
    }
    /// They have been told.
    pub fn told(&mut self) {
        self.warning.iter_mut().for_each(|w| _ = w.secs.get_or_insert(0.0));
    }
    pub fn waiting(&self) -> bool {
        self.warning.is_some()
    }
    pub fn clicked(&mut self, at: V) -> Option<Outcome> {
        let anyway = self.warning.as_ref().is_some_and(|w| w.button.contains(at));
        let told = self.warning.as_ref().is_some_and(|w| w.secs.is_some());
        // Whoever was quicker than the spider has not been told anything.
        anyway.then(|| self.settle(if told { Outcome::Left } else { Outcome::Unclear })).flatten()
    }
    /// The text as it is now. The second value asks for another look, to be sure.
    pub fn looked(&mut self, page: Option<&Proof>) -> (Option<Outcome>, bool) {
        let (Some(w), Some(p)) = (&mut self.warning, page) else { return (None, false) };
        if w.secs.is_none() {
            return (None, false);
        }
        if p.length * 2 < w.length {
            // Sent some other way, or all of it thrown away.
            let how = if w.length < 12 { Outcome::Unclear } else { Outcome::Left };
            return (self.settle(how), false);
        }
        let gone = p.total < w.total;
        if gone && w.gone {
            return (self.settle(Outcome::Fixed), false);
        }
        w.gone = gone;
        (None, gone)
    }
    fn settle(&mut self, how: Outcome) -> Option<Outcome> {
        let w = self.warning.take()?;
        // They wanted to be stopped, to teach it. Then going on says nothing.
        Some(if w.asked && how == Outcome::Left { Outcome::Unclear } else { how })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec2::v;

    const SEND: Rect = Rect { min: v(100.0, 100.0), max: v(180.0, 130.0) };
    fn page(total: usize, length: usize) -> Proof {
        Proof { words: vec![], total, length, whole: true }
    }
    fn told(asked: bool) -> Buttons {
        let mut b = Buttons::default();
        b.set_out(SEND, 1, 2, 40, asked);
        b.told();
        b
    }

    #[test]
    fn a_name_is_only_a_number() {
        assert_eq!(number_of("Send"), number_of(" send \u{202a}(Ctrl-Enter)\u{202c}"));
        assert_eq!(number_of("Reply 3"), number_of("Reply 12"));
        assert_ne!(number_of("Send"), number_of("Save"));
        assert_eq!((number_of("12"), number_of("")), (None, None));
    }
    #[test]
    fn it_asks_once_for_every_place_the_pointer_rests() {
        let mut b = Buttons::default();
        let at = v(120.0, 110.0);
        b.tick(1.0, at, 1);
        assert!(b.curious(at));
        b.tick(1.0, at, 1);
        assert!(!b.curious(at));
        b.is(Some(Button { number: 7, frame: SEND }));
        b.tick(1.0, v(170.0, 120.0), 1);
        assert!(b.under.is_some() && !b.curious(v(170.0, 120.0)));
        b.tick(1.0, v(300.0, 120.0), 1);
        assert!(b.under.is_none() && b.curious(v(300.0, 120.0)));
    }
    #[test]
    fn it_can_tell_heeding_it_from_going_on() {
        let mut b = told(false);
        assert_eq!(b.clicked(v(500.0, 500.0)), None);
        assert_eq!(b.clicked(v(120.0, 110.0)), Some(Outcome::Left));
        assert_eq!(told(true).clicked(v(120.0, 110.0)), Some(Outcome::Unclear));
        let mut b = told(false);
        assert_eq!(b.looked(Some(&page(1, 40))), (None, true));
        assert_eq!(b.looked(Some(&page(1, 40))), (Some(Outcome::Fixed), false));
        assert_eq!(told(false).looked(Some(&page(0, 0))), (Some(Outcome::Left), false), "sent with a key");
        assert_eq!(told(false).tick(31.0, v(0.0, 0.0), 1), Some(Outcome::Unclear));
        assert_eq!(told(false).tick(0.1, v(0.0, 0.0), 2), Some(Outcome::Unclear));
        let mut late = Buttons::default();
        late.set_out(SEND, 1, 2, 40, false);
        assert_eq!(late.clicked(v(120.0, 110.0)), Some(Outcome::Unclear));
    }
}
