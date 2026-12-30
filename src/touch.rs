//! Tells a scrolling swipe from everything else fingers do.
use crate::vec2::V;

/// How far a finger goes for one notch of scrolling, in heights of the touch surface.
const NOTCH: f32 = 0.045;
/// Movement before it counts as anything; less is a tap.
const START: f32 = 0.015;

/// Watches the fingers on one touch surface, in units of its height.
pub struct Swipe {
    /// How many fingers scroll here: two on a touchpad, one on a touch screen.
    fingers: usize,
    last: Vec<(u32, V)>,
    gone: V,
    stretch: f32,
    scrolling: bool,
    /// Turned out to be something else; ignored until every finger is up.
    spoiled: bool,
    owed: f32,
}

impl Swipe {
    pub fn new(fingers: usize) -> Self {
        Swipe { fingers, last: vec![], gone: V::default(), stretch: 0.0, scrolling: false, spoiled: false, owed: 0.0 }
    }

    /// The fingers touching right now. Returns notches, positive when they push the page up.
    pub fn fingers(&mut self, touching: &[(u32, V)]) -> Option<f32> {
        if touching.is_empty() {
            *self = Swipe::new(self.fingers);
            return None;
        }
        self.spoiled |= touching.len() > self.fingers;
        let before = std::mem::replace(&mut self.last, touching.to_vec());
        if self.spoiled || touching.len() != self.fingers || before.len() != self.fingers {
            return None;
        }
        let mut step = V::default();
        for (id, at) in touching {
            step += *at - before.iter().find(|b| b.0 == *id)?.1;
        }
        let step = step * (1.0 / self.fingers as f32);
        let spread = |f: &[(u32, V)]| if f.len() > 1 { f[0].1.dist(f[1].1) } else { 0.0 };
        self.stretch += spread(touching) - spread(&before);
        self.gone += step;
        if self.scrolling {
            self.owed -= step.y / NOTCH;
        } else {
            let (up, across) = (self.gone.y.abs(), self.gone.x.abs().max(self.stretch.abs()));
            if across > START * 2.5 && across > up {
                self.spoiled = true; // Sideways, or a pinch.
            } else if up > START && up > across * 1.2 {
                self.scrolling = true;
                self.owed = -self.gone.y / NOTCH;
            }
        }
        (self.owed.abs() > 0.33).then(|| std::mem::take(&mut self.owed))
    }
}

/// Where a reading lies between the ends of its range, from 0 to 1.
pub fn portion(value: u32, low: i32, high: i32, bits: u16) -> f32 {
    // Some devices write an unsigned top value that reads back as negative.
    let high = if high > low { high as f32 } else { ((1u64 << bits.min(32)) - 1) as f32 };
    ((value as f32 - low as f32) / (high - low as f32).max(1.0)).clamp(0.0, 1.0)
}

/// Gathers the fingers of one moment, which a device may spread over several reports.
#[derive(Default)]
pub struct Moment {
    expected: usize,
    heard: usize,
    touching: Vec<(u32, V)>,
}
impl Moment {
    /// `count` is the number of fingers the report announces, or 0 when it carries on from the
    /// one before. `slots` are its places for fingers: id, whether it touches, and where.
    pub fn report(&mut self, count: usize, slots: &[(u32, bool, V)]) -> Option<Vec<(u32, V)>> {
        if count > 0 {
            *self = Moment { expected: count, ..Moment::default() };
        }
        for (id, down, at) in slots.iter().take(self.expected.saturating_sub(self.heard)) {
            self.heard += 1;
            if *down {
                self.touching.push((*id, *at));
            }
        }
        if self.expected == 0 || self.heard < self.expected {
            return None;
        }
        self.expected = 0;
        self.heard = 0;
        Some(std::mem::take(&mut self.touching))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec2::v;

    /// Moves two fingers from their places by `a` and `b` over 30 frames; the total scrolled.
    fn swipe(a: V, b: V) -> f32 {
        let mut s = Swipe::new(2);
        let (p, q) = (v(0.5, 0.5), v(0.8, 0.5));
        (0..=30).filter_map(|i| s.fingers(&[(1, p + a * (i as f32 / 30.0)), (2, q + b * (i as f32 / 30.0))])).sum()
    }

    #[test]
    fn two_fingers_scroll_and_nothing_else_does() {
        let up = swipe(v(0.0, -0.3), v(0.01, -0.3));
        assert!((up - 0.3 / NOTCH).abs() < 0.5, "{up}");
        assert!(swipe(v(0.0, 0.3), v(0.0, 0.28)) < -5.0);
        assert_eq!(swipe(v(0.002, 0.004), v(-0.003, 0.005)), 0.0, "a tap");
        assert_eq!(swipe(v(0.3, 0.05), v(0.3, 0.05)), 0.0, "sideways");
        assert_eq!(swipe(v(-0.2, 0.0), v(0.2, 0.0)), 0.0, "a pinch");
        assert_eq!(swipe(v(-0.15, -0.15), v(0.15, 0.15)), 0.0, "a slanted pinch");
        let mut s = Swipe::new(2);
        assert!((0..30).all(|i| s.fingers(&[(1, v(0.5, 0.01 * i as f32))]).is_none()), "one finger only points");
    }
    #[test]
    fn three_fingers_never_scroll_even_while_lifting() {
        let mut s = Swipe::new(2);
        let all = |y: f32| [(1, v(0.3, y)), (2, v(0.5, y)), (3, v(0.7, y))];
        for i in 0..20 {
            assert_eq!(s.fingers(&all(0.8 - 0.01 * i as f32)), None);
        }
        for i in 20..40 {
            assert_eq!(s.fingers(&all(0.8 - 0.01 * i as f32)[..2]), None);
        }
        s.fingers(&[]);
        assert!((0..20).filter_map(|i| s.fingers(&all(0.8 - 0.01 * i as f32)[..2])).sum::<f32>() > 1.0, "a fresh start");
    }
    #[test]
    fn fingers_are_gathered_whether_they_come_together_or_apart() {
        let at = v(0.1, 0.2);
        let mut m = Moment::default();
        // All at once, with empty places left over.
        assert_eq!(m.report(2, &[(1, true, at), (2, true, at), (0, false, at)]).unwrap().len(), 2);
        // One per report; the last one is lifting.
        assert_eq!(m.report(2, &[(1, true, at)]), None);
        assert_eq!(m.report(0, &[(2, false, at)]), Some(vec![(1, at)]));
        assert_eq!(m.report(0, &[(2, true, at)]), None);
        assert_eq!(m.report(1, &[(1, false, at)]), Some(vec![]));
        assert_eq!(portion(65535, 0, -1, 16), 1.0);
        assert_eq!(portion(50, 0, 100, 16), 0.5);
    }
}
