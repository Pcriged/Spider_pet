//! Letters a spider can walk: each is a few straight strokes on a grid 4 wide and 6 high.
use crate::vec2::{v, V};

/// Strokes separated by spaces; each is a run of points, written as x then y.
fn strokes_of(c: char) -> Option<&'static str> {
    Some(match c.to_ascii_uppercase() {
        'A' => "062046 1434",
        'B' => "06003041423303 3344453606",
        'C' => "4130100105163645",
        'D' => "06003041453606",
        'E' => "40000646 0333",
        'F' => "400006 0333",
        'G' => "41301001051636454323",
        'H' => "0006 4046 0343",
        'I' => "1030 2026 1636",
        'J' => "4045361605",
        'K' => "0006 400346",
        'L' => "000646",
        'M' => "0600234046",
        'N' => "06004640",
        'O' => "103041453616050110",
        'P' => "06003041423303",
        'Q' => "103041453616050110 2446",
        'R' => "06003041423303 2346",
        'S' => "413010010213334445361605",
        'T' => "0040 2026",
        'U' => "000516364540",
        'V' => "002640",
        'W' => "0016233640",
        'X' => "0046 4006",
        'Y' => "002340 2326",
        'Z' => "00400646",
        '0' => "103041453616050110 1531",
        '1' => "112026 1636",
        '2' => "01103041420646",
        '3' => "0110304142334445361605 2333",
        '4' => "36300444",
        '5' => "400002324345361605",
        '6' => "413010010516364544331304",
        '7' => "004016",
        '8' => "103041423313020110 1304051636454433",
        '9' => "051636454130100102133342",
        '!' => "2024 2526",
        '?' => "01103041422324 2526",
        '.' => "2526",
        ',' => "2516",
        '\'' | '’' | '‘' => "2021",
        '"' | '“' | '”' => "1011 3031",
        '-' | '–' | '—' => "1333",
        '+' => "0343 2125",
        '=' => "0242 0444",
        ':' => "2122 2425",
        ';' => "2122 2516",
        '/' => "0640",
        '\\' => "0046",
        '&' => "4612112031320405163644",
        '#' => "1016 3036 0242 0444",
        '(' => "30212536",
        ')' => "10212516",
        '<' => "410345",
        '>' => "014305",
        '%' => "4006 0001 4546",
        '_' => "0646",
        '*' => "2125 1234 3214",
        '$' => "413010010213334445361605 2026",
        '@' => "3432221324344342301001051636",
        '♥' | '❤' => "260302112231424326",
        _ => return None,
    })
}

pub const HEIGHT: f32 = 6.0;
const GAP: f32 = 1.7;
const SPACE: f32 = 2.8;
pub const LINE: f32 = 9.0;

pub struct Letter {
    pub strokes: Vec<Vec<V>>,
}

fn letter(c: char) -> Option<(Letter, f32)> {
    let mut strokes: Vec<Vec<V>> = strokes_of(c)?
        .split(' ')
        .map(|s| s.as_bytes().chunks_exact(2).map(|p| v((p[0] - b'0') as f32, (p[1] - b'0') as f32)).collect())
        .collect();
    // Narrow characters take only the room they need.
    let xs = || strokes.iter().flatten().map(|p| p.x);
    let (left, right) = (xs().fold(9.0, f32::min), xs().fold(0.0, f32::max));
    for p in strokes.iter_mut().flatten() {
        p.x -= left;
    }
    Some((Letter { strokes }, right - left))
}
fn width(text: &str) -> f32 {
    let w: f32 = text.chars().map(|c| if c == ' ' { SPACE } else { letter(c).map_or(0.0, |(_, w)| w + GAP) }).sum();
    (w - GAP).max(0.0)
}

/// Whether any of this can be written at all.
pub fn writable(text: &str) -> bool {
    text.chars().any(|c| strokes_of(c).is_some())
}

/// Text laid out in lines, in grid units; `size` is its full extent.
pub struct Layout {
    pub lines: Vec<Vec<Letter>>,
    pub size: V,
}

/// Breaks `text` into lines no wider than `max` units, each centred.
pub fn lay_out(text: &str, max: f32) -> Layout {
    let mut rows: Vec<String> = vec![];
    for word in text.split_whitespace() {
        let mut word: String = word.chars().filter(|c| strokes_of(*c).is_some()).collect();
        while width(&word) > max {
            let mut head = String::new();
            while width(&head) + 6.0 < max && !word.is_empty() {
                head.push(word.remove(0));
            }
            rows.push(head);
        }
        if word.is_empty() {
            continue;
        }
        match rows.last_mut() {
            Some(row) if width(&format!("{row} {word}")) <= max => *row = format!("{row} {word}"),
            _ => rows.push(word),
        }
    }
    let widest = rows.iter().map(|r| width(r)).fold(0.0, f32::max);
    let lines = rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut pen = v((widest - width(row)) * 0.5, i as f32 * LINE);
            let mut line = vec![];
            for c in row.chars() {
                match letter(c) {
                    Some((mut l, w)) => {
                        l.strokes.iter_mut().flatten().for_each(|p| *p += pen);
                        line.push(l);
                        pen.x += w + GAP;
                    }
                    None => pen.x += SPACE,
                }
            }
            line
        })
        .collect();
    Layout { lines, size: v(widest, (rows.len().max(1) - 1) as f32 * LINE + HEIGHT) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stroke_stays_on_the_grid() {
        for c in (' '..='~').chain(['♥', '’']) {
            if let Some(s) = strokes_of(c) {
                for run in s.split(' ') {
                    assert!(run.len() >= 4 && run.len() % 2 == 0, "{c}: {run}");
                    assert!(run.bytes().enumerate().all(|(i, b)| b <= if i % 2 == 0 { b'4' } else { b'6' }), "{c}: {run}");
                }
            }
        }
        assert!(('A'..='Z').chain('0'..='9').all(|c| strokes_of(c).is_some()));
    }
    #[test]
    fn wraps_and_splits_to_fit() {
        let l = lay_out("some very terrific radiant humble pig", 60.0);
        assert!(l.lines.len() > 1 && l.size.x <= 60.0);
        let long = lay_out("Supercalifragilisticexpialidocious", 50.0);
        assert!(long.lines.len() > 2 && long.size.x <= 50.0);
        assert!(!writable("日本") && writable("a 日"));
    }
}
