//! The windows on screen, as things to stand on and hang webs from.
use crate::mind::Rect;
use crate::vec2::{v, V};

#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub id: isize,
    pub frame: Rect,
    /// Maximised: it has no edges of its own to hold on to.
    pub filled: bool,
    /// Hidden behind a maximised window.
    pub covered: bool,
    /// How far its minimise, maximise and close buttons reach from the top right corner; 0 for none.
    pub buttons: V,
}
impl Window {
    pub fn solid(&self) -> bool {
        !self.filled && !self.covered
    }
    pub fn button_area(&self) -> Option<Rect> {
        let corner = v(self.frame.max.x, self.frame.min.y);
        (self.buttons.x > 0.0).then(|| Rect { min: corner - v(self.buttons.x, 0.0), max: corner + v(0.0, self.buttons.y) })
    }
}

/// Notes which windows are out of sight behind a maximised one, on whichever screen that is.
/// `windows` runs from front to back.
pub fn mark_covered(windows: &mut [Window]) {
    for i in 0..windows.len() {
        let (front, rest) = windows.split_at_mut(i);
        let middle = (rest[0].frame.min + rest[0].frame.max) * 0.5;
        rest[0].covered = front.iter().any(|w| w.filled && w.frame.contains(middle));
    }
}

/// The front window at `p`; `windows` runs from front to back.
pub fn top_at(windows: &[Window], p: V, slack: f32) -> Option<Window> {
    let grown = |r: &Rect| Rect { min: r.min - v(slack, slack), max: r.max + v(slack, slack) };
    windows.iter().find(|w| !w.covered && grown(&w.frame).contains(p)).copied()
}

/// How far a ray travels before it enters `r`, if it does.
pub fn reach_box(from: V, dir: V, r: &Rect) -> Option<f32> {
    let slab = |p: f32, d: f32, lo: f32, hi: f32| {
        if d.abs() < 1e-5 {
            if p > lo && p < hi { (f32::MIN, f32::MAX) } else { (f32::MAX, f32::MIN) }
        } else {
            let (a, b) = ((lo - p) / d, (hi - p) / d);
            (a.min(b), a.max(b))
        }
    };
    let (x, y) = (slab(from.x, dir.x, r.min.x, r.max.x), slab(from.y, dir.y, r.min.y, r.max.y));
    let (enter, leave) = (x.0.max(y.0), x.1.min(y.1));
    (enter <= leave && enter > 0.0).then_some(enter)
}

/// The first solid thing in direction `dir`: how far, and which window, or None for the screen's own edge.
pub fn first_hit(area: Rect, windows: &[Window], from: V, dir: V) -> (f32, Option<Window>) {
    let edge = |p: f32, d: f32, lo: f32, hi: f32| if d > 1e-5 { (hi - p) / d } else if d < -1e-5 { (lo - p) / d } else { f32::MAX };
    let screen = edge(from.x, dir.x, area.min.x, area.max.x).min(edge(from.y, dir.y, area.min.y, area.max.y));
    windows
        .iter()
        .filter(|w| w.solid())
        .filter_map(|w| reach_box(from, dir, &w.frame).map(|d| (d, Some(*w))))
        .fold((screen, None), |best, hit| if hit.0 < best.0 { hit } else { best })
}

/// Where something falling from `p` comes to rest: the next window's top edge below, or `floor`.
pub fn landing(windows: &[Window], p: V, clearance: f32, floor: f32) -> f32 {
    windows
        .iter()
        .filter(|w| w.solid() && p.x > w.frame.min.x && p.x < w.frame.max.x && w.frame.min.y > p.y + clearance && w.frame.min.y < floor)
        // Only edges that can be seen.
        .filter(|w| top_at(windows, v(p.x, w.frame.min.y + 1.0), 0.0).is_some_and(|t| t.id == w.id))
        .map(|w| w.frame.min.y)
        .fold(floor, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: isize, x: f32, y: f32, w: f32, h: f32) -> Window {
        Window { id, frame: Rect { min: v(x, y), max: v(x + w, y + h) }, filled: false, covered: false, buttons: V::default() }
    }
    #[test]
    fn falls_onto_the_next_visible_edge() {
        let front = window(1, 100.0, 100.0, 400.0, 200.0);
        let behind = window(2, 300.0, 250.0, 400.0, 500.0);
        let low = window(3, 0.0, 800.0, 900.0, 200.0);
        let all = [front, behind, low];
        // Its edge is hidden behind the first window here, so it is no place to land.
        assert_eq!(landing(&all, v(350.0, 50.0), 20.0, 1100.0), 100.0);
        assert_eq!(landing(&all, v(350.0, 100.0), 20.0, 1100.0), 800.0);
        assert_eq!(landing(&all, v(600.0, 100.0), 20.0, 1100.0), 250.0);
        assert_eq!(landing(&all, v(950.0, 100.0), 20.0, 1100.0), 1100.0);
    }
    #[test]
    fn a_maximised_window_only_hides_what_is_behind_it_on_its_own_screen() {
        let mut all = [window(1, 500.0, 300.0, 400.0, 300.0), window(2, 0.0, 0.0, 1920.0, 1140.0), window(3, 200.0, 200.0, 800.0, 600.0), window(4, 200.0, -900.0, 800.0, 600.0)];
        all[1].filled = true;
        mark_covered(&mut all);
        assert_eq!(all.map(|w| w.covered), [false, false, true, false]);
        all[1].filled = false;
        mark_covered(&mut all);
        assert!(all.iter().all(|w| !w.covered));
    }
    #[test]
    fn looks_to_the_nearest_edge() {
        let area = Rect { min: v(0.0, 0.0), max: v(1000.0, 1000.0) };
        let w = [window(7, 600.0, 0.0, 200.0, 1000.0)];
        let (d, hit) = first_hit(area, &w, v(500.0, 500.0), v(1.0, 0.0));
        assert!((d - 100.0).abs() < 0.01 && hit.unwrap().id == 7);
        let (d, hit) = first_hit(area, &w, v(500.0, 500.0), v(-1.0, 0.0));
        assert!((d - 500.0).abs() < 0.01 && hit.is_none());
    }
}
