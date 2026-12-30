//! Personalities that can be put aside and taken up again: what the spider has learned, and what it
//! looks like. Each is one file in `profiles`. Before it becomes another one it always keeps the one
//! it was, so nothing is lost by trying.
use crate::brain::Tally;
use crate::style::Style;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

const FOLDER: &str = "profiles";
const ENDING: &str = "spider";
/// The copies it keeps by itself are called this and a number.
const OWN: &str = "auto-";
/// How many of those there may be, and how many steps back it remembers.
const KEPT: usize = 30;
const STEPS: usize = 20;
/// Longer than any brain, so that nothing odd gets read.
const MOST_BYTES: u64 = 8 << 20;

/// All that makes a spider who it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Soul {
    pub brain: Vec<u8>,
    pub tally: Tally,
    pub style: Style,
    pub size: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    List,
    Save(String),
    Load(String),
    /// To what it was before the last one was loaded.
    Back,
    /// Start over with nothing but instincts.
    New,
    Delete(String),
}
impl Wish {
    pub fn from(asked: &Value) -> Option<Wish> {
        let (what, of) = asked.as_object().filter(|o| o.len() == 1)?.iter().next()?;
        let name = || of.as_str().map(String::from);
        Some(match what.as_str() {
            "save" => Wish::Save(name()?),
            "load" => Wish::Load(name()?),
            "delete" => Wish::Delete(name()?),
            "back" if of == true => Wish::Back,
            "new" if of == true => Wish::New,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Step {
    copy: String,
    /// The name it went by then.
    was: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Now {
    loaded: Option<String>,
    back: Vec<Step>,
}

pub struct Shelf {
    dir: PathBuf,
    now: Now,
}

/// A name as it will be used, or why it will not do.
fn proper(name: &str) -> Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let low = name.to_lowercase();
    let device = ["con", "prn", "aux", "nul"].contains(&low.as_str()) || (low.len() == 4 && (low.starts_with("com") || low.starts_with("lpt")));
    if name.is_empty() || name.chars().count() > 24 || !name.chars().all(|c| c.is_alphanumeric() || " -_".contains(c)) || device {
        return Err("a name needs 1 to 24 letters, digits, spaces, - or _".into());
    }
    Ok(name)
}
fn number(name: &str) -> Option<u32> {
    name.strip_prefix(OWN)?.parse().ok()
}

impl Shelf {
    pub fn open(home: &Path) -> Shelf {
        let dir = home.join(FOLDER);
        let now = std::fs::read_to_string(dir.join("now.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Shelf { dir, now }
    }
    pub fn loaded(&self) -> Option<&str> {
        self.now.loaded.as_deref()
    }
    pub fn can_go_back(&self) -> bool {
        !self.now.back.is_empty()
    }
    /// The saved ones by name, then the copies it kept by itself, newest first.
    pub fn names(&self) -> (Vec<String>, Vec<String>) {
        let files = std::fs::read_dir(&self.dir).into_iter().flatten().flatten().map(|e| e.path());
        let all = files.filter(|p| p.extension().is_some_and(|x| x == ENDING)).filter_map(|p| p.file_stem()?.to_str().map(String::from));
        let (mut own, mut saved): (Vec<_>, Vec<_>) = all.filter(|n| proper(n).as_ref() == Ok(n)).partition(|n| number(n).is_some());
        saved.sort_by_key(|n| n.to_lowercase());
        own.sort_by_key(|n| std::cmp::Reverse(number(n)));
        (saved, own)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.{ENDING}"))
    }
    /// The one meant by this, however it is capitalised.
    fn find(&self, name: &str) -> Result<String, String> {
        let wanted = proper(name)?;
        let (saved, own) = self.names();
        saved.into_iter().chain(own).find(|n| n.to_lowercase() == wanted.to_lowercase()).ok_or(format!("there is no \"{wanted}\"; \"spider profile\" lists what there is"))
    }

    fn write(&self, name: &str, soul: &Soul, why: Option<String>, at: &str) -> Result<PathBuf, String> {
        let t = &soul.tally;
        let mut head = json!({"spider_profile": 1, "saved": at, "petted": t.petted, "treated": t.treated, "moved": t.moved, "sent_away": t.sent_away, "choices": t.choices, "size": crate::style::neat(soul.size), "style": soul.style});
        head[if why.is_some() { "why" } else { "name" }] = json!(why.as_deref().unwrap_or(name));
        let mut bytes = (head.to_string() + "\n").into_bytes();
        bytes.extend(&soul.brain);
        // Never half a file under a real name, even if the power goes.
        let fresh = self.dir.join(format!("{name}.new"));
        std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(&fresh, bytes)).map_err(|e| format!("could not save it: {e}"))?;
        Ok(fresh)
    }
    fn settle(&self, fresh: &Path, name: &str) -> Result<(), String> {
        std::fs::rename(fresh, self.file(name)).map_err(|e| format!("could not save it: {e}"))
    }
    fn read(&self, name: &str) -> Result<(Value, Soul), String> {
        let bad = |why: &str| format!("\"{name}\" cannot be read: {why}");
        let file = self.file(name);
        if std::fs::metadata(&file).map_err(|e| bad(&e.to_string()))?.len() > MOST_BYTES {
            return Err(bad("it is too big for a spider"));
        }
        let bytes = std::fs::read(&file).map_err(|e| bad(&e.to_string()))?;
        let cut = bytes.iter().position(|b| *b == b'\n').ok_or(bad("it is no spider"))?;
        let head: Value = serde_json::from_slice(&bytes[..cut]).ok().filter(|h: &Value| h["spider_profile"] == 1).ok_or(bad("it is no spider"))?;
        let brain = bytes[cut + 1..].to_vec();
        let tally = crate::brain::Brain::from_bytes(&brain).ok_or(bad("its brain is damaged, or from another version"))?.tally;
        let size = head["size"].as_f64().map_or(1.0, |s| s as f32).clamp(crate::style::SIZE.0, crate::style::SIZE.1);
        let style = head["style"].clone().into();
        Ok((head, Soul { brain, tally, style, size }))
    }
    fn head(&self, name: &str) -> Value {
        let mut line = vec![];
        let read = std::fs::File::open(self.file(name)).and_then(|f| BufReader::new(f.take(1 << 14)).read_until(b'\n', &mut line));
        read.ok().and_then(|_| serde_json::from_slice(&line).ok()).unwrap_or_default()
    }

    fn next_own(&self) -> String {
        let used = self.names().1.iter().chain(self.now.back.iter().map(|s| &s.copy)).filter_map(|n| number(n)).max();
        format!("{OWN}{}", used.unwrap_or(0) + 1)
    }
    fn keep(&self, present: &Soul, why: String, at: &str) -> Result<String, String> {
        let name = self.next_own();
        self.settle(&self.write(&name, present, Some(why), at)?, &name)?;
        Ok(name)
    }
    fn note(&mut self, now: Now) -> Result<(), String> {
        let (file, fresh) = (self.dir.join("now.json"), self.dir.join("now.new"));
        let text = serde_json::to_string_pretty(&now).unwrap_or_default() + "\n";
        std::fs::write(&fresh, text).and_then(|_| std::fs::rename(&fresh, &file)).map_err(|e| format!("could not note that down: {e}"))?;
        self.now = now;
        self.clear_out();
        Ok(())
    }
    /// Lets go of the oldest copies there is no way back to anyhow.
    fn clear_out(&self) {
        let own = self.names().1;
        let spare = own.iter().rev().filter(|n| self.now.back.iter().all(|s| s.copy != **n));
        spare.take(own.len().saturating_sub(KEPT)).for_each(|n| drop(std::fs::remove_file(self.file(n))));
    }

    /// Keeps it under this name. One that had the name before becomes a copy of its own.
    pub fn save(&mut self, name: &str, present: &Soul, at: &str) -> Result<String, String> {
        let name = proper(name)?;
        if name.to_lowercase().starts_with(OWN) {
            return Err(format!("names with \"{OWN}\" are for the copies it keeps by itself"));
        }
        let fresh = self.write(&name, present, None, at)?;
        let mut said = format!("Saved as \"{name}\".");
        if let Ok(old) = self.find(&name) {
            let copy = self.next_own();
            std::fs::rename(self.file(&old), self.file(&copy)).map_err(|e| format!("could not put the old \"{old}\" aside: {e}"))?;
            said += &format!(" The one that had that name is kept as {copy}.");
        }
        self.settle(&fresh, &name)?;
        self.note(Now { loaded: Some(name), ..self.now.clone() })?;
        Ok(said)
    }
    /// What it is to become. The one it is now is kept, and that is where `back` goes.
    pub fn load(&mut self, name: &str, present: &Soul, at: &str) -> Result<(Soul, String), String> {
        let name = self.find(name)?;
        let soul = self.read(&name)?.1;
        let copy = self.leave(present, format!("before \"{name}\" was loaded"), at, Some(name.clone()).filter(|n| number(n).is_none()))?;
        Ok((soul, format!("It is \"{name}\" now. \"spider profile back\" returns to what it was, which is kept as {copy}.")))
    }
    /// Keeps it before it starts over.
    pub fn start_over(&mut self, present: &Soul, at: &str) -> Result<String, String> {
        let copy = self.leave(present, "before it started over".into(), at, None)?;
        Ok(format!("It has only its instincts now. \"spider profile back\" returns to what it was, which is kept as {copy}."))
    }
    fn leave(&mut self, present: &Soul, why: String, at: &str, loaded: Option<String>) -> Result<String, String> {
        let copy = self.keep(present, why, at)?;
        let mut back = self.now.back.clone();
        back.push(Step { copy: copy.clone(), was: self.now.loaded.clone() });
        if back.len() > STEPS {
            // Never the first: that is the one from before all the trying out.
            back.remove(1);
        }
        self.note(Now { loaded, back })?;
        Ok(copy)
    }
    pub fn back(&mut self, present: &Soul, at: &str) -> Result<(Soul, String), String> {
        let mut now = self.now.clone();
        let step = now.back.pop().ok_or("there is nothing to go back to; it has not been anyone else")?;
        let (head, soul) = self.read(&step.copy)?;
        now.loaded = step.was;
        let copy = self.keep(present, "before it went back".into(), at)?;
        self.note(now)?;
        Ok((soul, format!("It is again as it was on {}, {}. What it was until now is kept as {copy}.", words(&head["saved"]), words(&head["why"]))))
    }
    pub fn delete(&mut self, name: &str) -> Result<String, String> {
        let name = self.find(name)?;
        std::fs::remove_file(self.file(&name)).map_err(|e| format!("could not delete \"{name}\": {e}"))?;
        let mut now = self.now.clone();
        now.back.retain(|s| s.copy != name);
        now.loaded = now.loaded.filter(|n| *n != name);
        self.note(now)?;
        Ok(format!("\"{name}\" is gone. What the spider knows now has not changed."))
    }
    /// It is nobody in particular any more.
    pub fn forget_name(&mut self) {
        if self.now.loaded.is_some() {
            let _ = self.note(Now { loaded: None, ..self.now.clone() });
        }
    }
    pub fn list(&self) -> Value {
        let (saved, own) = self.names();
        let about = |name: &String| {
            let mut head = self.head(name);
            // One that was renamed by hand goes by its file.
            let why = if head["why"].is_string() { words(&head["why"]) } else { format!("an earlier \"{}\"", words(&head["name"])) };
            json!({"name": name, "saved": words(&head["saved"]), "why": if number(name).is_some() { json!(why) } else { Value::Null }, "petted": head["petted"].take(), "treated": head["treated"].take(), "moved": head["moved"].take(), "choices": head["choices"].take()})
        };
        json!({"loaded": self.now.loaded, "back_to": self.now.back.last().map(|s| &s.copy), "saved": saved.iter().map(about).collect::<Vec<_>>(), "kept": own.iter().map(about).collect::<Vec<_>>()})
    }
}
/// Only what is fit to print, since the file may have come from anywhere.
fn words(v: &Value) -> String {
    v.as_str().unwrap_or("?").chars().filter(|c| c.is_alphanumeric() || " -_:\"".contains(*c)).take(80).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::Brain;
    use crate::style::Hat;

    const AT: &str = "2026-12-30 14:05";
    /// One that was petted so many times.
    fn soul(petted: u32) -> Soul {
        let mut brain = Brain::hatch();
        brain.tally.petted = petted;
        Soul { brain: brain.bytes(), tally: brain.tally, style: Style { hat: if petted % 2 == 1 { Hat::Bow } else { Hat::Crown }, ..Style::default() }, size: 1.25 }
    }
    /// Files say when they were written, so two made in a different second differ by that.
    fn who(got: Result<(Soul, String), String>) -> u32 {
        let got = got.unwrap().0;
        let as_made = soul(got.tally.petted);
        assert_eq!((got.style, got.size, got.brain.len()), (as_made.style, as_made.size, as_made.brain.len()));
        got.tally.petted
    }
    fn shelf(test: &str) -> Shelf {
        let home = std::env::temp_dir().join(format!("spider-profiles-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        Shelf::open(&home)
    }
    fn again(s: &Shelf) -> Shelf {
        Shelf::open(s.dir.parent().unwrap())
    }

    #[test]
    fn an_experiment_can_be_undone() {
        let mut s = shelf("undo");
        assert!(s.back(&soul(1), AT).unwrap_err().contains("nothing to go back"));
        s.save("My own", &soul(1), AT).unwrap();
        // Two others, each of which learned something before it was swapped for the next.
        let bold = soul(20);
        s.save("bold", &bold, AT).unwrap();
        s.save("gentle", &soul(30), AT).unwrap();
        s.save("my OWN", &soul(2), AT).unwrap();
        assert_eq!(s.loaded(), Some("my OWN"));
        let (now, said) = s.load("Bold", &soul(3), AT).unwrap();
        assert!(now == bold && s.loaded() == Some("bold") && said.contains("auto-2"), "{said}");
        assert_eq!(who(s.load("gentle", &soul(21), AT)), 30);
        // Across a restart, one step at a time, to just what it was each time.
        let mut s = again(&s);
        assert_eq!((who(s.back(&soul(31), AT)), s.loaded()), (21, Some("bold")));
        assert_eq!((who(s.back(&soul(22), AT)), s.loaded(), s.can_go_back()), (3, Some("my OWN"), false));
        // What was saved is as it was, and what was only tried out is there too.
        assert_eq!(s.load("bold", &soul(3), AT).unwrap().0, bold);
        let kept = s.list()["kept"].as_array().unwrap().iter().map(|k| k["petted"].as_u64().unwrap()).collect::<Vec<_>>();
        assert_eq!(kept, [3, 22, 31, 21, 3, 1]);
        assert_eq!(s.list()["kept"][5]["why"], "an earlier \"My own\"");
        assert_eq!(who(s.load("auto-1", &soul(20), AT)), 1);
        assert_eq!(s.loaded(), None);
    }
    #[test]
    fn nothing_changes_when_something_is_wrong() {
        let mut s = shelf("wrong");
        s.save("bold", &soul(20), AT).unwrap();
        let before = s.list();
        for (name, hint) in [("nobody", "there is no"), ("", "1 to 24"), ("../brain", "1 to 24"), ("a.b", "1 to 24"), ("con", "1 to 24"), ("LPT1", "1 to 24"), ("x\u{1b}[2J", "1 to 24")] {
            assert!(s.load(name, &soul(1), AT).unwrap_err().contains(hint), "{name}");
            assert!(s.delete(name).is_err() && (name == "nobody" || s.save(name, &soul(1), AT).is_err()), "{name}");
        }
        assert!(s.save("Auto-7", &soul(1), AT).is_err());
        let whole = std::fs::read(s.file("bold")).unwrap();
        let cut = whole.iter().position(|b| *b == b'\n').unwrap() + 1;
        let mut mad = whole.clone();
        // A weight no spider would ever have.
        mad[cut + 16..cut + 20].copy_from_slice(&1e30f32.to_le_bytes());
        for (name, bytes) in [("half", &whole[..whole.len() / 3]), ("headless", &whole[cut..]), ("empty", &[][..]), ("mad", &mad[..])] {
            std::fs::write(s.file(name), bytes).unwrap();
            assert!(s.load(name, &soul(1), AT).unwrap_err().contains("cannot be read"), "{name}");
            assert!(s.list()["saved"].as_array().unwrap().iter().any(|a| a["name"] == name));
            s.delete(name).unwrap();
        }
        assert_eq!(s.list(), before);
        assert_eq!(who(s.load("bold", &soul(1), AT)), 20);
    }
    #[test]
    fn the_way_back_is_kept_however_much_is_tried() {
        let mut s = shelf("many");
        s.save("bold", &soul(20), AT).unwrap();
        for i in 0..60 {
            if i % 9 == 8 { s.start_over(&soul(100 + i), AT).unwrap(); } else { s.load("bold", &soul(100 + i), AT).unwrap(); }
        }
        assert!(s.names().1.len() <= KEPT && s.now.back.len() == STEPS);
        assert!((0..STEPS - 1).all(|i| who(s.back(&soul(7), AT)) == 159 - i as u32));
        assert_eq!(who(s.back(&soul(7), AT)), 100, "the one from before all that");
        // One that is deleted is no longer on the way.
        s.load("bold", &soul(5), AT).unwrap();
        let copy = s.now.back[0].copy.clone();
        s.delete(&copy).unwrap();
        assert!(!s.can_go_back() && s.delete(&copy).is_err());
        s.delete("bold").unwrap();
        assert!(s.loaded().is_none() && s.names().0.is_empty());
    }
    #[test]
    fn wishes_are_plain() {
        assert_eq!(Wish::from(&json!({"load": "bold"})), Some(Wish::Load("bold".into())));
        assert_eq!(Wish::from(&json!({"back": true})), Some(Wish::Back));
        for bad in [json!({}), json!({"back": false}), json!({"load": 4}), json!({"load": "a", "save": "b"}), json!("back"), json!({"eat": "b"})] {
            assert_eq!(Wish::from(&bad), None, "{bad}");
        }
    }
}
