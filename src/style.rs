//! What the spider looks like: its colours, its markings, its build and what it has on its head.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    Heart,
    Stripes,
    Spots,
    Hourglass,
    Star,
    Plain,
}
pub const PATTERNS: [(&str, Pattern); 6] =
    [("heart", Pattern::Heart), ("stripes", Pattern::Stripes), ("spots", Pattern::Spots), ("hourglass", Pattern::Hourglass), ("star", Pattern::Star), ("plain", Pattern::Plain)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hat {
    None,
    TopHat,
    Party,
    Crown,
    Santa,
    Bow,
}
pub const HATS: [(&str, Hat); 6] = [("none", Hat::None), ("top hat", Hat::TopHat), ("party", Hat::Party), ("crown", Hat::Crown), ("santa", Hat::Santa), ("bow", Hat::Bow)];

/// Smallest and largest of the sliders. 1 is how it was hatched.
pub const BUILD: [(&str, f32, f32); 4] = [("fur", 0.0, 2.5), ("belly", 0.75, 1.3), ("legs", 0.6, 1.6), ("eyes", 0.8, 1.35)];
pub const SIZE: (f32, f32) = (0.4, 3.0);

/// Kept in `spider.json` as plain words and numbers. Anything missing or unreadable there is as it
/// was hatched, so a slip while editing by hand costs no more than that one thing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Value", into = "Value")]
pub struct Style {
    /// The markings.
    pub accent: Rgb,
    pub body: Rgb,
    /// Bands on the legs and around the markings.
    pub trim: Rgb,
    pub fangs: Rgb,
    pub pattern: Pattern,
    pub hat: Hat,
    pub fur: f32,
    pub belly: f32,
    pub legs: f32,
    pub eyes: f32,
}
impl Default for Style {
    fn default() -> Self {
        Style { accent: [255, 138, 61], body: [34, 33, 40], trim: [240, 232, 214], fangs: [64, 214, 170], pattern: Pattern::Heart, hat: Hat::None, fur: 1.0, belly: 1.0, legs: 1.0, eyes: 1.0 }
    }
}

/// "#ff8a3d", with or without the "#".
pub fn color(hex: &str) -> Option<Rgb> {
    let hex = hex.trim().trim_start_matches('#');
    let n = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6 && !hex.starts_with('+'))?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}
/// Without the crumbs that come of storing 0.6 in few bits.
pub fn neat(n: f32) -> f64 {
    (n as f64 * 100.0).round() / 100.0
}
fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}
fn pick<T: Copy>(all: &[(&str, T)], name: &str) -> Option<T> {
    all.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}
fn name_of<T: PartialEq>(all: &[(&'static str, T)], it: T) -> &'static str {
    all.iter().find(|(_, t)| *t == it).map_or("", |(n, _)| n)
}

impl From<Value> for Style {
    fn from(from: Value) -> Style {
        let hatched = Style::default();
        let word = |key: &str| from[key].as_str().unwrap_or("");
        let paint = |key: &str, otherwise: Rgb| color(word(key)).unwrap_or(otherwise);
        let much = |key: &str| {
            let (_, least, most) = BUILD.iter().find(|b| b.0 == key).unwrap();
            let n = from[key].as_f64().or_else(|| word(key).parse().ok()).filter(|n| n.is_finite());
            n.map_or(1.0, |n| (n as f32).clamp(*least, *most))
        };
        Style {
            accent: paint("accent", hatched.accent),
            body: paint("body", hatched.body),
            trim: paint("trim", hatched.trim),
            fangs: paint("fangs", hatched.fangs),
            pattern: pick(&PATTERNS, word("pattern")).unwrap_or(hatched.pattern),
            hat: pick(&HATS, word("hat")).unwrap_or(hatched.hat),
            fur: much("fur"),
            belly: much("belly"),
            legs: much("legs"),
            eyes: much("eyes"),
        }
    }
}
impl From<Style> for Value {
    fn from(s: Style) -> Value {
        json!({
            "accent": hex(s.accent), "body": hex(s.body), "trim": hex(s.trim), "fangs": hex(s.fangs),
            "pattern": name_of(&PATTERNS, s.pattern), "hat": name_of(&HATS, s.hat),
            "fur": neat(s.fur), "belly": neat(s.belly), "legs": neat(s.legs), "eyes": neat(s.eyes),
        })
    }
}
impl Style {
    /// From the part of a web address after the "?", as in `body=22aa44&hat=top+hat`.
    pub fn from_query(query: &str) -> Style {
        let words = query.split('&').filter_map(|pair| pair.split_once('='));
        Value::Object(words.map(|(k, v)| (k.to_string(), json!(v.replace("%23", "#").replace("%20", " ").replace('+', " ")))).collect()).into()
    }
    pub fn coat(&self) -> Coat {
        let bright = {
            let [r, g, b] = self.body.map(|c| c as f32 / 255.0);
            let t = ((r * 0.299 + g * 0.587 + b * 0.114 - 0.3) / 0.4).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        // Dark fur has light edges, and light fur dark ones, or it would vanish on a window like itself.
        let lift = |by: [f32; 3]| -> Rgb { std::array::from_fn(|i| (self.body[i] as f32 + (255.0 - self.body[i] as f32) * by[i]).round() as u8) };
        let sink = |by: f32| mix(self.body, [12, 10, 20], by);
        Coat {
            base: mix(self.body, sink(0.3), bright),
            rim: mix(lift([0.3801, 0.3739, 0.4465]), sink(0.45), bright),
            soft: mix(lift([0.2624, 0.2568, 0.307]), sink(0.25), bright),
            belly_glow: lift([0.2262, 0.2207, 0.2698]),
            head_glow: lift([0.2896, 0.2793, 0.3442]),
        }
    }
}
/// The shades of its fur, made from the one colour that was picked.
pub struct Coat {
    pub base: Rgb,
    /// Around the legs.
    pub rim: Rgb,
    /// Loose hairs, eyelids and the like.
    pub soft: Rgb,
    pub belly_glow: Rgb,
    pub head_glow: Rgb,
}
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t) as u8)
}

/// Looks to start from.
pub fn presets() -> [(&'static str, Style); 8] {
    let made = |body: u32, accent: u32, trim: u32, fangs: u32, pattern: Pattern, hat: Hat, [fur, belly, legs, eyes]: [f32; 4]| {
        let c = |n: u32| [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        Style { accent: c(accent), body: c(body), trim: c(trim), fangs: c(fangs), pattern, hat, fur, belly, legs, eyes }
    };
    [
        ("Original", Style::default()),
        ("Black widow", made(0x15141a, 0xe5202b, 0x3a3844, 0xb3202a, Pattern::Hourglass, Hat::None, [0.0, 1.22, 0.7, 0.85])),
        ("Tarantula", made(0x4a2f22, 0xe0813a, 0xd99a5b, 0x2b1a14, Pattern::Plain, Hat::None, [2.2, 1.15, 1.5, 0.85])),
        ("Bumble", made(0x2a2320, 0xffc928, 0xffe58a, 0xffc928, Pattern::Stripes, Hat::None, [1.7, 1.1, 0.9, 1.1])),
        ("Snowball", made(0xeef1f7, 0x6fb7e8, 0xb9d3ea, 0x8fd0ee, Pattern::Star, Hat::None, [1.8, 1.05, 1.1, 1.15])),
        ("Forest", made(0x3f6b3a, 0xf2d34f, 0xdfeab5, 0xe86a5a, Pattern::Spots, Hat::None, [0.7, 1.0, 0.9, 1.1])),
        ("Gentleman", made(0x2b2d42, 0xb23a48, 0xedf2f4, 0xd9a441, Pattern::Plain, Hat::TopHat, [0.8, 1.0, 1.0, 1.0])),
        ("Birthday", made(0xb58ae6, 0xff5c9a, 0xfff1a8, 0x57d6c6, Pattern::Spots, Hat::Party, [1.4, 1.1, 1.0, 1.3])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_survives_being_written_down() {
        for (name, style) in presets() {
            let text = serde_json::to_string(&style).unwrap();
            assert_eq!(serde_json::from_str::<Style>(&text).unwrap(), style, "{name}");
        }
        for (_, pattern) in PATTERNS {
            for (_, hat) in HATS {
                let style = Style { pattern, hat, ..Style::default() };
                assert_eq!(Style::from(Value::from(style)), style);
            }
        }
    }
    #[test]
    fn a_slip_costs_only_that_one_thing() {
        let style = Style::from(json!({"body": "#zzz", "accent": "5ab0ff", "hat": "sombrero", "pattern": "star", "fur": 99, "legs": "lots", "eyes": -3}));
        assert_eq!(style, Style { accent: [0x5a, 0xb0, 0xff], pattern: Pattern::Star, fur: 2.5, eyes: 0.8, ..Style::default() });
        assert_eq!(Style::from(json!("nonsense")), Style::default());
        assert_eq!(color("#12345"), None);
        assert_eq!(color("+12345"), None);
    }
    #[test]
    fn reads_web_addresses() {
        let style = Style::from_query("body=%23102030&hat=top%20hat&fur=0.5&px=300&junk");
        assert_eq!(style, Style { body: [16, 32, 48], hat: Hat::TopHat, fur: 0.5, ..Style::default() });
        assert_eq!(Style::from_query("hat=top+hat").hat, Hat::TopHat);
    }
    #[test]
    fn the_original_keeps_its_shades() {
        let c = Style::default().coat();
        assert_eq!((c.base, c.rim, c.soft), ([34, 33, 40], [118, 116, 136], [92, 90, 106]));
        assert_eq!((c.belly_glow, c.head_glow), ([84, 82, 98], [98, 95, 114]));
        // Pale fur is edged darker than itself.
        let pale = Style { body: [240, 240, 240], ..Style::default() }.coat();
        assert!(pale.rim[1] < 160 && pale.soft[1] < 200 && pale.base[1] < 200);
    }
}
