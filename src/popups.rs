//! Learns whose notification pop-ups to leave alone, from what becomes of each one. It goes by the
//! name of the app that sent it, kept in `popups.json`; what a pop-up says is never asked for.
use crate::mind::Rect;
use crate::vec2::V;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const FILE_NAME: &str = "popups.json";
/// What Windows calls the sender of the spider's own test pop-ups, which are there to be kicked.
const OWN: &str = "spider.exe";
/// From this much on, an app's pop-ups are left alone. One that was reached for does it.
const LEAVE_AT: f32 = 0.25;
/// This long on it is no accident.
const REACH_SECS: f32 = 0.4;
/// Getting there this soon after the kick means it was wanted after all.
const TOO_LATE_SECS: f32 = 1.2;
/// One that is gone sooner may not have been noticed.
const NOTICED_SECS: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Reached,
    /// With its own close button.
    Closed,
    Ignored,
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    /// How much its pop-ups seem to be wanted, from 0 to 1.
    pub wanted: f32,
    pub reached: u32,
    pub closed: u32,
    pub ignored: u32,
}
impl App {
    pub fn left_alone(&self) -> bool {
        self.wanted >= LEAVE_AT
    }
}

#[derive(Default, Debug)]
pub struct Popups {
    pub apps: BTreeMap<String, App>,
}
impl Popups {
    pub fn load(dir: &Path) -> Popups {
        let text = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap_or_default();
        Popups { apps: serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default() }
    }
    pub fn save(&self, dir: &Path) {
        if let Ok(text) = serde_json::to_string_pretty(&self.apps) {
            let _ = std::fs::write(dir.join(FILE_NAME), text + "\n");
        }
    }
    pub fn forget(&mut self, dir: &Path) {
        self.apps.clear();
        let _ = std::fs::remove_file(dir.join(FILE_NAME));
    }
    /// Whether to leave this app's pop-ups where they are.
    pub fn leaves(&self, from: Option<&str>) -> bool {
        from.and_then(|name| self.apps.get(name)).is_some_and(App::left_alone)
    }
    /// True if there was something to learn from this one.
    pub fn learn(&mut self, notice: &Notice) -> bool {
        let (Some(name), Some(outcome)) = (&notice.from, notice.outcome()) else { return false };
        if name == OWN {
            return false;
        }
        let app = self.apps.entry(name.clone()).or_default();
        // Reaching takes effort and says a lot; ignoring one says little.
        match outcome {
            Outcome::Reached => (app.wanted, app.reached) = (app.wanted + (1.0 - app.wanted) * 0.5, app.reached + 1),
            Outcome::Closed => (app.wanted, app.closed) = (app.wanted * 0.4, app.closed + 1),
            Outcome::Ignored => (app.wanted, app.ignored) = (app.wanted * 0.8, app.ignored + 1),
        }
        true
    }
}

/// One pop-up, and what the person at the PC does about it.
#[derive(Default, Debug)]
pub struct Notice {
    /// The app that sent it, once known.
    pub from: Option<String>,
    /// Its close button.
    pub close: Option<Rect>,
    /// Seconds it has been up.
    pub age: f32,
    since_kick: Option<f32>,
    /// The pointer has been elsewhere since it came up, so being on it means having gone there.
    elsewhere: bool,
    touched: bool,
    on_it: f32,
    somebody: bool,
    pressed: Option<Outcome>,
}
impl Notice {
    /// `away` is how long ago a person last did something; None while software has the pointer
    /// or something fills the screen.
    pub fn tick(&mut self, dt: f32, frame: Rect, pointer: V, away: Option<f32>) {
        self.age += dt;
        if let Some(t) = &mut self.since_kick {
            *t += dt;
        }
        let Some(away) = away else { return };
        self.somebody |= away < 1.0;
        if !frame.contains(pointer) {
            self.elsewhere = true;
        } else if away < 5.0 && !self.too_late() {
            self.touched = true;
            if self.elsewhere {
                self.on_it += dt;
            }
        }
    }
    pub fn press(&mut self, frame: Rect, at: V) {
        if frame.contains(at) && !self.too_late() {
            let closing = self.since_kick.is_none() && self.close.is_some_and(|c| c.contains(at));
            self.pressed = Some(if closing { Outcome::Closed } else { Outcome::Reached });
        }
    }
    pub fn kicked(&mut self) {
        self.since_kick = Some(0.0);
    }
    /// What is under the pointer there by now has nothing to do with the pop-up.
    fn too_late(&self) -> bool {
        self.on_it == 0.0 && self.since_kick.is_some_and(|t| t > TOO_LATE_SECS)
    }
    /// What can be learned from it, if anything.
    pub fn outcome(&self) -> Option<Outcome> {
        if self.pressed.is_some() {
            self.pressed
        } else if self.on_it >= REACH_SECS {
            Some(Outcome::Reached)
        } else {
            (!self.touched && self.somebody && self.age >= NOTICED_SECS).then_some(Outcome::Ignored)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec2::v;

    const FRAME: Rect = Rect { min: V { x: 1425.0, y: 950.0 }, max: V { x: 1920.0, y: 1140.0 } };
    const CLOSE: Rect = Rect { min: V { x: 1841.0, y: 991.0 }, max: V { x: 1891.0, y: 1041.0 } };
    const DESK: V = V { x: 400.0, y: 400.0 };
    const ON_IT: V = V { x: 1600.0, y: 1050.0 };

    fn notice(from: &str) -> Notice {
        Notice { from: Some(from.into()), close: Some(CLOSE), ..Notice::default() }
    }
    fn spend(n: &mut Notice, secs: f32, pointer: V, away: Option<f32>) {
        for _ in 0..(secs * 50.0).round() as i32 {
            n.tick(0.02, FRAME, pointer, away);
        }
    }
    fn ignored(from: &str) -> Notice {
        let mut n = notice(from);
        spend(&mut n, 5.0, DESK, Some(0.0));
        n
    }
    fn reached(from: &str) -> Notice {
        let mut n = notice(from);
        spend(&mut n, 2.0, DESK, Some(0.0));
        spend(&mut n, 1.0, ON_IT, Some(0.0));
        n
    }

    #[test]
    fn reaching_for_one_is_enough_and_ignoring_a_few_undoes_it() {
        let mut p = Popups::default();
        assert!(!p.leaves(Some("Chat")) && !p.leaves(None));
        assert!(p.learn(&ignored("Chat")) && !p.leaves(Some("Chat")));
        p.learn(&reached("Chat"));
        assert!(p.leaves(Some("Chat")) && !p.leaves(Some("Shop")));
        let mut chances = 0;
        while p.leaves(Some("Chat")) {
            p.learn(&ignored("Chat"));
            chances += 1;
        }
        assert_eq!(chances, 4);
        // One it is always reached for gets more patience, but not endlessly.
        for _ in 0..20 {
            p.learn(&reached("Chat"));
        }
        for _ in 0..6 {
            assert!(p.leaves(Some("Chat")));
            p.learn(&ignored("Chat"));
        }
        p.learn(&ignored("Chat"));
        assert!(!p.leaves(Some("Chat")));
    }
    #[test]
    fn one_in_three_is_wanted_enough() {
        let mut p = Popups::default();
        p.learn(&reached("Mail"));
        for _ in 0..30 {
            for n in [ignored("Mail"), ignored("Mail"), reached("Mail")] {
                assert!(p.leaves(Some("Mail")));
                p.learn(&n);
            }
        }
    }
    #[test]
    fn going_for_the_close_button_is_not_wanting_it() {
        let mut n = reached("Shop");
        n.press(FRAME, v(1866.0, 1016.0));
        assert_eq!(n.outcome(), Some(Outcome::Closed));
        let mut p = Popups::default();
        p.learn(&reached("Shop"));
        p.learn(&n);
        assert!(!p.leaves(Some("Shop")));
        n.press(FRAME, ON_IT);
        assert_eq!(n.outcome(), Some(Outcome::Reached));
    }
    #[test]
    fn an_accident_or_an_empty_chair_teaches_nothing() {
        // Passing over it.
        let mut n = notice("Chat");
        spend(&mut n, 2.0, DESK, Some(0.0));
        spend(&mut n, 0.2, ON_IT, Some(0.0));
        spend(&mut n, 2.0, DESK, Some(0.0));
        assert_eq!(n.outcome(), None);
        // It came up under the pointer.
        let mut n = notice("Chat");
        spend(&mut n, 5.0, ON_IT, Some(0.0));
        assert_eq!(n.outcome(), None);
        // Nobody there, and software at the mouse.
        for (at, away) in [(DESK, Some(300.0)), (ON_IT, Some(300.0)), (DESK, None), (ON_IT, None)] {
            let mut n = notice("Chat");
            spend(&mut n, 0.1, DESK, away);
            spend(&mut n, 5.0, at, away);
            assert_eq!(n.outcome(), None, "{at:?} {away:?}");
        }
        // Gone again at once.
        let mut n = notice("Chat");
        spend(&mut n, 1.0, DESK, Some(0.0));
        assert_eq!(n.outcome(), None);
        // Nobody knows whose it is.
        let mut n = reached("Chat");
        n.from = None;
        let mut p = Popups::default();
        assert!(!p.learn(&n) && p.apps.is_empty());
        // Its own.
        assert!(!p.learn(&reached(OWN)) && p.apps.is_empty());
    }
    #[test]
    fn being_just_too_late_counts_as_reaching() {
        let after = |wait: f32| {
            let mut n = notice("Chat");
            spend(&mut n, 4.0, DESK, Some(0.0));
            n.kicked();
            spend(&mut n, wait, DESK, Some(0.0));
            spend(&mut n, 1.0, ON_IT, Some(0.0));
            n
        };
        assert_eq!(after(0.5).outcome(), Some(Outcome::Reached));
        let mut late = after(2.0);
        late.press(FRAME, ON_IT);
        assert_eq!(late.outcome(), Some(Outcome::Ignored));
    }
    #[test]
    fn it_remembers_between_runs() {
        let dir = std::env::temp_dir().join(format!("spider-popups-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Popups::load(&dir);
        assert!(p.apps.is_empty());
        p.learn(&reached("Chat"));
        p.learn(&ignored("Shop"));
        p.save(&dir);
        let mut again = Popups::load(&dir);
        assert_eq!(again.apps, p.apps);
        assert!(again.leaves(Some("Chat")));
        again.forget(&dir);
        assert!(again.apps.is_empty() && Popups::load(&dir).apps.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
