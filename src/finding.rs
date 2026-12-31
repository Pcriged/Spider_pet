//! Things on the screen that were asked for by name: which of them to tap on, and what to say if there
//! are none.
use crate::mind::Rect;
use crate::spelling::in_turn;

/// What came of looking for a name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// The ones that can be seen, all in one window and equally good.
    pub spots: Vec<Rect>,
    /// There are some, but scrolled away or behind another window.
    pub hidden: bool,
    /// Not everything was looked through.
    pub late: bool,
}
impl Found {
    /// The one after that it showed `last`, or else the first; and which of them that is.
    pub fn next(&self, last: Option<&Rect>) -> Option<(usize, Rect)> {
        in_turn(&self.spots, last).map(|i| (i, self.spots[i]))
    }
    pub fn problem(&self, name: &str) -> String {
        match self {
            Found { hidden: true, .. } => format!("\"{name}\" is there, but out of sight"),
            Found { late: true, .. } => format!("I cannot find \"{name}\", and some windows took too long to look through"),
            _ => format!("I cannot find \"{name}\""),
        }
    }
}

/// One of each, in reading order. A link and the text in it are often called the same, and then the
/// smaller one is what they see.
pub fn in_order(mut spots: Vec<Rect>) -> Vec<Rect> {
    let area = |r: &Rect| (r.max.x - r.min.x) * (r.max.y - r.min.y);
    let inside = |a: &Rect, b: &Rect| a.min.x > b.min.x - 2.0 && a.min.y > b.min.y - 2.0 && a.max.x < b.max.x + 2.0 && a.max.y < b.max.y + 2.0;
    spots.sort_by(|a, b| area(a).total_cmp(&area(b)));
    let mut kept: Vec<Rect> = vec![];
    for spot in spots {
        if !kept.iter().any(|k| inside(k, &spot)) {
            kept.push(spot);
        }
    }
    kept.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
    // What begins a little higher or lower is still in the same row.
    let mut from = 0;
    for i in 1..=kept.len() {
        if i == kept.len() || kept[i].min.y > kept[from].min.y + (kept[from].max.y - kept[from].min.y) * 0.5 {
            kept[from..i].sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
            from = i;
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec2::v;

    fn spot(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { min: v(x, y), max: v(x + w, y + h) }
    }

    #[test]
    fn it_goes_through_them_like_a_reader() {
        let (a, b, c, d) = (spot(10.0, 100.0, 60.0, 24.0), spot(200.0, 97.0, 60.0, 30.0), spot(400.0, 101.0, 60.0, 24.0), spot(10.0, 200.0, 60.0, 24.0));
        // Around the first, one much larger called the same.
        let found = Found { spots: in_order(vec![d, c, spot(0.0, 90.0, 180.0, 44.0), b, a, a]), ..Found::default() };
        assert_eq!(found.spots, [a, b, c, d]);
        let mut last = None;
        for want in [0, 1, 2, 3, 0] {
            let (n, r) = found.next(last.as_ref()).unwrap();
            assert_eq!(n, want);
            last = Some(r);
        }
    }
    #[test]
    fn it_says_why_there_is_none() {
        let none = Found::default();
        assert!(none.next(None).is_none() && in_order(vec![]).is_empty());
        assert_eq!(none.problem("Save"), "I cannot find \"Save\"");
        assert!(Found { hidden: true, late: true, ..none.clone() }.problem("Save").contains("out of sight"));
        assert!(Found { late: true, ..none }.problem("Save").contains("too long"));
    }
}
