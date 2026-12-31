//! What happened lately: the last few things it chose to do and how each was taken, how it has
//! been treated over the last minutes and hours, and where. The brain's lessons shape its taste
//! slowly; this is what lets it notice that it has waved three times for nothing.
use crate::brain::{Reader, FORGOTTEN, MOVED};
use crate::vec2::{v, V};
use std::collections::VecDeque;

/// Everything it can choose to do, by the number the diary knows it by. New ones go at the end.
pub const NAMES: [&str; DEEDS] = ["stay", "sneak", "stroll", "dash", "wave", "hop", "stalk", "climb", "clean", "hang", "weave", "check", "tap", "cross", "warn"];
pub const DEEDS: usize = 15;
pub(crate) const WEAVE: usize = 10;
pub(crate) const CHECK: usize = 11;
pub(crate) const TAP: usize = 12;
pub(crate) const CROSS: usize = 13;
pub(crate) const WARN: usize = 14;
/// How many of them there were when `notes` was laid out. Those since are told of at its end, up to
/// `LAID_OUT`; of any newer ones it only says that there was something and how it was taken.
const FIRST: usize = 10;
const LAID_OUT: usize = 11;
/// How many past deeds it looks back on one by one.
const SHOWN: usize = 4;
/// More are kept, because the person may take a while to respond.
const KEPT: usize = 12;
const MARKS: usize = 24;
/// Half-lives in seconds of "lately" and of "today".
const SPANS: [f32; 2] = [420.0, 7200.0];
/// Half-life of what it remembers about a place.
const PLACE_SECS: f32 = 3600.0;
/// Numbers `notes` makes.
pub const NOTES: usize = SHOWN * (FIRST + 2) + 4 + 5 + 4 + SHOWN * (LAID_OUT - FIRST);

#[derive(Clone, Copy, Debug)]
pub struct Past {
    pub deed: usize,
    pub at: V,
    pub since_begin: f32,
    pub since_end: Option<f32>,
    pub felt: f32,
    /// It was told to and nobody has responded, so it does not count as something it did.
    asked: bool,
}
#[derive(Clone, Copy, Debug)]
struct Mark {
    at: V,
    what: f32,
    ago: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Diary {
    /// Newest first.
    past: VecDeque<Past>,
    marks: VecDeque<Mark>,
    /// How often it did each lately, how that went lately and today, and how long since.
    times: [f32; DEEDS],
    went: [[f32; DEEDS]; 2],
    since: [f32; DEEDS],
    /// Being liked and disliked over both spans, a move counting as 1.
    good: [f32; 2],
    bad: [f32; 2],
    /// Things it did since anybody last responded.
    ignored: f32,
}

/// Between -1 and 1, with being moved once as far down as being petted once is up.
fn taste(felt: f32) -> f32 {
    if felt < 0.0 { -felt / MOVED } else { felt }.clamp(-1.0, 1.0)
}
/// 0 for none, 1 for `full` or more.
fn some(n: f32, full: f32) -> f32 {
    ((1.0 + n).ln() / (1.0 + full).ln()).min(1.0)
}

impl Diary {
    pub(crate) fn begin(&mut self, deed: usize, at: V) {
        self.start(deed, at, false);
        // Never done is as good as long ago.
        self.since[deed] = 1e-3;
        self.times[deed] += 1.0;
        // Webs are for when there is nobody to respond.
        if deed != 0 && deed != WEAVE {
            self.ignored += 1.0;
        }
    }
    /// Something it was asked to do.
    pub(crate) fn begin_asked(&mut self, deed: usize, at: V) {
        self.start(deed, at, true);
    }
    fn start(&mut self, deed: usize, at: V, asked: bool) {
        self.end();
        self.past.push_front(Past { deed, at, since_begin: 0.0, since_end: None, felt: 0.0, asked });
        self.past.truncate(KEPT);
    }
    /// Newest first, without what it was told to do for nothing.
    fn counted(&self) -> impl Iterator<Item = &Past> {
        self.past.iter().filter(|p| !p.asked)
    }
    pub(crate) fn end(&mut self) {
        if let Some(p) = self.past.front_mut() {
            p.since_end.get_or_insert(0.0);
        }
    }
    pub(crate) fn feel(&mut self, what: f32, ago: f32) {
        // Unlike the brain's lessons this names one deed, or whatever it had been doing to no avail
        // would seem to have helped.
        if let Some(p) = self.at(ago).map(|i| &mut self.past[i]) {
            p.felt += what;
            if std::mem::take(&mut p.asked) {
                self.times[p.deed] += 1.0;
                self.since[p.deed] = p.since_begin.max(1e-3);
            }
            self.went.iter_mut().for_each(|w| w[p.deed] += what);
        }
        for span in 0..2 {
            if what > 0.0 { self.good[span] += what } else { self.bad[span] += what / MOVED }
        }
        self.ignored = 0.0;
    }
    /// What became of the last web it spun or word it pointed out, which is not something the person said.
    pub(crate) fn fared(&mut self, deed: usize, what: f32) {
        if let Some(p) = self.past.iter_mut().find(|p| p.deed == deed) {
            p.felt += what;
        }
        self.went.iter_mut().for_each(|w| w[deed] += what);
    }
    /// This is where the person liked or disliked it.
    pub(crate) fn mark(&mut self, at: V, what: f32) {
        self.marks.push_front(Mark { at, what, ago: 0.0 });
        self.marks.truncate(MARKS);
    }
    /// Which of its deeds it was at so many seconds back, or had last been at.
    fn at(&self, ago: f32) -> Option<usize> {
        self.past.iter().position(|p| p.since_begin >= ago).filter(|i| self.past[*i].since_end.unwrap_or(0.0) < ago + FORGOTTEN)
    }
    /// Where it was then, or was off to.
    pub(crate) fn place(&self, ago: f32) -> Option<V> {
        self.at(ago).map(|i| self.past[i].at)
    }
    pub(crate) fn tick(&mut self, dt: f32) {
        for p in &mut self.past {
            p.since_begin += dt;
            if let Some(t) = &mut p.since_end {
                *t += dt;
            }
        }
        self.marks.iter_mut().for_each(|m| m.ago += dt);
        self.since.iter_mut().filter(|t| **t > 0.0).for_each(|t| *t += dt);
        let fade = SPANS.map(|half| 0.5f32.powf(dt / half));
        self.times.iter_mut().for_each(|x| *x *= fade[0]);
        for (span, f) in fade.into_iter().enumerate() {
            self.went[span].iter_mut().chain([&mut self.good[span], &mut self.bad[span]]).for_each(|x| *x *= f);
        }
    }

    /// All of it that bears on doing `deed` at `to`, in units of a body `s` big. Without a past
    /// every one of these is 0.
    pub(crate) fn notes(&self, deed: usize, to: V, here: V, s: f32) -> [f32; NOTES] {
        let mut out = [0.0; NOTES];
        const SUMS: usize = SHOWN * (FIRST + 2);
        const NEWER: usize = SUMS + 13;
        for (i, p) in self.counted().take(SHOWN).enumerate() {
            let slot = i * (FIRST + 2);
            if p.deed < LAID_OUT {
                out[if p.deed < FIRST { slot + p.deed } else { NEWER + i * (LAID_OUT - FIRST) + p.deed - FIRST }] = 1.0;
            }
            out[slot + FIRST] = (-p.since_begin / 90.0).exp();
            out[slot + FIRST + 1] = taste(p.felt);
        }
        let near = |at: V, liked: bool| -> f32 {
            let of = self.marks.iter().filter(|m| (m.what > 0.0) == liked);
            of.map(|m| taste(m.what).abs() * (-m.at.dist(at) / (150.0 * s)).exp() * 0.5f32.powf(m.ago / PLACE_SECS)).sum::<f32>().min(1.0)
        };
        let since = self.since[deed];
        out[SUMS..NEWER].copy_from_slice(&[
            some(self.times[deed], 8.0),
            taste(self.went[0][deed]),
            taste(self.went[1][deed]),
            if since > 0.0 { (-since / 180.0).exp() } else { 0.0 },
            some(self.good[0], 4.0),
            some(self.good[1], 10.0),
            some(self.bad[0], 4.0),
            some(self.bad[1], 12.0),
            some(self.ignored, 40.0),
            near(to, true),
            near(to, false),
            near(here, true),
            near(here, false),
        ]);
        out
    }
    /// The last few things it did, newest first.
    pub fn latest(&self) -> impl Iterator<Item = &Past> {
        self.counted().take(SHOWN)
    }
    pub fn ignored(&self) -> u32 {
        self.ignored as u32
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>, now: u64) {
        out.extend(now.to_le_bytes());
        for n in [DEEDS, self.counted().count(), self.marks.len()] {
            out.extend((n as u32).to_le_bytes());
        }
        let past = self.counted().flat_map(|p| [p.deed as f32, p.at.x, p.at.y, p.since_begin, p.since_end.unwrap_or(0.0), p.felt]);
        let marks = self.marks.iter().flat_map(|m| [m.at.x, m.at.y, m.what, m.ago]);
        let sums = self.times.iter().chain(self.went.iter().flatten()).chain(&self.since).chain(&self.good).chain(&self.bad).chain([&self.ignored]).copied();
        out.extend(past.chain(marks).chain(sums).flat_map(f32::to_le_bytes));
    }
    /// What was written, aged by the time that has passed since.
    pub(crate) fn read(r: &mut Reader, now: u64) -> Option<Diary> {
        let then = r.u32()? as u64 | (r.u32()? as u64) << 32;
        let [deeds, past, marks] = [r.u32()? as usize, r.u32()? as usize, r.u32()? as usize];
        // It may be from when there were fewer things to do.
        if deeds > DEEDS || past > KEPT || marks > MARKS {
            return None;
        }
        let mut d = Diary::default();
        for _ in 0..past {
            let deed = r.f32()? as usize;
            d.past.push_back(Past { deed: (deed < DEEDS).then_some(deed)?, at: v(r.f32()?, r.f32()?), since_begin: r.f32()?, since_end: Some(r.f32()?), felt: r.f32()?, asked: false });
        }
        for _ in 0..marks {
            d.marks.push_back(Mark { at: v(r.f32()?, r.f32()?), what: r.f32()?, ago: r.f32()? });
        }
        let [lately, today] = &mut d.went;
        let each = [&mut d.times, lately, today, &mut d.since];
        for x in each.into_iter().flat_map(|a| &mut a[..deeds]).chain(&mut d.good).chain(&mut d.bad).chain([&mut d.ignored]) {
            *x = r.f32()?;
        }
        d.tick(now.saturating_sub(then) as f32);
        Some(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::PETTED;

    const WAVE: usize = 4;
    const HANG: usize = 9;
    fn of(d: &Diary, deed: usize, to: V) -> [f32; 13] {
        d.notes(deed, to, v(900.0, 900.0), 1.0)[SHOWN * (FIRST + 2)..][..13].try_into().unwrap()
    }

    #[test]
    fn a_blank_diary_says_nothing() {
        assert!((0..DEEDS).all(|i| Diary::default().notes(i, v(1.0, 2.0), v(3.0, 4.0), 1.0).iter().all(|x| *x == 0.0)));
    }

    #[test]
    fn it_notices_repeats_that_get_it_nothing() {
        let mut d = Diary::default();
        for _ in 0..3 {
            d.begin(WAVE, v(0.0, 0.0));
            d.tick(8.0);
        }
        let (wave, hang) = (of(&d, WAVE, V::default()), of(&d, HANG, V::default()));
        assert!(wave[0] > 0.6 && wave[1] == 0.0 && wave[3] > 0.9, "{wave:?}");
        assert!(hang[0] == 0.0 && hang[3] == 0.0 && wave[8] > 0.0);
        assert_eq!(d.ignored(), 3);
        // Petted after the next one: that gets all the credit.
        d.begin(HANG, v(0.0, 0.0));
        d.tick(2.0);
        d.feel(PETTED, 0.0);
        assert!(of(&d, HANG, V::default())[1] == 1.0 && of(&d, WAVE, V::default())[1] == 0.0);
        assert_eq!((d.ignored(), d.latest().map(|p| p.deed).collect::<Vec<_>>()), (0, vec![HANG, WAVE, WAVE, WAVE]));
        // An hour later that is no longer lately, but still today.
        d.end();
        d.tick(3600.0);
        let hang = of(&d, HANG, V::default());
        assert!(hang[0] < 0.01 && hang[1] < 0.01 && hang[2] > 0.6 && hang[3] < 0.01, "{hang:?}");
    }

    #[test]
    fn what_it_began_since_is_not_what_they_mean() {
        let taken = |rest: f32| {
            let mut d = Diary::default();
            d.begin(HANG, V::default());
            d.tick(9.0);
            d.begin(WAVE, V::default());
            d.tick(rest);
            d.feel(PETTED, 1.0);
            d.latest().map(|p| p.felt).collect::<Vec<_>>()
        };
        assert_eq!((taken(0.5), taken(1.5)), (vec![0.0, 1.0], vec![1.0, 0.0]));
        // What is long over has nothing to do with it.
        let mut d = Diary::default();
        d.begin(WAVE, V::default());
        d.feel(PETTED, 0.0);
        d.end();
        d.tick(FORGOTTEN + 5.0);
        d.feel(PETTED, 0.0);
        assert_eq!(d.latest().next().unwrap().felt, 1.0);
    }

    #[test]
    fn a_trick_on_demand_goes_unmentioned_unless_it_was_taken_somehow() {
        let mut d = Diary::default();
        d.begin(1, V::default());
        d.tick(5.0);
        d.begin_asked(HANG, V::default());
        d.tick(4.0);
        let deeds = |d: &Diary| d.latest().map(|p| (p.deed, p.felt)).collect::<Vec<_>>();
        assert_eq!((deeds(&d), d.ignored(), of(&d, HANG, V::default())[0]), (vec![(1, 0.0)], 1, 0.0));
        let mut bytes = vec![];
        d.write(&mut bytes, 0);
        assert_eq!(deeds(&Diary::read(&mut Reader(&bytes), 0).unwrap()), vec![(1, 0.0)]);
        d.feel(PETTED, 0.0);
        assert_eq!((deeds(&d), d.ignored()), (vec![(HANG, 1.0), (1, 0.0)], 0));
        assert!(of(&d, HANG, V::default())[0] > 0.0 && of(&d, HANG, V::default())[1] == 1.0);
    }

    #[test]
    fn it_remembers_where_it_was_not_wanted() {
        let mut d = Diary::default();
        let (bad, good) = (v(300.0, 300.0), v(1500.0, 200.0));
        d.mark(bad, MOVED);
        d.mark(good, PETTED);
        let [there, by, liked] = [bad, bad + v(100.0, 0.0), good].map(|at| of(&d, 1, at));
        assert!(there[10] > 0.95 && (0.3..0.8).contains(&by[10]) && liked[10] < 0.01, "{there:?} {by:?} {liked:?}");
        assert!(liked[9] > 0.95 && there[9] < 0.01);
        d.tick(6.0 * 3600.0);
        assert!(of(&d, 1, bad)[10] < 0.05, "forgiven by evening");
    }

    #[test]
    fn what_was_noted_before_it_could_choose_to_weave_still_reads_the_same() {
        let mut d = Diary::default();
        for deed in [WAVE, HANG, WEAVE, 1] {
            d.begin(deed, V::default());
            d.tick(4.0);
        }
        let notes = d.notes(WAVE, V::default(), V::default(), 1.0);
        // Newest first, twelve numbers each: which of the first ten it was, how long ago, how it went.
        let which: Vec<Vec<usize>> = notes[..48].chunks(12).map(|c| (0..10).filter(|i| c[*i] == 1.0).collect()).collect();
        assert_eq!(which, [vec![1], vec![], vec![HANG], vec![WAVE]]);
        assert!(notes[..48].chunks(12).all(|c| c[10] > 0.8 && c[11] == 0.0));
        assert_eq!((&notes[61..], NOTES), (&[0.0, 1.0, 0.0, 0.0][..], 65));
        assert_eq!(d.ignored(), 3, "there is nobody to respond to a web");
        d.fared(WEAVE, 0.1);
        assert_eq!(d.latest().map(|p| p.felt).collect::<Vec<_>>(), [0.0, 0.1, 0.0, 0.0]);
        assert_eq!(d.ignored(), 3);

        // One written when there were ten things to do.
        let mut d = Diary::default();
        d.begin(HANG, v(7.0, 8.0));
        d.feel(PETTED, 0.0);
        d.mark(v(7.0, 8.0), PETTED);
        d.end();
        let mut now = vec![];
        d.write(&mut now, 50);
        let mut old = now[..8].to_vec();
        old.extend(10u32.to_le_bytes());
        old.extend(&now[12..20 + 6 * 4 + 4 * 4]);
        let sums = &now[20 + 6 * 4 + 4 * 4..];
        for i in 0..4 {
            old.extend(&sums[i * DEEDS * 4..][..FIRST * 4]);
        }
        old.extend(&sums[4 * DEEDS * 4..]);
        assert_eq!(now.len() - old.len(), 4 * 4 * (DEEDS - FIRST));
        let again = Diary::read(&mut Reader(&old), 50).unwrap();
        assert_eq!(again.notes(HANG, v(7.0, 8.0), V::default(), 1.0), d.notes(HANG, v(7.0, 8.0), V::default(), 1.0));
    }

    #[test]
    fn it_comes_back_from_disk_as_much_older_as_the_time_that_passed() {
        let mut d = Diary::default();
        for i in 0..20 {
            d.begin(i % DEEDS, v(i as f32, 5.0));
            d.tick(3.0);
            d.feel(if i % 3 == 0 { PETTED } else { MOVED }, 0.0);
            d.mark(v(i as f32 * 10.0, 5.0), MOVED);
        }
        d.end();
        let mut bytes = vec![];
        d.write(&mut bytes, 1000);
        let again = Diary::read(&mut Reader(&bytes), 1600).unwrap();
        d.tick(600.0);
        for deed in 0..DEEDS {
            let (a, b) = (d.notes(deed, v(50.0, 5.0), V::default(), 1.0), again.notes(deed, v(50.0, 5.0), V::default(), 1.0));
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4), "{a:?}\n{b:?}");
        }
        // A clock set back does no harm, and half a diary is none.
        assert!(Diary::read(&mut Reader(&bytes), 10).is_some());
        assert!(Diary::read(&mut Reader(&bytes[..bytes.len() - 3]), 1600).is_none());
    }
}
