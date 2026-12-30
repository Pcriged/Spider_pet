//! Messages to deliver at a set time, kept in `reminders.json` so any tool can add to them.
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE_NAME: &str = "reminders.json";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Reminder {
    /// Local time, "2026-12-25 09:00".
    pub at: String,
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

/// Brings "2026-12-25T09:00:30" and "2026-12-25 09:00" to one form that sorts by time.
pub fn tidy(at: &str) -> Option<String> {
    let t: String = at.trim().replace('T', " ").chars().take(16).collect();
    let shape = |c: char| if c.is_ascii_digit() { '0' } else { c };
    let mask: String = t.chars().map(shape).collect();
    match mask.as_str() {
        "0000-00-00 00:00" => Some(t),
        "0000-00-00" => Some(t + " 09:00"),
        _ => None,
    }
}

/// "09:00" is the next time the clock says so; anything else goes through `tidy`.
pub fn next_time(at: &str, now: &str) -> Option<String> {
    let t = at.trim();
    let clock = if t.len() == 4 { format!("0{t}") } else { t.to_string() };
    let mask: String = clock.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
    if mask != "00:00" {
        return tidy(t);
    }
    if clock.as_str() > "23:59" || &clock[3..] > "59" {
        return None;
    }
    let today = format!("{} {clock}", now.get(..10)?);
    Some(if today.as_str() > now { today } else { later(&today, 1440) })
}

pub fn load(dir: &Path) -> Vec<Reminder> {
    std::fs::read_to_string(dir.join(FILE_NAME)).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
}
fn save(dir: &Path, all: &[Reminder]) {
    if let Ok(text) = serde_json::to_string_pretty(all) {
        let _ = std::fs::write(dir.join(FILE_NAME), text + "\n");
    }
}
pub fn add(dir: &Path, at: String, text: String) {
    let mut all = load(dir);
    all.push(Reminder { at, text, done: false });
    save(dir, &all);
}
/// Takes the earliest message that is due, marking it delivered.
pub fn take_due(dir: &Path, now: &str) -> Option<String> {
    let mut all = load(dir);
    let next = all.iter_mut().filter(|r| !r.done && tidy(&r.at).is_some_and(|t| t.as_str() <= now)).min_by_key(|r| tidy(&r.at))?;
    next.done = true;
    let text = next.text.clone();
    save(dir, &all);
    Some(text)
}
pub fn waiting(dir: &Path) -> usize {
    load(dir).iter().filter(|r| !r.done).count()
}

/// `now` ("YYYY-MM-DD HH:MM") plus some minutes.
pub fn later(now: &str, mins: u32) -> String {
    let n = |r: std::ops::Range<usize>| now.get(r).and_then(|t| t.parse::<i64>().ok()).unwrap_or(1);
    let (y, m, d) = (n(0..4), n(5..7), n(8..10));
    // Howard Hinnant's days-from-civil and its inverse.
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mm + 2) / 5 + d - 1;
    let total = days * 1440 + n(11..13) * 60 + n(14..16) + mins as i64;
    let (days, rest) = (total.div_euclid(1440), total.rem_euclid(1440));
    let era = days.div_euclid(146097);
    let doe = days - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rest / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_time_across_midnight_new_year_and_leap_days() {
        assert_eq!(later("2026-12-24 23:05", 10), "2026-12-24 23:15");
        assert_eq!(later("2026-12-31 23:50", 15), "2027-01-01 00:05");
        assert_eq!(later("2028-02-28 23:59", 1), "2028-02-29 00:00");
        assert_eq!(later("2027-02-28 12:00", 1440), "2027-03-01 12:00");
    }
    #[test]
    fn a_bare_clock_time_is_the_next_one() {
        let now = "2026-12-25 13:30";
        assert_eq!(next_time("15:00", now).as_deref(), Some("2026-12-25 15:00"));
        assert_eq!(next_time("9:00", now).as_deref(), Some("2026-12-26 09:00"));
        assert_eq!(next_time("2026-12-31 08:00", now).as_deref(), Some("2026-12-31 08:00"));
        assert_eq!(next_time("25:00", now), None);
        assert_eq!(next_time("noon", now), None);
    }
    #[test]
    fn delivers_each_message_once_and_in_order() {
        let dir = std::env::temp_dir().join(format!("spider-reminders-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::remove_file(dir.join(FILE_NAME));
        add(&dir, "2026-12-25 09:00".into(), "second".into());
        add(&dir, "2026-12-25T08:00:00".into(), "first".into());
        add(&dir, "2026-12-26".into(), "tomorrow".into());
        assert_eq!(take_due(&dir, "2026-12-25 07:59"), None);
        assert_eq!(take_due(&dir, "2026-12-25 10:00").as_deref(), Some("first"));
        assert_eq!(take_due(&dir, "2026-12-25 10:00").as_deref(), Some("second"));
        assert_eq!(take_due(&dir, "2026-12-25 10:00"), None);
        assert_eq!(waiting(&dir), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
