use crate::style::Style;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "spider.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// HTTP API port, on 127.0.0.1 only.
    pub port: u16,
    /// Act out remote-control input as it happens, without being told.
    pub auto: bool,
    /// 1.0 is a body about 55 px long on a 100% scaled display.
    pub size: f32,
    /// Leave the spider out of screenshots, recordings and screen sharing.
    pub hide_from_capture: bool,
    /// Minutes without any input before the spider may spin a web; 0 means never.
    pub web_after_mins: f32,
    /// Seconds without the person before a request for their attention becomes a web; 0 means never.
    pub point_web_after_secs: f32,
    /// Stalk the mouse pointer whenever there is nothing better to do.
    pub stalk: bool,
    /// Climb around on the edges of open windows.
    pub climb: bool,
    /// Let a fly in now and then.
    pub flies: bool,
    /// Show how the PC is doing: sweat under load, tire on low battery, haul a sack when the disk is full.
    pub health: bool,
    /// Boot notification pop-ups off the screen after a few seconds. They stay in the notification centre.
    pub kick_notifications: bool,
    /// Haul the page along whenever the person scrolls, by wheel, touchpad or touch screen.
    pub follow_scroll: bool,
    /// Decide for itself what to do, and learn from being petted, moved and sent away. What it
    /// has learned is in brain.bin.
    pub think: bool,
    /// Ask other programs what is at the spots it might walk to. Browsers do a little extra work
    /// from the first question on.
    pub look: bool,
    /// Point out misspelled words in the box you are typing in, once you pause. It only asks where the
    /// squiggles are, never what is written, and needs `look` and `think`.
    pub tap_typos: bool,
    /// Keys that make it do that right away, also with `tap_typos` off. "" for none.
    pub tap_key: String,
    /// Keys that make it cross its legs at the pointer: stop. "" for none.
    pub stop_key: String,
    /// Let the person pick it up with the mouse and put it down somewhere else.
    pub pick_up: bool,
    /// Where it was last put down, in screen pixels. Remove this line and it moves back to its corner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<[f32; 2]>,
    /// What it looks like. `spider design` opens a page to change it on.
    pub style: Style,
    /// Where the colour of the markings was kept before there was a style.
    #[serde(skip_serializing)]
    accent: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config { port: 7748, auto: true, size: 1.0, hide_from_capture: false, web_after_mins: 2.0, point_web_after_secs: 20.0, stalk: false, climb: true, flies: true, health: true, kick_notifications: false, follow_scroll: true, think: true, look: true, tap_typos: true, tap_key: "Ctrl+Alt+S".into(), stop_key: "Ctrl+Alt+X".into(), pick_up: true, home: None, style: Style::default(), accent: None }
    }
}

/// The project folder: the nearest folder at or above the exe that holds spider.json, else the exe's own.
pub fn home_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let own = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    own.ancestors().find(|d| d.join(FILE_NAME).is_file()).map(Path::to_path_buf).unwrap_or(own)
}

pub fn load(dir: &Path) -> Config {
    std::fs::read_to_string(dir.join(FILE_NAME)).ok().and_then(|t| read(&t)).unwrap_or_default()
}
fn read(text: &str) -> Option<Config> {
    let mut cfg: Config = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if let Some(accent) = cfg.accent.take() {
        cfg.style.accent = parse_color(&accent);
    }
    Some(cfg)
}

pub fn save(dir: &Path, cfg: &Config) {
    if let Ok(text) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(dir.join(FILE_NAME), text + "\n");
    }
}

pub fn parse_color(hex: &str) -> [u8; 3] {
    crate::style::color(hex).unwrap_or(Style::default().accent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_settings_keep_their_colour() {
        let cfg = read(r##"{"size": 1.5, "accent": "#5ab0ff"}"##).unwrap();
        assert_eq!((cfg.size, cfg.style), (1.5, Style { accent: [0x5a, 0xb0, 0xff], ..Style::default() }));
        let again = read(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(again.style, cfg.style);
        assert_eq!(read("{}").unwrap().style, Style::default());
    }
}
