//! Misspelled words: where there are any, which it has pointed out, and what became of that.
//! All it ever knows of a word is where the squiggle under it is and how long. That is enough to tap
//! on it, and to recognise one it had better leave alone.
use crate::mind::Rect;
use crate::vec2::V;

/// What there is to see in the box that is being written in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proof {
    /// The misspelled words in sight.
    pub words: Vec<Rect>,
    /// How many there are, in sight or not.
    pub total: usize,
    /// How many letters have been written, going no further than `COUNTED`.
    pub length: usize,
    /// All of the text was looked at.
    pub whole: bool,
}
/// Enough letters to tell that most of them are gone.
pub const COUNTED: usize = 60;

/// What came of pointing out a word.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Fixed,
    /// It is still there after a good while, or was sent as it is.
    Left,
    Unclear,
}

/// Seconds after the last key or click before it looks, and before it looks once more, since the
/// squiggles may come late.
const LOOKS_AFTER: [f32; 2] = [0.9, 3.5];
const BETWEEN_LOOKS: f32 = 1.2;
/// Seconds the person has to be at it with a word still there for that to mean they want it so.
const LEFT_SECS: f32 = 40.0;
/// Words left alone that it remembers. They are only known by their size, so with too many of them
/// it would take others for one of these.
const LET_BE: usize = 24;

struct Waiting {
    word: Rect,
    /// Words just as long, and all of them, when it was pointed out.
    alike: usize,
    total: usize,
    length: usize,
    /// It has been tapped on, so long ago.
    secs: Option<f32>,
    /// It was gone when it last looked.
    gone: bool,
}

#[derive(Default)]
pub(crate) struct Proofs {
    app: u32,
    page: Option<Proof>,
    waiting: Option<Waiting>,
    /// By program and size.
    let_be: Vec<(u32, V)>,
    /// Looks still to take, and how long since the text may have changed and since it last looked.
    owed: usize,
    since_touch: f32,
    since_look: f32,
    /// Whether there has been an answer since it wanted to be sure.
    sure: bool,
    /// Seconds before it thinks about tapping again.
    pub doubts: f32,
}

fn size(r: &Rect) -> V {
    r.max - r.min
}
/// Edges are rounded to whole pixels, so the same word is not always quite as long.
fn same_size(a: V, b: V) -> bool {
    (a.x - b.x).abs() < 1.6 && (a.y - b.y).abs() < 1.6
}
fn alike(words: &[Rect], as_this: V) -> usize {
    words.iter().filter(|w| same_size(size(w), as_this)).count()
}

impl Proofs {
    /// The text may be different now, or somewhere else.
    pub fn touched(&mut self) {
        self.since_touch = 0.0;
        self.owed = LOOKS_AFTER.len();
    }
    pub fn tick(&mut self, dt: f32, app: u32, at_work: bool, on_its_way: bool) -> Option<Outcome> {
        self.since_touch += dt;
        self.since_look += dt;
        self.doubts -= dt;
        if app != self.app {
            self.app = app;
            self.page = None;
            self.touched();
            return self.settle(Outcome::Unclear);
        }
        match &mut self.waiting.as_mut()?.secs {
            None if on_its_way => None,
            None => {
                // Something came up, or the word is not where it was. That needs a fresh look.
                self.page = None;
                self.touched();
                self.settle(Outcome::Unclear)
            }
            Some(secs) => {
                *secs += if at_work { dt } else { 0.0 };
                if *secs < LEFT_SECS {
                    return None;
                }
                let still = self.page.as_ref().is_some_and(|p| p.whole && self.waiting.as_ref().is_some_and(|w| alike(&p.words, size(&w.word)) >= w.alike));
                self.settle(if still { Outcome::Left } else { Outcome::Unclear })
            }
        }
    }
    /// Whether somebody should have a look at the text for it.
    pub fn curious(&mut self) -> bool {
        let due = self.owed > 0 && self.since_touch > LOOKS_AFTER[LOOKS_AFTER.len() - self.owed] && self.since_look > BETWEEN_LOOKS;
        if due {
            self.owed -= 1;
            self.since_look = 0.0;
        }
        due
    }
    /// It wants to be sure before it taps.
    pub fn look_again(&mut self) {
        (self.owed, self.since_touch, self.since_look, self.sure) = (1, 1e3, 1e3, false);
    }
    /// Whether the word is still where it was, once there is an answer to that.
    pub fn seen_again(&self, word: &Rect) -> Option<bool> {
        let there = |w: &Rect| w.min.dist(word.min) < 6.0 && same_size(size(w), size(word));
        self.sure.then(|| self.page.as_ref().is_some_and(|p| p.words.iter().any(there)))
    }
    /// Somebody had that look. None if there is nothing to look at, or no telling.
    pub fn looked(&mut self, page: Option<Proof>) -> Option<Outcome> {
        self.sure = true;
        self.page = page;
        let (Some(w), Some(p)) = (&mut self.waiting, &self.page) else { return None };
        w.secs?;
        if p.length * 2 < w.length {
            // Gone with all the rest: sent, most likely. Of a word or two there is no telling.
            let how = if w.length < 12 { Outcome::Unclear } else { Outcome::Left };
            return self.settle(how);
        }
        // While a line is being checked anew there are no squiggles in it for a moment, so it takes two
        // looks to be sure.
        let gone = alike(&p.words, size(&w.word)) < w.alike && p.total < w.total;
        if gone && w.gone {
            return self.settle(Outcome::Fixed);
        }
        w.gone = gone;
        if gone {
            (self.owed, self.since_touch) = (1, 1e3);
        }
        None
    }
    fn settle(&mut self, how: Outcome) -> Option<Outcome> {
        let w = self.waiting.take()?;
        if how == Outcome::Left {
            self.let_be.push((self.app, size(&w.word)));
            if self.let_be.len() > LET_BE {
                self.let_be.remove(0);
            }
        }
        Some(how)
    }
    fn to_point_out(&self) -> impl Iterator<Item = &Rect> {
        let here = self.app;
        self.page.iter().flat_map(|p| &p.words).filter(move |w| !self.let_be.iter().any(|(app, s)| *app == here && same_size(*s, size(w))))
    }
    /// The nearest misspelled word it has not been told to let be, unless it is still waiting to see
    /// what comes of the last one.
    pub fn next(&self, from: V) -> Option<Rect> {
        let far = |w: &Rect| ((w.min + w.max) * 0.5).dist(from);
        self.to_point_out().filter(|_| self.waiting.is_none()).min_by(|a, b| far(a).total_cmp(&far(b))).copied()
    }
    pub fn left_over(&self) -> usize {
        self.to_point_out().count()
    }
    pub fn words(&self) -> &[Rect] {
        self.page.as_ref().map_or(&[], |p| &p.words)
    }
    pub fn in_sight(&self) -> Option<usize> {
        self.page.as_ref().map(|p| p.words.len())
    }
    /// It is off to tap on this one.
    pub fn set_out(&mut self, word: Rect) {
        let (total, length) = self.page.as_ref().map_or((0, 0), |p| (p.total, p.length));
        self.waiting = Some(Waiting { word, alike: alike(self.words(), size(&word)), total, length, secs: None, gone: false });
    }
    /// It tapped on it. What was in the text when it set out may have changed on the way.
    pub fn tapped(&mut self) {
        if let Some(w) = self.waiting.take() {
            self.set_out(w.word);
            self.waiting.iter_mut().for_each(|w| w.secs = Some(0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec2::v;

    fn word(x: f32, long: f32) -> Rect {
        Rect { min: v(x, 100.0), max: v(x + long, 122.0) }
    }
    fn page(words: &[Rect], length: usize) -> Option<Proof> {
        Some(Proof { words: words.to_vec(), total: words.len(), length, whole: true })
    }
    /// Has just tapped on the first of these words.
    fn waiting(words: &[Rect], length: usize) -> Proofs {
        let mut p = Proofs::default();
        assert_eq!(p.looked(page(words, length)), None);
        p.set_out(words[0]);
        p.tapped();
        p
    }

    #[test]
    fn it_can_tell_fixing_from_leaving_and_sending() {
        let (a, b) = (word(10.0, 64.0), word(200.0, 71.0));
        // Still there, only further along.
        let mut p = waiting(&[a, b], 40);
        assert_eq!(p.looked(page(&[word(90.0, 65.0), b], 48)), None);
        assert!(p.next(v(0.0, 0.0)).is_none(), "one at a time");
        // One look could be too soon after the last key.
        assert_eq!(p.looked(page(&[b], 48)), None);
        assert_eq!(p.looked(page(&[word(90.0, 65.0), b], 48)), None);
        assert_eq!(p.looked(page(&[b], 48)), None);
        assert_eq!(p.looked(page(&[b], 48)), Some(Outcome::Fixed));
        assert_eq!(p.next(v(0.0, 0.0)), Some(b));
        // Sent as it was.
        let mut p = waiting(&[a, b], 40);
        assert_eq!(p.looked(page(&[], 1)), Some(Outcome::Left));
        // A word out of sight is not a word less.
        let mut p = waiting(&[a, b], 40);
        assert_eq!(p.looked(Some(Proof { words: vec![b], total: 2, length: 40, whole: true })), None);
        // Neither the box nor the program being gone says anything.
        assert_eq!(p.looked(None), None);
        assert_eq!(p.tick(0.1, 9, true, false), Some(Outcome::Unclear));
    }

    #[test]
    fn a_word_that_stays_is_let_be_in_that_program() {
        let (a, b) = (word(10.0, 64.0), word(200.0, 71.0));
        let mut p = waiting(&[a, b], 40);
        // Time only counts while they are at it.
        assert_eq!(p.tick(1000.0, 0, false, false), None);
        assert_eq!(p.tick(LEFT_SECS - 1.0, 0, true, false), None);
        assert_eq!(p.tick(2.0, 0, true, false), Some(Outcome::Left));
        assert_eq!(p.next(v(0.0, 100.0)), Some(b));
        assert_eq!(p.left_over(), 1);
        // The same word in the next message, and in some other program.
        p.looked(page(&[word(500.0, 64.0)], 12));
        assert!(p.next(v(0.0, 100.0)).is_none());
        p.tick(0.1, 7, true, false);
        p.looked(page(&[word(500.0, 64.0)], 12));
        assert!(p.next(v(0.0, 100.0)).is_some());
    }

    #[test]
    fn it_looks_after_a_pause_and_once_more() {
        let mut p = Proofs::default();
        let looks = |p: &mut Proofs, secs: f32, typing: bool| {
            (0..(secs * 10.0) as i32).filter(|_| {
                if typing {
                    p.touched();
                }
                p.tick(0.1, 0, true, false);
                p.curious()
            }).count()
        };
        assert_eq!(looks(&mut p, 20.0, true), 0);
        assert_eq!(looks(&mut p, 2.0, false), 1);
        assert_eq!(looks(&mut p, 60.0, false), 1);
        // And right away if it is about to tap.
        p.look_again();
        assert!(p.curious() && p.seen_again(&word(1.0, 9.0)).is_none());
        p.looked(page(&[word(1.0, 9.0)], 5));
        assert_eq!((p.seen_again(&word(1.0, 9.0)), p.seen_again(&word(40.0, 9.0))), (Some(true), Some(false)));
    }
}
