//! The control surface. The same JSON commands arrive over HTTP on 127.0.0.1 or as files in `inbox/`.
//! Commands only animate the spider: there is deliberately no way to click or type through here.
use crate::draw::{Painter, HALF};
use crate::mind::{Act, Button, Health};
use crate::profiles::Wish;
use crate::style::{self, Style};
use crate::vec2::{v, V};
use crate::vitals::Topic;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// What needs the person: a window by part of its title, a box, or whatever is at a spot.
#[derive(Debug)]
pub enum Target {
    Window(String),
    Box { min: V, max: V },
    Spot(V),
}

#[derive(Debug)]
pub enum Order {
    Act(Act),
    Stop,
    Set { auto: Option<bool>, hide_from_capture: Option<bool>, size: Option<f32>, visible: Option<bool>, web_after_mins: Option<f32> },
    DropWeb,
    Write { text: String, secs: Option<f32>, speed: f32 },
    CleanUp,
    Stalk(bool),
    Point { target: Target, text: String },
    PointDone,
    /// Find what is called that, run over and tap on it. The answer is where that was.
    Tap { name: String, window: Option<String>, reply: Option<Sender<Result<Value, String>>> },
    /// Bring in the spider with this name, or change its colour.
    Hatch { accent: Option<String> },
    Leave,
    Progress { label: Option<String>, value: Option<f32>, outcome: Option<bool>, patience: f32 },
    Agent { state: AgentState, text: String, window: Option<String> },
    Climb { window: Option<String> },
    /// Dangle from its title bar.
    Hang { window: Option<String> },
    /// Tell how the PC is doing.
    Check { about: Option<Topic> },
    /// Come to the pointer and cross its front legs there.
    Cross,
    Fly,
    /// A fly as a reward.
    Treat,
    /// Pretend the PC is in this state for a while, to see what it looks like.
    Feel(Health),
    Remind { text: String, secs: f32, when: When },
    TestToast,
    Startup(bool),
    Toggle { climb: Option<bool>, flies: Option<bool>, health: Option<bool>, kick_notifications: Option<bool>, follow_scroll: Option<bool>, tap_typos: Option<bool>, pick_up: Option<bool>, think: Option<bool>, look: Option<bool> },
    /// Change what it looks like, for good.
    Dress { style: Style, size: Option<f32> },
    /// Save it as it is, become another one or go back.
    Profile { wish: Wish, reply: Sender<Result<Value, String>> },
    /// Lose everything it has learned.
    Forget,
    Quit,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AgentState {
    Working,
    Done,
    Needs,
}
#[derive(Debug)]
pub enum When {
    Now,
    InMinutes(u32),
    At(String),
}

/// An order and the name of the spider it is for; None is the resident one.
#[derive(Debug)]
pub struct Errand {
    pub who: Option<String>,
    pub order: Order,
}

#[derive(Clone, Default, Debug)]
pub struct Status {
    /// Last finished ticket of each spider.
    pub finished: HashMap<Option<String>, u64>,
    pub report: Value,
}
#[derive(Default)]
pub struct Board {
    status: Mutex<Status>,
    changed: Condvar,
    issued: Mutex<u64>,
}
impl Board {
    pub fn post(&self, finished: HashMap<Option<String>, u64>, report: Value) {
        let mut s = self.status.lock().unwrap();
        s.report = report;
        if finished != s.finished {
            s.finished = finished;
            self.changed.notify_all();
        }
    }
    pub fn report(&self) -> Value {
        self.status.lock().unwrap().report.clone()
    }
    fn next_ticket(&self) -> u64 {
        let mut n = self.issued.lock().unwrap();
        *n += 1;
        *n
    }
    fn wait_for(&self, (who, ticket): &(Option<String>, u64), limit: Duration) -> bool {
        let guard = self.status.lock().unwrap();
        !self.changed.wait_timeout_while(guard, limit, |s| s.finished.get(who).is_none_or(|n| n < ticket)).unwrap().1.timed_out()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    who: Option<String>,
    accent: Option<String>,
    label: Option<String>,
    value: Option<f32>,
    done: Option<bool>,
    failed: Option<bool>,
    patience: Option<f32>,
    state: Option<String>,
    hot: Option<bool>,
    tired: Option<bool>,
    loaded: Option<bool>,
    in_mins: Option<u32>,
    when: Option<String>,
    climb: Option<bool>,
    flies: Option<bool>,
    health: Option<bool>,
    kick_notifications: Option<bool>,
    follow_scroll: Option<bool>,
    tap_typos: Option<bool>,
    pick_up: Option<bool>,
    think: Option<bool>,
    look: Option<bool>,
    #[serde(rename = "do")]
    verb: String,
    at: Option<[f32; 2]>,
    from: Option<[f32; 2]>,
    to: Option<[f32; 2]>,
    /// Size of the picture the coordinates were read from, when it is not the real screen size.
    of: Option<[f32; 2]>,
    text: Option<String>,
    key: Option<String>,
    secs: Option<f32>,
    speed: Option<f32>,
    times: Option<u32>,
    button: Option<String>,
    down: Option<f32>,
    auto: Option<bool>,
    hide_from_capture: Option<bool>,
    size: Option<f32>,
    visible: Option<bool>,
    web_after_mins: Option<f32>,
    on: Option<bool>,
    window: Option<String>,
    name: Option<String>,
    about: Option<String>,
    #[serde(rename = "box")]
    area: Option<[f32; 4]>,
}

pub fn help() -> Value {
    json!({
        "spider": "A desktop spider that acts out what an AI agent does on this PC. It never clicks or types.",
        "tap": "Shows the person where something is: a button, link, tab or text with that name, or with that in its name. It only points. The reply says which of how many it was and where; the same command again goes to the next. Name the window if you can, or it takes the frontmost one that has it.",
        "send": "POST /do with one command or a list. Add ?wait=1 to get the reply once it has been acted out. Or drop the same JSON as inbox/<name>.json; the file disappears when done.",
        "status": "GET /status",
        "looks": "GET /design in a browser is a page to change its looks on. GET /style lists what there is to choose from, GET /preview.png?body=22aa44&hat=crown&px=300 shows it, and POST /dress {\"style\": {\"hat\": \"crown\"}, \"size\": 1} puts it on and keeps it; what is left out is as it was hatched.",
        "profiles": "GET /profile lists the personalities that are saved: what the spider has learned, and its looks. POST /profile {\"save\": \"name\"} keeps it as it is, {\"load\": \"name\"} makes it that one, {\"back\": true} returns to what it was before that, {\"new\": true} starts over with nothing but instincts, {\"delete\": \"name\"} does away with a saved one.",
        "who": "Add \"who\": \"name\" to any command to use another spider; it arrives on first use, up to five of them.",
        "coordinates": "Screen pixels. If they come from a scaled screenshot, add \"of\": [width, height] of that screenshot.",
        "commands": [
            {"do": "goto", "at": [800, 450]},
            {"do": "click", "at": [800, 450], "times": 2, "button": "left"},
            {"do": "type", "text": "optional, shown on keycaps", "at": [800, 450], "secs": 1.5},
            {"do": "key", "key": "Ctrl+S"},
            {"do": "scroll", "at": [800, 450], "down": 3},
            {"do": "drag", "from": [100, 100], "to": [500, 300]},
            {"do": "say", "text": "Opening settings", "secs": 3},
            {"do": "wave"}, {"do": "hop"}, {"do": "cross"}, {"do": "drop", "to": [800, 450]}, {"do": "home"}, {"do": "sleep"}, {"do": "stop"},
            {"do": "web"}, {"do": "drop_web"},
            {"do": "write", "text": "SOME PIG"}, {"do": "write", "text": "back in 5", "secs": 300, "speed": 2.5}, {"do": "clean"},
            {"do": "stalk", "on": true},
            {"do": "point", "window": "part of a window title", "text": "Needs your OK"},
            {"do": "point", "box": [700, 400, 450, 250], "text": "or a box: x, y, width, height"},
            {"do": "point", "at": [800, 450], "text": "or whatever window is here"},
            {"do": "point_done"},
            {"do": "tap", "name": "Save", "window": "optional window title"},
            {"do": "progress", "label": "Build", "value": 0.4},
            {"do": "progress", "label": "Build", "done": true},
            {"do": "progress", "label": "Build", "failed": true},
            {"do": "agent", "state": "working", "text": "optional", "who": "my-project"},
            {"do": "agent", "state": "needs", "text": "Needs your OK", "window": "optional window title", "who": "my-project"},
            {"do": "agent", "state": "done", "who": "my-project"},
            {"do": "remind", "text": "Stretch", "in_mins": 30},
            {"do": "remind", "text": "Meeting", "when": "2026-12-25 09:00"},
            {"do": "hatch", "who": "helper", "accent": "#5ab0ff"}, {"do": "leave", "who": "helper"},
            {"do": "climb", "window": "optional window title"}, {"do": "hang", "window": "optional window title"}, {"do": "check", "about": "cpu"}, {"do": "fly"}, {"do": "treat"}, {"do": "fall"}, {"do": "play_dead"},
            {"do": "feel", "hot": true, "tired": true, "loaded": true},
            {"do": "test_toast"},
            {"do": "startup", "on": true},
            {"do": "set", "auto": true, "hide_from_capture": false, "size": 1.0, "visible": true, "web_after_mins": 2, "climb": true, "flies": true, "health": true, "kick_notifications": false, "follow_scroll": true, "tap_typos": true, "pick_up": true, "think": true, "look": true},
            {"do": "forget"},
            {"do": "quit"}
        ]
    })
}

fn understand(c: Command, screen: V) -> Result<Order, String> {
    let scale = match c.of {
        Some([w, h]) if w > 0.0 && h > 0.0 => v(screen.x / w, screen.y / h),
        Some(_) => return Err("\"of\" must be a positive [width, height]".into()),
        None => v(1.0, 1.0),
    };
    let point = |p: Option<[f32; 2]>| p.filter(|p| p.iter().all(|n| n.is_finite())).map(|[x, y]| v(x * scale.x, y * scale.y));
    let need = |p: Option<[f32; 2]>, name: &str| point(p).ok_or(format!("\"{}\" needs \"{name}\": [x, y]", c.verb));
    let at = point(c.at);
    let secs = |default: f32| c.secs.filter(|s| s.is_finite()).unwrap_or(default).clamp(0.1, 30.0);
    let clip = |t: &Option<String>, n: usize| t.as_deref().unwrap_or("").chars().take(n).collect::<String>();
    Ok(Order::Act(match c.verb.as_str() {
        "goto" => Act::Goto(need(c.at, "at")?),
        "click" => Act::Click {
            at: need(c.at, "at")?,
            times: c.times.unwrap_or(1).clamp(1, 4),
            button: match c.button.as_deref() {
                None | Some("left") => Button::Left,
                Some("right") => Button::Right,
                Some("middle") => Button::Middle,
                Some(b) => return Err(format!("unknown button \"{b}\"")),
            },
        },
        "type" => {
            let text = clip(&c.text, 400);
            let natural = if text.is_empty() { 1.0 } else { (text.chars().count() as f32 / 13.0).clamp(0.5, 6.0) };
            Act::Type { at, text, secs: secs(natural) }
        }
        "key" => Act::Key { at, label: clip(&c.key.clone().or(c.text.clone()), 18) },
        "scroll" => Act::Scroll { at, down: c.down.filter(|d| d.is_finite() && *d != 0.0).unwrap_or(3.0).clamp(-8.0, 8.0) },
        "drag" => Act::Drag { from: need(c.from, "from")?, to: need(c.to, "to")? },
        "say" => Act::Say { text: clip(&c.text, 160), secs: secs(3.0) },
        "wave" => Act::Wave,
        "hop" => Act::Hop,
        "drop" => Act::Drop { to: need(c.to.or(c.at), "to")? },
        "home" => Act::Home,
        "sleep" => Act::Sleep,
        "web" => Act::Weave,
        "stalk" => return Ok(Order::Stalk(c.on.unwrap_or(true))),
        "point" => {
            let target = match (&c.window, c.area) {
                (Some(title), _) if !title.trim().is_empty() => Target::Window(clip(&c.window, 200)),
                (_, Some([x, y, w, h])) => {
                    let (min, size) = (need(Some([x, y]), "box")?, need(Some([w, h]), "box")?);
                    if size.x < 1.0 || size.y < 1.0 {
                        return Err("\"box\" is [x, y, width, height]".into());
                    }
                    Target::Box { min, max: min + size }
                }
                _ => Target::Spot(point(c.at).ok_or("\"point\" needs \"window\", \"box\" or \"at\"")?),
            };
            let text = clip(&c.text, 90);
            return Ok(Order::Point { target, text: if text.trim().is_empty() { "This needs you".into() } else { text } });
        }
        "point_done" => return Ok(Order::PointDone),
        "fall" => Act::Fall,
        "play_dead" => Act::PlayDead { secs: secs(5.0) },
        "progress" => {
            let outcome = if c.failed == Some(true) { Some(false) } else { c.done.filter(|d| *d) };
            return Ok(Order::Progress {
                label: c.label.as_ref().or(c.text.as_ref()).map(|t| t.chars().take(28).collect()),
                value: c.value.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0)),
                outcome,
                patience: c.patience.filter(|p| p.is_finite()).unwrap_or(1800.0).clamp(5.0, 86400.0),
            });
        }
        "agent" => {
            let state = match c.state.as_deref() {
                Some("working") => AgentState::Working,
                Some("done") => AgentState::Done,
                Some("needs") => AgentState::Needs,
                _ => return Err("\"agent\" needs \"state\": \"working\", \"done\" or \"needs\"".into()),
            };
            return Ok(Order::Agent { state, text: clip(&c.text, 90), window: c.window.clone().filter(|w| !w.trim().is_empty()) });
        }
        "remind" => {
            let text = clip(&c.text, 120);
            if text.trim().is_empty() {
                return Err("\"remind\" needs \"text\"".into());
            }
            let when = match (c.in_mins, &c.when) {
                (Some(m), _) => When::InMinutes(m.min(525_600)),
                (_, Some(t)) => When::At(crate::reminders::next_time(t, "2000-01-01 00:00").map(|_| t.clone()).ok_or("the time should look like 09:00 or 2026-12-25 09:00")?),
                _ => When::Now,
            };
            return Ok(Order::Remind { text, secs: secs(14.0), when });
        }
        "hatch" => return Ok(Order::Hatch { accent: c.accent.clone() }),
        "leave" => return Ok(Order::Leave),
        "climb" => return Ok(Order::Climb { window: c.window.clone().filter(|w| !w.trim().is_empty()) }),
        "cross" => return Ok(Order::Cross),
        "hang" => return Ok(Order::Hang { window: c.window.clone().filter(|w| !w.trim().is_empty()) }),
        "check" => return Ok(Order::Check {
            about: match c.about.as_deref().filter(|w| !w.trim().is_empty()) {
                Some(word) => Some(Topic::named(word).ok_or(format!("cannot tell about \"{}\"; it knows cpu, gpu, memory, battery and disk", word.trim()))?),
                None => None,
            },
        }),
        "tap" => {
            let name = clip(&c.name, 80).trim().to_string();
            if name.is_empty() {
                return Err("\"tap\" needs \"name\": what the button, link or text says".into());
            }
            return Ok(Order::Tap { name, window: c.window.clone().filter(|w| !w.trim().is_empty()), reply: None });
        }
        "fly" => return Ok(Order::Fly),
        "treat" => return Ok(Order::Treat),
        "feel" => return Ok(Order::Feel(Health { hot: c.hot.unwrap_or(false), tired: c.tired.unwrap_or(false), loaded: c.loaded.unwrap_or(false) })),
        "test_toast" => return Ok(Order::TestToast),
        "startup" => return Ok(Order::Startup(c.on.unwrap_or(true))),
        "write" => {
            let text = clip(&c.text, 80);
            if !crate::lettering::writable(&text) {
                return Err("\"write\" needs \"text\" with letters it knows: A-Z, 0-9 and common punctuation".into());
            }
            return Ok(Order::Write { text, secs: c.secs.filter(|s| s.is_finite()).map(|s| s.clamp(2.0, 86400.0)), speed: c.speed.filter(|s| s.is_finite()).unwrap_or(1.0).clamp(0.1, 20.0) });
        }
        "clean" => return Ok(Order::CleanUp),
        "drop_web" => return Ok(Order::DropWeb),
        "forget" => return Ok(Order::Forget),
        "stop" => return Ok(Order::Stop),
        "quit" => return Ok(Order::Quit),
        "set" => return Ok(Order::Set { auto: c.auto, hide_from_capture: c.hide_from_capture, size: c.size.filter(|s| s.is_finite()).map(|s| s.clamp(0.4, 3.0)), visible: c.visible, web_after_mins: c.web_after_mins.filter(|m| m.is_finite()).map(|m| m.clamp(0.0, 600.0)) }),
        other => return Err(format!("unknown command \"{other}\"; GET / lists them all")),
    }))
}

pub fn parse(body: &str, screen: V) -> Result<Vec<Errand>, String> {
    let json: Value = serde_json::from_str(body.trim_start_matches('\u{feff}')).map_err(|e| format!("not JSON: {e}"))?;
    let items = match json {
        Value::Array(a) => a,
        one => vec![one],
    };
    if items.len() > 64 {
        return Err("at most 64 commands at once".into());
    }
    let mut errands = vec![];
    for item in items {
        let c: Command = serde_json::from_value(item).map_err(|e| e.to_string())?;
        let who = c.who.as_deref().map(|w| w.trim().chars().take(24).collect::<String>()).filter(|w| !w.is_empty());
        let toggle = Order::Toggle { climb: c.climb, flies: c.flies, health: c.health, kick_notifications: c.kick_notifications, follow_scroll: c.follow_scroll, tap_typos: c.tap_typos, pick_up: c.pick_up, think: c.think, look: c.look };
        let setting = c.verb == "set";
        errands.push(Errand { who: who.clone(), order: understand(c, screen)? });
        if setting {
            errands.push(Errand { who, order: toggle });
        }
    }
    Ok(errands)
}

#[derive(Clone)]
pub struct Desk {
    pub orders: Sender<Errand>,
    pub board: Arc<Board>,
    pub screen: V,
}
/// Orders that are on their way: what to wait for, and what came of looking for things to tap on.
struct Submitted {
    ticket: (Option<String>, u64),
    taps: Vec<Result<Value, String>>,
}
impl Desk {
    fn submit(&self, body: &str) -> Result<Submitted, String> {
        let mut orders = parse(body, self.screen)?;
        let mut answers = vec![];
        for e in &mut orders {
            if let Order::Tap { reply, .. } = &mut e.order {
                let (tx, answer) = channel();
                *reply = Some(tx);
                answers.push(answer);
            }
        }
        let who = orders.last().and_then(|e| e.who.clone());
        let ticket = self.board.next_ticket();
        let receipt = Errand { who: who.clone(), order: Order::Act(Act::Done(ticket)) };
        for o in orders.into_iter().chain([receipt]) {
            self.orders.send(o).map_err(|_| "the spider has left".to_string())?;
        }
        let until = Instant::now() + WAIT_LIMIT;
        let taps = answers.into_iter().map(|a| a.recv_timeout(until.saturating_duration_since(Instant::now())).unwrap_or(Err("the spider did not answer".into()))).collect();
        Ok(Submitted { ticket: (who, ticket), taps })
    }
    fn profile(&self, wish: Option<Wish>) -> (u32, Value) {
        let Some(wish) = wish else { return (400, json!({"error": "one of save, load, delete (with a name), back or new (with true) is needed"})) };
        let (reply, answer) = channel();
        if self.orders.send(Errand { who: None, order: Order::Profile { wish, reply } }).is_err() {
            return (503, json!({"error": "the spider has left"}));
        }
        match answer.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(said)) => (200, said),
            Ok(Err(e)) => (400, json!({ "error": e })),
            Err(_) => (503, json!({"error": "the spider did not answer"})),
        }
    }
}

/// What the designer page has to choose from, and what the spider has on now.
fn wardrobe(worn: &Value) -> Value {
    let names = |all: Vec<&'static str>| json!(all);
    let mut build: serde_json::Map<String, Value> = style::BUILD.iter().map(|(name, least, most)| (name.to_string(), json!([style::neat(*least), style::neat(*most)]))).collect();
    // The page has no use for a spider that fills it.
    build.insert("size".into(), json!([0.5, 2.0]));
    json!({
        "style": Value::from(Style::from(worn["style"].clone())), "size": worn["size"].as_f64().unwrap_or(1.0),
        "pattern": names(style::PATTERNS.iter().map(|p| p.0).collect()), "hat": names(style::HATS.iter().map(|h| h.0).collect()), "build": build,
        "presets": style::presets().iter().map(|(name, style)| json!({"name": name, "style": style})).collect::<Vec<_>>(),
    })
}
/// A picture of a spider like that, facing whoever looks.
fn preview(query: &str) -> Option<Vec<u8>> {
    let px = query.split('&').find_map(|q| q.strip_prefix("px=")).and_then(|n| n.parse().ok()).unwrap_or(300u32).clamp(32, 800);
    let mut painter = Painter::new([0; 3], None);
    painter.style = Style::from_query(query);
    painter.portrait(px as f32 / (HALF * 0.75), px, std::f32::consts::FRAC_PI_2)?.encode_png().ok()
}

const WAIT_LIMIT: Duration = Duration::from_secs(20);

pub fn serve_http(port: u16, desk: Desk) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let desk = desk.clone();
            std::thread::spawn(move || drop(answer(stream, port, &desk)));
        }
    });
    Ok(())
}

fn answer(stream: TcpStream, port: u16, desk: &Desk) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut out = stream.try_clone()?;
    let mut input = BufReader::new(stream.take(64 * 1024));
    let mut first = String::new();
    input.read_line(&mut first)?;
    let own = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let (mut length, mut host, mut from_web_page, mut from_own_page) = (0usize, String::new(), false, false);
    let mut elsewhere = false;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').unwrap_or((&line, ""));
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap_or(0),
            "host" => host = value.trim().to_string(),
            "origin" => {
                from_own_page = value.trim().strip_prefix("http://").is_some_and(|o| own.iter().any(|h| h == o));
                from_web_page = true;
            }
            // Pictures and links on other pages come without an origin, but browsers say so here.
            "sec-fetch-site" => elsewhere = !["same-origin", "none"].contains(&value.trim()),
            _ => {}
        }
    }
    let mut parts = first.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    // Web pages can reach localhost too, so anything that looks like a browser script is turned away.
    // The one exception is the designer page, which may dress the spider and nothing else.
    let dressing = from_own_page && (method, path) == ("POST", "/dress");
    if from_web_page && !dressing || elsewhere || !own.contains(&host) {
        return respond(&mut out, 403, JSON, &pretty(&json!({"error": "local programs only"}))?);
    }
    match (method, path) {
        ("GET", "/design") => return respond(&mut out, 200, "text/html; charset=utf-8", include_bytes!("designer.html")),
        ("GET", "/preview.png") => {
            if let Some(png) = preview(query) {
                return respond(&mut out, 200, "image/png", &png);
            }
        }
        _ => {}
    }
    let (code, reply) = {
        match (method, path) {
            ("GET", "/") => (200, help()),
            ("GET", "/style") => (200, wardrobe(&desk.board.report())),
            ("GET", "/status") => (200, desk.board.report()),
            ("GET", "/profile") => desk.profile(Some(Wish::List)),
            ("POST", "/do" | "/dress" | "/profile") if length > 60 * 1024 => (413, json!({"error": "too long"})),
            ("POST", "/do") => {
                let mut body = vec![0; length];
                input.read_exact(&mut body)?;
                match desk.submit(&String::from_utf8_lossy(&body)) {
                    Err(e) => (400, json!({ "error": e })),
                    Ok(Submitted { ticket, taps }) => {
                        let mut reply = json!({"ok": true});
                        if query.split('&').any(|q| q == "wait=1") {
                            reply["acted_out"] = json!(desk.board.wait_for(&ticket, WAIT_LIMIT));
                        }
                        match taps.into_iter().collect::<Result<Vec<_>, _>>() {
                            Ok(taps) if taps.is_empty() => (200, reply),
                            Ok(taps) => {
                                reply["tapped"] = json!(taps);
                                (200, reply)
                            }
                            Err(e) => (404, json!({ "error": e })),
                        }
                    }
                }
            }
            ("POST", "/profile") => {
                let mut body = vec![0; length];
                input.read_exact(&mut body)?;
                desk.profile(serde_json::from_slice(&body).ok().and_then(|v| Wish::from(&v)))
            }
            ("POST", "/dress") => {
                let mut body = vec![0; length];
                input.read_exact(&mut body)?;
                match serde_json::from_slice::<Value>(&body) {
                    Ok(wish) if wish["style"].is_object() => {
                        let size = wish["size"].as_f64().map(|n| (n as f32).clamp(style::SIZE.0, style::SIZE.1));
                        let order = Order::Dress { style: wish["style"].clone().into(), size };
                        match desk.orders.send(Errand { who: None, order }) {
                            Ok(()) => (200, json!({"ok": true})),
                            Err(_) => (503, json!({"error": "the spider has left"})),
                        }
                    }
                    _ => (400, json!({"error": "\"style\" is needed, as in GET /style"})),
                }
            }
            _ => (404, json!({"error": "GET / explains the API"})),
        }
    };
    respond(&mut out, code, JSON, &pretty(&reply)?)
}

const JSON: &str = "application/json";
/// Nothing from anywhere else gets into the page, and the page gets into no other.
const SHUT: &str = "default-src 'none'; img-src 'self' data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

fn pretty(reply: &Value) -> std::io::Result<Vec<u8>> {
    Ok((serde_json::to_string_pretty(reply)? + "\n").into_bytes())
}
fn respond(out: &mut TcpStream, code: u32, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(out, "HTTP/1.1 {code} \r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: {SHUT}\r\nConnection: close\r\n\r\n", body.len())?;
    out.write_all(body)
}

/// Lets agents that can only reach the project folder drive the spider with files.
pub fn watch_inbox(home: PathBuf, desk: Desk) {
    let inbox = home.join("inbox");
    let _ = std::fs::create_dir_all(&inbox);
    for stale in letters(&inbox) {
        let _ = std::fs::remove_file(stale);
    }
    std::thread::spawn(move || {
        let mut heartbeat: Option<Instant> = None;
        loop {
            for letter in letters(&inbox) {
                read_letter(&letter, &desk);
                heartbeat = None;
            }
            if heartbeat.is_none_or(|t| t.elapsed() > Duration::from_secs(20)) {
                heartbeat = Some(Instant::now());
                let _ = std::fs::write(home.join("status.json"), desk.board.report().to_string());
            }
            std::thread::sleep(Duration::from_millis(60));
        }
    });
}

fn letters(inbox: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(inbox).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    found.sort();
    found
}

fn read_letter(letter: &Path, desk: &Desk) {
    let mut outcome = Err(String::new());
    // A file may be seen half-written, so give it a moment before calling it wrong.
    for _ in 0..6 {
        outcome = std::fs::read_to_string(letter).map_err(|e| e.to_string()).and_then(|t| desk.submit(&t));
        if outcome.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    match outcome {
        Ok(Submitted { ticket, taps }) => {
            if let Some(Err(e)) = taps.into_iter().find(Result::is_err) {
                let _ = std::fs::write(letter.with_extension("error.txt"), e);
            }
            desk.board.wait_for(&ticket, WAIT_LIMIT);
        }
        Err(e) => drop(std::fs::write(letter.with_extension("error.txt"), e)),
    }
    let _ = std::fs::remove_file(letter);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_needs_a_name() {
        let tap = |body: &str| match parse(body, v(1920.0, 1080.0)).map(|mut o| o.remove(0).order) {
            Ok(Order::Tap { name, window, reply: None }) => Ok((name, window)),
            Ok(other) => panic!("{other:?}"),
            Err(e) => Err(e),
        };
        assert_eq!(tap(r#"{"do": "tap", "name": " Save as ", "window": "Word"}"#), Ok(("Save as".into(), Some("Word".into()))));
        assert_eq!(tap(r#"{"do": "tap", "name": "Save", "window": " "}"#), Ok(("Save".into(), None)));
        assert!(tap(r#"{"do": "tap", "name": "  "}"#).unwrap_err().contains("name"));
        assert!(tap(r#"{"do": "tap"}"#).is_err());
    }
    #[test]
    fn whoever_asks_for_a_tap_hears_what_came_of_it() {
        let (orders, desk_side) = channel::<Errand>();
        let desk = Desk { orders, board: Arc::new(Board::default()), screen: v(1920.0, 1080.0) };
        let spider = std::thread::spawn(move || {
            let mut seen = vec![];
            for Errand { order, .. } in desk_side {
                match order {
                    Order::Tap { name, reply, .. } => {
                        let found = name != "Nope";
                        let _ = reply.unwrap().send(if found { Ok(json!({ "nth": 1 })) } else { Err("no".into()) });
                        seen.push(name);
                    }
                    Order::Act(Act::Done(_)) => seen.push("done".into()),
                    other => panic!("{other:?}"),
                }
            }
            seen
        });
        let done = desk.submit(r#"[{"do": "tap", "name": "Save"}, {"do": "tap", "name": "Nope"}]"#).unwrap();
        assert_eq!(done.taps, [Ok(json!({ "nth": 1 })), Err("no".into())]);
        drop(desk);
        assert_eq!(spider.join().unwrap(), ["Save", "Nope", "done"]);
    }
    #[test]
    fn scales_screenshot_coordinates() {
        let o = parse(r#"{"do":"goto","at":[640,400],"of":[1280,800]}"#, v(2560.0, 1600.0)).unwrap();
        assert!(matches!(o[0].order, Order::Act(Act::Goto(p)) if p == v(1280.0, 800.0)));
    }
    #[test]
    fn explains_mistakes() {
        for (bad, hint) in [(r#"{"do":"click"}"#, "at"), (r#"{"do":"dance"}"#, "unknown command"), (r#"{"do":"goto","att":[1,2]}"#, "att"), ("{", "not JSON")] {
            let e = parse(bad, v(1.0, 1.0)).unwrap_err();
            assert!(e.contains(hint), "{e}");
        }
    }
    /// What a request gets back, and what the spider hears of it.
    fn ask(request: &str, headers: &[&str], body: &str) -> (u32, String, Vec<Errand>) {
        let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
        let (orders, heard) = std::sync::mpsc::channel();
        let board = Arc::new(Board::default());
        board.post(HashMap::new(), json!({"size": 1.25, "style": {"hat": "crown"}}));
        serve_http(port, Desk { orders, board, screen: v(1920.0, 1200.0) }).unwrap();
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let headers: String = headers.iter().map(|h| h.replace("OWN", &format!("127.0.0.1:{port}")) + "\r\n").collect();
        write!(s, "{request} HTTP/1.1\r\nContent-Length: {}\r\n{headers}\r\n{body}", body.len()).unwrap();
        let mut reply = vec![];
        s.read_to_end(&mut reply).unwrap();
        let cut = reply.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let code = String::from_utf8_lossy(&reply[9..12]).parse().unwrap();
        (code, String::from_utf8_lossy(&reply[cut + 4..]).into_owned(), heard.try_iter().collect())
    }
    const OWN: &str = "Host: OWN";
    const PAGE: &str = "Origin: http://OWN";

    #[test]
    fn the_designer_dresses_the_spider() {
        let (code, page, _) = ask("GET /design", &[OWN, "Sec-Fetch-Site: none"], "");
        assert!(code == 200 && page.contains("<title>Spider designer</title>"));
        let (_, choices, _) = ask("GET /style", &[OWN, "Sec-Fetch-Site: same-origin"], "");
        let choices: Value = serde_json::from_str(&choices).unwrap();
        assert_eq!((&choices["build"]["legs"], &choices["build"]["belly"]), (&json!([0.6, 1.6]), &json!([0.75, 1.3])));
        assert_eq!((&choices["style"]["hat"], &choices["style"]["body"], &choices["size"]), (&json!("crown"), &json!("#222128"), &json!(1.25)));
        let (code, png, _) = ask("GET /preview.png?body=ffffff&px=64", &[OWN], "");
        assert!(code == 200 && png.contains("PNG"));
        let (code, _, heard) = ask("POST /dress", &[OWN, PAGE, "Sec-Fetch-Site: same-origin"], r#"{"style": {"hat": "bow"}, "size": 90}"#);
        assert_eq!(code, 200);
        assert!(matches!(&heard[..], [Errand { who: None, order: Order::Dress { style, size: Some(size) } }] if *style == Style { hat: style::Hat::Bow, ..Style::default() } && *size == style::SIZE.1));
        for bad in ["", "{", "{}", r#"{"style": 4}"#] {
            let (code, _, heard) = ask("POST /dress", &[OWN], bad);
            assert!(code == 400 && heard.is_empty(), "{bad}");
        }
    }
    #[test]
    fn profiles_are_asked_for_and_answered() {
        let (orders, heard) = channel();
        let desk = Desk { orders, board: Arc::new(Board::default()), screen: v(100.0, 100.0) };
        let spider = std::thread::spawn(move || {
            heard.into_iter().map(|e: Errand| {
                let Order::Profile { wish, reply } = e.order else { panic!() };
                reply.send(if wish == Wish::Back { Err("nowhere to go".into()) } else { Ok(json!({"said": "done"})) }).unwrap();
                wish
            }).collect::<Vec<_>>()
        });
        assert_eq!(desk.profile(Some(Wish::Load("bold".into()))), (200, json!({"said": "done"})));
        assert_eq!(desk.profile(Some(Wish::Back)), (400, json!({"error": "nowhere to go"})));
        assert_eq!(desk.profile(None).0, 400);
        drop(desk);
        assert_eq!(spider.join().unwrap(), [Wish::Load("bold".into()), Wish::Back]);
        // And over the wire: nonsense never gets as far as the spider.
        let (code, _, heard) = ask("POST /profile", &[OWN], r#"{"load": 5}"#);
        assert!(code == 400 && heard.is_empty());
    }
    #[test]
    fn other_web_pages_are_turned_away() {
        let dress = r#"{"style": {"hat": "bow"}}"#;
        for (request, headers, body) in [
            ("POST /dress", vec![OWN, "Origin: https://example.com"], dress),
            ("POST /dress", vec![OWN, "Origin: http://OWN.example.com"], dress),
            ("POST /dress", vec![OWN, "Origin: null"], dress),
            ("POST /dress", vec![OWN, PAGE, "Origin: https://example.com"], dress),
            ("POST /dress", vec!["Host: example.com", PAGE], dress),
            ("POST /do", vec![OWN, "Origin: https://example.com"], r#"{"do": "hop"}"#),
            // Not even its own page can do more than it is for.
            ("POST /profile", vec![OWN, PAGE], r#"{"load": "bold"}"#),
            ("GET /profile", vec![OWN, "Sec-Fetch-Site: cross-site"], ""),
            ("POST /do", vec![OWN, PAGE], r#"{"do": "quit"}"#),
            ("GET /design", vec![OWN, "Sec-Fetch-Site: cross-site"], ""),
            ("GET /preview.png", vec![OWN, "Sec-Fetch-Site: same-site"], ""),
            ("GET /status", vec!["Host: example.com"], ""),
        ] {
            let (code, _, heard) = ask(request, &headers, body);
            assert!(code == 403 && heard.is_empty(), "{request} {headers:?}: {code}");
        }
        assert_eq!(ask("POST /do", &[OWN], r#"{"do": "hop"}"#).0, 200);
    }
    #[test]
    fn it_can_be_asked_how_the_pc_is() {
        let about = |json: &str| match &parse(json, v(100.0, 100.0)).map(|mut e| e.remove(0).order) {
            Ok(Order::Check { about }) => Ok(*about),
            Ok(other) => panic!("{other:?}"),
            Err(e) => Err(e.clone()),
        };
        assert_eq!(about(r#"{"do": "check"}"#), Ok(None));
        assert_eq!(about(r#"{"do": "check", "about": " RAM "}"#), Ok(Some(Topic::Memory)));
        assert!(about(r#"{"do": "check", "about": "the weather"}"#).unwrap_err().contains("the weather"));
    }
    #[test]
    fn every_command_in_the_help_is_real() {
        for c in help()["commands"].as_array().unwrap() {
            parse(&c.to_string(), v(100.0, 100.0)).unwrap();
        }
    }
}
