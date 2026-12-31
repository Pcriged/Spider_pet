//! A key combination written out, like "Ctrl+Alt+S", as Windows wants to have it.

pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;

/// The keys to hold and the one to press with them. None if that makes no sense, or if it would take
/// a key away that people write with.
pub fn read(text: &str) -> Option<(u32, u32)> {
    let (mut held, mut key) = (0, None);
    for part in text.split('+') {
        let part = part.trim().to_ascii_uppercase();
        let hold = match part.as_str() {
            "CTRL" | "CONTROL" => CTRL,
            "ALT" => ALT,
            "SHIFT" => SHIFT,
            "WIN" | "WINDOWS" => WIN,
            _ => 0,
        };
        if hold != 0 {
            held |= hold;
        } else if key.replace(code(&part)?).is_some() {
            return None;
        }
    }
    let key = key?;
    let writes = !(0x70..=0x87).contains(&key);
    (!writes || held & (CTRL | ALT | WIN) != 0).then_some((held, key))
}
fn code(name: &str) -> Option<u32> {
    match name.as_bytes() {
        [c @ (b'A'..=b'Z' | b'0'..=b'9')] => Some(*c as u32),
        [b'F', number @ ..] if !number.is_empty() => name[1..].parse().ok().filter(|n| (1..=24).contains(n)).map(|n: u32| 0x6f + n),
        b"SPACE" => Some(0x20),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_combinations() {
        assert_eq!(read("Ctrl+Alt+S"), Some((CTRL | ALT, 'S' as u32)));
        assert_eq!(read(" shift + win + 7 "), Some((SHIFT | WIN, '7' as u32)));
        assert_eq!((read("F9"), read("Ctrl+F24"), read("Alt+Space")), (Some((0, 0x78)), Some((CTRL, 0x87)), Some((ALT, 0x20))));
        for wrong in ["", "Ctrl", "S", "Shift+S", "Ctrl+S+D", "Ctrl+", "Ctrl+F25", "Ctrl+F0", "Ctrl+ß", "Hyper+S"] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
