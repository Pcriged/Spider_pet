//! What the spider knows about how the PC is doing, and how it puts that into words.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Topic {
    Cpu,
    Gpu,
    Memory,
    Battery,
    Disk,
}
pub const TOPICS: [Topic; 5] = [Topic::Cpu, Topic::Gpu, Topic::Memory, Topic::Battery, Topic::Disk];
impl Topic {
    pub fn named(word: &str) -> Option<Topic> {
        Some(match word.trim().to_lowercase().as_str() {
            "cpu" | "processor" => Topic::Cpu,
            "gpu" | "graphics" => Topic::Gpu,
            "memory" | "ram" => Topic::Memory,
            "battery" | "power" => Topic::Battery,
            "disk" | "drive" | "storage" => Topic::Disk,
            _ => return None,
        })
    }
}

/// Loads and memory are percentages.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vitals {
    pub cpu: f32,
    pub gpu: f32,
    pub memory: f32,
    /// How full it is and whether it is plugged in; None on a PC without one.
    pub battery: Option<(u8, bool)>,
    pub free_gb: f32,
    pub disk_gb: f32,
}
impl Vitals {
    /// How far gone this is, from 0 for nothing to see to 1. None if the PC has no such thing.
    pub fn level(&self, topic: Topic) -> Option<f32> {
        let level = match topic {
            Topic::Cpu => self.cpu / 100.0,
            Topic::Gpu => self.gpu / 100.0,
            Topic::Memory => self.memory / 100.0,
            Topic::Battery => self.battery.map(|(percent, plugged)| (1.0 - percent as f32 / 100.0) * if plugged { 0.5 } else { 1.0 })?,
            Topic::Disk if self.disk_gb > 0.0 => 1.0 - self.free_gb / self.disk_gb,
            Topic::Disk => return None,
        };
        Some(level.clamp(0.0, 1.0))
    }
    pub fn say(&self, topic: Topic) -> Option<String> {
        let phew = |percent: f32| if percent > 85.0 { ". Phew!" } else { "" };
        Some(match topic {
            Topic::Cpu => format!("Processor at {:.0}%{}", self.cpu, phew(self.cpu)),
            Topic::Gpu => format!("Graphics card at {:.0}%{}", self.gpu, phew(self.gpu)),
            Topic::Memory => format!("Memory {:.0}% full", self.memory),
            Topic::Battery => match self.battery? {
                (100, true) => "Battery full".into(),
                (percent, true) => format!("Battery at {percent}%, charging"),
                (percent, false) if percent <= 30 => format!("Battery down to {percent}%"),
                (percent, false) => format!("Battery at {percent}%"),
            },
            Topic::Disk if self.disk_gb > 0.0 => format!("{:.0} GB of disk left", self.free_gb),
            Topic::Disk => return None,
        })
    }
}

/// Seconds between two things it tells of its own accord, and before it tells the same again unless
/// that has changed. How often it is welcome beyond that is for it to find out.
const GAP: f32 = 300.0;
const AGAIN: f32 = 1800.0;
const CHANGED: f32 = 0.2;

/// What it told, and how long ago.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rounds {
    /// Seconds since, and the level then.
    told: [Option<(f32, f32)>; TOPICS.len()],
}
impl Rounds {
    pub fn tick(&mut self, dt: f32) {
        self.told.iter_mut().flatten().for_each(|t| t.0 += dt);
    }
    pub fn tell(&mut self, topic: Topic, level: f32) {
        self.told[topic as usize] = Some((0.0, level));
    }
    pub fn since(&self, topic: Topic) -> f32 {
        self.told[topic as usize].map_or(1e6, |t| t.0)
    }
    pub fn since_any(&self) -> f32 {
        TOPICS.iter().map(|t| self.since(*t)).fold(1e6, f32::min)
    }
    /// How different it is from what it last said about it, 1 for never having said anything.
    pub fn news(&self, topic: Topic, level: f32) -> f32 {
        self.told[topic as usize].map_or(1.0, |t| ((t.1 - level).abs() * 2.5).min(1.0))
    }
    /// What it could tell now without being a bore.
    pub fn worth_telling(&self, now: &Vitals) -> Vec<Topic> {
        if self.since_any() < GAP {
            return vec![];
        }
        let fresh = |t: &Topic| now.level(*t).is_some_and(|level| self.since(*t) > AGAIN || self.news(*t, level) >= CHANGED * 2.5);
        TOPICS.into_iter().filter(fresh).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: Vitals = Vitals { cpu: 92.4, gpu: 7.0, memory: 63.0, battery: Some((28, false)), free_gb: 210.4, disk_gb: 500.0 };

    #[test]
    fn says_it_plainly() {
        let said: Vec<String> = TOPICS.iter().map(|t| LAPTOP.say(*t).unwrap()).collect();
        assert_eq!(said, ["Processor at 92%. Phew!", "Graphics card at 7%", "Memory 63% full", "Battery down to 28%", "210 GB of disk left"]);
        assert_eq!(Vitals { battery: Some((64, true)), ..LAPTOP }.say(Topic::Battery).unwrap(), "Battery at 64%, charging");
        let desktop = Vitals { battery: None, ..LAPTOP };
        assert_eq!((desktop.say(Topic::Battery), desktop.level(Topic::Battery)), (None, None));
        assert_eq!(Vitals::default().say(Topic::Disk), None);
    }
    #[test]
    fn does_not_go_on_about_it() {
        let mut r = Rounds::default();
        assert_eq!(r.worth_telling(&LAPTOP).len(), 5);
        assert_eq!(r.worth_telling(&Vitals { battery: None, ..LAPTOP }).len(), 4);
        r.tell(Topic::Cpu, 0.924);
        r.tick(200.0);
        assert!(r.worth_telling(&LAPTOP).is_empty(), "it has only just said something");
        r.tick(200.0);
        assert!(r.worth_telling(&LAPTOP).len() == 4 && !r.worth_telling(&LAPTOP).contains(&Topic::Cpu), "nothing new about that");
        assert!(r.worth_telling(&Vitals { cpu: 30.0, ..LAPTOP }).contains(&Topic::Cpu), "that has changed");
        r.tick(2000.0);
        assert_eq!(r.worth_telling(&LAPTOP).len(), 5);
    }
}
