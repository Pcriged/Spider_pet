//! Command line for the desktop spider.
use serde_json::{json, Value};
use spider_core::config;
use std::io::{IsTerminal, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

const HELP: &str = r#"Talk to the desktop spider.

  spider write <text> [flags]         weave words into a web (also: charlotte <text>)
         --slow | --fast | --speed <n>    how fast; 1 is normal, 3 is three times that
         --for <30s | 5m | 2h>            take it down after a while
  spider say <text>                   speech bubble
         leave the text out of write or say to use what is piped in:  hostname | spider write --fast
  spider remind <20m | 2h | 09:00> <text>
  spider run [--name <label>] <command...>
                                      run anything and show it as a progress web
  spider progress <label> <percent | done | failed>
  spider point <window title> [text]  call for attention at a window; "spider point done" ends it

  spider tap <name> [--in <window title>]
                                      show where a button, link or text with that name is, without
                                      clicking it; again for the next one

  spider web                          spin a web
  spider clean                        roll the web into a ball and toss it
  spider drop                         just let it fall
  spider goto <x> <y>
  spider scroll [up | down] [notches] act out scrolling the window in front
  spider stalk [on | off]
  spider treat                        a fly for what it just did, worth twice a petting
  spider think [on | off]             decide for itself and learn, or just follow its habits
  spider design                       open the page to change its looks on
  spider popups                       whose notifications it has learned to leave alone
  spider check [cpu | gpu | memory | battery | disk]
                                      come and tell how the PC is doing
  spider profile                      the personalities that are saved: what it learned, and its looks
  spider profile save <name>          keep it as it is now
  spider profile load <name>          make it that one; what it is now is kept too
  spider profile back                 return to what it was before that
  spider profile new                  start over with nothing but instincts, and see what becomes of it
  spider profile delete <name>
  spider forget                       lose all it has learned about you
  spider cross                        stop! It comes to the pointer and crosses its front legs there
  spider climb | hang | fly | wave | hop | home | sleep | stop
  spider start | quit | status

  spider --as <name> ...              use another spider, which comes when first called
  spider '<json>'                     anything else the API can do; see the README

  spiderctl install                   make "spider" and "charlotte" work in every terminal
  spiderctl uninstall
  spiderctl agent <working|done|needs> [text]     for agent hooks"#;

/// What `spider profile ...` asks for; None if it makes no sense, and no wish for the list.
fn wish(words: &[&str]) -> Option<Option<Value>> {
    let name = words.get(1..).map(|w| w.join(" ")).filter(|n| !n.is_empty());
    Some(match (words.first().copied(), name) {
        (None | Some("list"), None) => None,
        (Some(what @ ("save" | "load" | "delete")), Some(name)) => Some(json!({ what: name })),
        (Some("back" | "unload"), None) => Some(json!({"back": true})),
        (Some("new"), None) => Some(json!({"new": true})),
        _ => return None,
    })
}
fn profile(words: &[&str]) -> Result<String, String> {
    let wish = wish(words).ok_or("it is: spider profile [save <name> | load <name> | back | new | delete <name>]")?;
    let reply = match &wish {
        Some(wish) => send("POST", "/profile", &wish.to_string()),
        None => send("GET", "/profile", ""),
    };
    let read = |text: &str| serde_json::from_str::<Value>(text).unwrap_or_default();
    let reply = read(&reply.map_err(|e| read(&e)["error"].as_str().map_or(e.clone(), String::from))?);
    Ok(reply["said"].as_str().map_or_else(|| profiles(&reply), String::from))
}
fn profiles(all: &Value) -> String {
    let list = |of: &str| all[of].as_array().cloned().unwrap_or_default();
    let line = |p: &Value| {
        let mark = if p["name"] == all["loaded"] { "*" } else { " " };
        let why = p["why"].as_str().map_or(String::new(), |w| format!("  ({w})"));
        format!("{mark} {:<24} {}  petted {}, treated {}, moved {}, {} choices{why}", p["name"].as_str().unwrap_or("?"), p["saved"].as_str().unwrap_or("?"), p["petted"], p["treated"], p["moved"], p["choices"])
    };
    let mut lines: Vec<String> = list("saved").iter().map(line).collect();
    if lines.is_empty() {
        lines.push("None saved yet. \"spider profile save <name>\" keeps the spider as it is now.".into());
    } else if all["loaded"].is_string() {
        lines.push("* It started from this one and goes on learning. Save it again to keep that.".into());
    }
    let kept = list("kept");
    if !kept.is_empty() {
        lines.extend([String::new(), "Kept by itself, to load like any other:".into()]);
        lines.extend(kept.iter().map(line));
    }
    if let Some(copy) = all["back_to"].as_str() {
        lines.push(format!("\"spider profile back\" returns to {copy}."));
    }
    lines.join("\n")
}

fn popups(status: &Value) -> String {
    let mut lines: Vec<String> = vec![];
    for (name, app) in status["popups"].as_object().into_iter().flatten() {
        let does = if app["left_alone"] == true { "left alone" } else { "kicked away" };
        lines.push(format!("{does:<12} {name}  (reached for {}, closed {}, ignored {})", app["reached"], app["closed"], app["ignored"]));
    }
    if status["kick_notifications"] != true {
        lines.insert(0, "Kicking notifications is off, so all of them are left alone.".into());
    } else if lines.is_empty() {
        lines.push("Nothing learned yet, so all of them are kicked away.".into());
    }
    lines.join("\n")
}

fn send(method: &str, path: &str, body: &str) -> Result<String, String> {
    let port = config::load(&config::home_dir()).port;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(600)).map_err(|_| "the spider is not running".to_string())?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(25)));
    write!(s, "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).map_err(|e| e.to_string())?;
    let mut reply = String::new();
    s.read_to_string(&mut reply).map_err(|e| e.to_string())?;
    let (head, body) = reply.split_once("\r\n\r\n").unwrap_or(("", &reply));
    if head.contains(" 200") { Ok(body.trim().to_string()) } else { Err(body.trim().to_string()) }
}
fn tell(command: Value) -> Result<String, String> {
    send("POST", "/do", &command.to_string())
}

fn launch(words: &[String]) -> std::io::Result<std::process::Child> {
    let direct = Command::new(&words[0]).args(&words[1..]).spawn();
    // Things like npm are batch files on Windows, which only cmd can start.
    if cfg!(windows) && direct.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        return Command::new("cmd").arg("/C").args(words).spawn();
    }
    direct
}

/// Runs a command as if it had been typed directly, with the spider keeping score.
fn run(mut words: Vec<String>) -> ExitCode {
    let mut label = None;
    if words.first().is_some_and(|w| w == "--name") && words.len() > 2 {
        label = Some(words.remove(1));
        words.remove(0);
    }
    if words.is_empty() {
        eprintln!("{HELP}");
        return ExitCode::from(2);
    }
    let label = label.unwrap_or_else(|| words.iter().take(2).cloned().collect::<Vec<_>>().join(" "));
    let key = format!("{}|{}", std::env::current_dir().unwrap_or_default().display(), words.join(" "));
    let log = config::home_dir().join("runs.json");
    let mut runs: Value = std::fs::read_to_string(&log).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    let usual = runs[&key].as_f64().filter(|s| *s > 1.0);

    let mut child = match launch(&words) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("spiderctl: cannot start {}: {e}", words[0]);
            return ExitCode::from(127);
        }
    };
    let started = Instant::now();
    let mut next_news = Duration::ZERO;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code().unwrap_or(1),
            Ok(None) => {}
            Err(_) => break 1,
        }
        if started.elapsed() >= next_news {
            next_news += Duration::from_secs(1);
            let mut news = json!({"do": "progress", "label": label, "patience": 12});
            if let Some(usual) = usual {
                // Past the usual time, slow down rather than sit at 100%.
                let t = started.elapsed().as_secs_f64() / usual;
                news["value"] = json!(if t < 0.9 { t } else { 0.9 + 0.09 * (1.0 - (-(t - 0.9) * 3.0).exp()) });
            }
            let _ = tell(news);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let _ = tell(if status == 0 { json!({"do": "progress", "label": label, "done": true}) } else { json!({"do": "progress", "label": label, "failed": true}) });
    if status == 0 {
        runs[&key] = json!((started.elapsed().as_secs_f64() * 10.0).round() / 10.0);
        let _ = std::fs::write(log, runs.to_string());
    }
    ExitCode::from(status.clamp(0, 255) as u8)
}

/// Never fails and says nothing: a sleeping spider must not get in an agent's way.
fn agent(state: &str, text: String) -> ExitCode {
    let mut input = String::new();
    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut input);
    let hook: Value = serde_json::from_str(&input).unwrap_or(Value::Null);
    let cwd = hook["cwd"].as_str().map(String::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_default().display().to_string());
    let project = cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("agent").to_string();
    let text = if text.is_empty() && state == "needs" { hook["message"].as_str().unwrap_or("Needs you").to_string() } else { text };
    let _ = tell(json!({"do": "agent", "state": state, "text": text, "who": project}));
    ExitCode::SUCCESS
}

/// "90", "45s", "20m" or "2h" in seconds; bare numbers count in `unit`.
fn duration(text: &str, unit: u32) -> Option<u32> {
    let (number, scale) = match text.trim().to_ascii_lowercase() {
        t if t.ends_with('s') => (t.trim_end_matches('s').to_string(), 1),
        t if t.ends_with('m') => (t.trim_end_matches('m').to_string(), 60),
        t if t.ends_with('h') => (t.trim_end_matches('h').to_string(), 3600),
        t => (t, unit),
    };
    number.parse::<f32>().ok().filter(|n| *n >= 0.0 && *n < 1e6).map(|n| (n * scale as f32) as u32)
}

/// Turns the words of a command into what the API understands. None if it makes no sense.
fn understand(words: &[&str]) -> Option<Value> {
    let rest = |n: usize| words.get(n..).unwrap_or(&[]).join(" ");
    let some = |t: String| (!t.trim().is_empty()).then_some(t);
    Some(match *words.first()? {
        "write" | "weave" => {
            let mut words = words[1..].to_vec();
            let mut command = json!({"do": "write"});
            while let Some(i) = words.iter().position(|w| w.starts_with("--")) {
                let value = words.get(i + 1).copied();
                let used = match words[i] {
                    "--for" => {
                        command["secs"] = json!(duration(value?, 1)?);
                        2
                    }
                    "--speed" => {
                        command["speed"] = json!(value?.trim_end_matches('x').parse::<f32>().ok().filter(|s| *s > 0.0)?);
                        2
                    }
                    "--slow" => {
                        command["speed"] = json!(0.5);
                        1
                    }
                    "--fast" => {
                        command["speed"] = json!(3.0);
                        1
                    }
                    _ => return None,
                };
                words.drain(i..i + used);
            }
            command["text"] = json!(some(words.join(" "))?);
            command
        }
        "say" => json!({"do": "say", "text": some(rest(1))?, "secs": 5}),
        "remind" => {
            let (when, text) = (*words.get(1)?, some(rest(2))?);
            match duration(when, 60) {
                Some(secs) => json!({"do": "remind", "in_mins": secs.div_ceil(60), "text": text}),
                None => json!({"do": "remind", "when": when, "text": text}),
            }
        }
        "progress" => {
            let (how, label) = (*words.last()?, some(words.get(1..words.len() - 1)?.join(" "))?);
            match how {
                "done" => json!({"do": "progress", "label": label, "done": true}),
                "failed" => json!({"do": "progress", "label": label, "failed": true}),
                n => json!({"do": "progress", "label": label, "value": n.trim_end_matches('%').parse::<f32>().ok()? / 100.0}),
            }
        }
        "point" if words.get(1..) == Some(&["done"]) => json!({"do": "point_done"}),
        "point" => json!({"do": "point", "window": some(words.get(1)?.to_string())?, "text": rest(2)}),
        "tap" => {
            let cut = words.iter().position(|w| *w == "--in");
            let mut command = json!({"do": "tap", "name": some(words[1..cut.unwrap_or(words.len()).max(1)].join(" "))?});
            if let Some(i) = cut {
                command["window"] = json!(some(rest(i + 1))?);
            }
            command
        }
        "goto" => json!({"do": "goto", "at": [words.get(1)?.parse::<f32>().ok()?, words.get(2)?.parse::<f32>().ok()?]}),
        "scroll" => {
            let (sign, count) = match words.get(1) {
                Some(&"up") => (-1.0, words.get(2)),
                Some(&"down") => (1.0, words.get(2)),
                other => (1.0, other),
            };
            let notches = count.map_or(Some(5.0), |n| n.parse::<f32>().ok().filter(|n| *n > 0.0))?;
            json!({"do": "scroll", "down": sign * notches})
        }
        "stalk" => json!({"do": "stalk", "on": match words.get(1) { None | Some(&"on") => true, Some(&"off") => false, _ => return None }}),
        "think" => json!({"do": "set", "think": match words.get(1) { None | Some(&"on") => true, Some(&"off") => false, _ => return None }}),
        "drop" => json!({"do": "drop_web"}),
        "clean" | "cleanup" | "tidy" => json!({"do": "clean"}),
        "check" => match words.get(1) {
            None => json!({"do": "check"}),
            Some(about) if words.len() == 2 => json!({"do": "check", "about": about}),
            _ => return None,
        },
        plain @ ("web" | "climb" | "hang" | "fly" | "treat" | "wave" | "hop" | "cross" | "home" | "sleep" | "stop" | "forget" | "quit") if words.len() == 1 => json!({"do": plain}),
        _ => return None,
    })
}

/// If there are more of what it tapped on, that the same command goes to the next.
fn which_one(reply: &str) -> Option<String> {
    let reply: Value = serde_json::from_str(reply).ok()?;
    let tapped = &reply["tapped"][0];
    let (nth, of) = (tapped["nth"].as_u64()?, tapped["of"].as_u64()?);
    (of > 1).then(|| format!("That is {nth} of {of}. Say it again for the next one."))
}

/// How much piped text a command has room for, if it takes any.
fn room_for_pipe(words: &[&str]) -> Option<usize> {
    match *words.first()? {
        "write" | "weave" => Some(80),
        "say" => Some(160),
        _ => None,
    }
}
/// A command given without its text, with `piped` as the text.
fn with_piped(words: &[&str], piped: &str) -> Option<Value> {
    // A stand-in, so that nothing in the piped text is mistaken for a flag.
    let mut command = understand(&[words, &["\u{1}"]].concat())?;
    command["text"] = json!(piped);
    Some(command)
}
/// Everything piped in, read to the end so that the program before it can finish.
fn read_pipe() -> String {
    let mut input = std::io::stdin().lock();
    let mut kept = vec![];
    let _ = input.by_ref().take(1 << 16).read_to_end(&mut kept);
    let _ = std::io::copy(&mut input, &mut std::io::sink());
    String::from_utf8_lossy(&kept).into_owned()
}
/// One line of plain words that fits, and whether anything was left out.
fn tidy(raw: &str, most: usize) -> (String, bool) {
    let mut plain = String::new();
    let mut chars = raw.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // Colours and other instructions to the terminal.
            '\u{1b}' if chars.next_if_eq(&'[').is_some() => while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
            '\u{1b}' if chars.next_if_eq(&']').is_some() => while chars.next().is_some_and(|c| c != '\u{7}' && c != '\u{1b}') {},
            c if c.is_control() => plain.push(' '),
            c => plain.push(c),
        }
    }
    let mut line = String::new();
    for word in plain.split_whitespace() {
        let gap = !line.is_empty() as usize;
        if line.chars().count() + gap + word.chars().count() > most {
            if line.is_empty() {
                line = word.chars().take(most).collect();
            }
            return (line, true);
        }
        if gap == 1 {
            line.push(' ');
        }
        line.push_str(word);
    }
    (line, false)
}

fn beside_me(name: &str) -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name(name)
}
fn design() -> Result<String, String> {
    send("GET", "/style", "")?;
    let page = format!("http://127.0.0.1:{}/design", config::load(&config::home_dir()).port);
    // Explorer hands addresses to the browser.
    Command::new("explorer.exe").arg(&page).spawn().map(|_| format!("opening {page}")).map_err(|e| format!("cannot open {page}: {e}"))
}
fn start() -> Result<String, String> {
    if send("GET", "/status", "").is_ok() {
        return Ok("already running".into());
    }
    Command::new(beside_me("spider.exe")).spawn().map(|_| "started".to_string()).map_err(|e| format!("cannot start spider.exe: {e}"))
}

const SHORTCUTS: [(&str, &str); 2] = [("spider.cmd", ""), ("charlotte.cmd", " write")];
const MARK: &str = "rem Shortcut for the desktop spider";

/// Puts small launchers in a folder that Windows already searches for commands.
fn shortcuts(install: bool) -> Result<String, String> {
    let home = std::env::var("LOCALAPPDATA").map_err(|_| "this only works on Windows".to_string())?;
    let folder = std::path::Path::new(&home).join("Microsoft").join("WindowsApps");
    for (name, verb) in SHORTCUTS {
        let file = folder.join(name);
        let ours = std::fs::read_to_string(&file).map(|t| t.contains(MARK));
        if matches!(ours, Ok(false)) {
            return Err(format!("{} already exists and is not mine, so I left it alone", file.display()));
        }
        if install {
            let line = format!("@{MARK}\r\n@\"{}\"{verb} %*\r\n", beside_me("spiderctl.exe").display());
            std::fs::write(&file, line).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        } else if ours.is_ok() {
            std::fs::remove_file(&file).map_err(|e| e.to_string())?;
        }
    }
    Ok(if install { "Done. In any terminal: spider wave, or: charlotte \"SOME PIG\"".into() } else { "Removed.".into() })
}

fn main() -> ExitCode {
    let mut words: Vec<String> = std::env::args().skip(1).collect();
    let mut who = None;
    if words.first().is_some_and(|w| w == "--as") && words.len() > 2 {
        who = Some(words.remove(1));
        words.remove(0);
    }
    let plain: Vec<&str> = words.iter().map(String::as_str).collect();
    let outcome = match plain.as_slice() {
        ["run", rest @ ..] => return run(rest.iter().map(|w| w.to_string()).collect()),
        ["agent", state, rest @ ..] => return agent(state, rest.join(" ")),
        ["popups"] => send("GET", "/status", "").map(|s| popups(&serde_json::from_str(&s).unwrap_or_default())),
        ["status"] => send("GET", "/status", ""),
        ["design"] => design(),
        ["profile" | "profiles", rest @ ..] => profile(rest),
        ["start"] => start(),
        ["install"] => shortcuts(true),
        ["uninstall"] => shortcuts(false),
        [json, ..] if json.trim_start().starts_with(['{', '[']) => send("POST", "/do", &plain.join(" ")).map(|_| String::new()),
        [] | ["help" | "--help" | "-h" | "/?"] => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        _ => match understand(&plain).or_else(|| {
            let most = room_for_pipe(&plain).filter(|_| !std::io::stdin().is_terminal())?;
            with_piped(&plain, "")?;
            let (text, cut) = tidy(&read_pipe(), most);
            if cut {
                eprintln!("spider: that was long, so it gets only the first {} characters", text.chars().count());
            }
            with_piped(&plain, &text)
        }) {
            Some(command) if command["text"] == "" => Err("nothing came through the pipe".into()),
            Some(mut command) => {
                if let Some(who) = who {
                    command["who"] = json!(who);
                }
                tell(command).map(|reply| which_one(&reply).unwrap_or_default())
            }
            None => Err(format!("I don't understand \"{}\". \"spider help\" lists what I do.", plain.join(" "))),
        },
    };
    match outcome {
        Ok(reply) => {
            if !reply.is_empty() {
                println!("{reply}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            // The API explains itself in JSON; the reader only wants the sentence.
            let reason = serde_json::from_str::<Value>(&e).ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or(e);
            eprintln!("spider: {reason}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piped_text_stands_in_for_missing_words() {
        assert_eq!(with_piped(&["write", "--fast"], "--for ever"), Some(json!({"do": "write", "text": "--for ever", "speed": 3.0})));
        assert_eq!(with_piped(&["say"], "hi"), Some(json!({"do": "say", "text": "hi", "secs": 5})));
        for bad in [&["write", "--for"][..], &["write", "--speed"], &["write", "--loud"]] {
            assert_eq!(with_piped(bad, "hi"), None, "{bad:?}");
        }
        assert_eq!(tidy("\u{feff}\u{1b}[1;32mAll\u{1b}[0m good\r\n\r\n  3 passed\r\n", 80), ("All good 3 passed".into(), false));
        assert_eq!(tidy("one two three", 8), ("one two".into(), true));
        assert_eq!(tidy("abcdefghij", 4), ("abcd".into(), true));
        assert_eq!(tidy(" \r\n", 80), (String::new(), false));
    }
    #[test]
    fn profiles_by_name() {
        let w = |s: &str| wish(&s.split_whitespace().collect::<Vec<_>>());
        assert_eq!((w(""), w("list")), (Some(None), Some(None)));
        assert_eq!(w("save my own one"), Some(Some(json!({"save": "my own one"}))));
        assert_eq!((w("back"), w("unload")), (Some(Some(json!({"back": true}))), Some(Some(json!({"back": true})))));
        for bad in ["save", "load", "back bold", "new one", "eat it"] {
            assert_eq!(w(bad), None, "{bad}");
        }
        let one = |name: &str| json!({"name": name, "saved": "2026-12-30 14:05", "petted": 81, "treated": 10, "moved": 23, "choices": 2528});
        let shown = profiles(&json!({"loaded": "bold", "back_to": "auto-2", "saved": [one("bold"), one("shy")], "kept": [one("auto-2")]}));
        assert!(shown.starts_with("* bold  ") && shown.contains("\n  shy ") && shown.contains("petted 81, treated 10, moved 23, 2528 choices") && shown.ends_with("returns to auto-2."), "{shown}");
        assert!(profiles(&json!({"saved": [], "kept": []})).starts_with("None saved"));
    }
    #[test]
    fn plain_words_become_commands() {
        let t = |s: &str| understand(&s.split(' ').collect::<Vec<_>>());
        assert_eq!(t("write SOME PIG"), Some(json!({"do": "write", "text": "SOME PIG"})));
        assert_eq!(t("write back soon --for 5m"), Some(json!({"do": "write", "text": "back soon", "secs": 300})));
        assert_eq!(t("write --fast hi"), Some(json!({"do": "write", "text": "hi", "speed": 3.0})));
        assert_eq!(t("write hi there --speed 2.5x --for 1m"), Some(json!({"do": "write", "text": "hi there", "speed": 2.5, "secs": 60})));
        assert_eq!(t("clean up"), Some(json!({"do": "clean"})));
        assert_eq!(t("remind 90s tea"), Some(json!({"do": "remind", "in_mins": 2, "text": "tea"})));
        assert_eq!(t("remind 20 tea time"), Some(json!({"do": "remind", "in_mins": 20, "text": "tea time"})));
        assert_eq!(t("remind 09:00 stand up"), Some(json!({"do": "remind", "when": "09:00", "text": "stand up"})));
        assert_eq!(t("progress my build 50%"), Some(json!({"do": "progress", "label": "my build", "value": 0.5})));
        assert_eq!(t("point done"), Some(json!({"do": "point_done"})));
        assert_eq!(t("stalk off"), Some(json!({"do": "stalk", "on": false})));
        assert_eq!(t("think off"), Some(json!({"do": "set", "think": false})));
        assert_eq!(t("treat"), Some(json!({"do": "treat"})));
        assert_eq!(t("cross"), Some(json!({"do": "cross"})));
        assert_eq!(t("tap Save as"), Some(json!({"do": "tap", "name": "Save as"})));
        assert_eq!(t("tap Save as --in My Word"), Some(json!({"do": "tap", "name": "Save as", "window": "My Word"})));
        assert!(t("tap").is_none() && t("tap --in Word").is_none() && t("tap Save --in").is_none());
        assert_eq!(which_one(r#"{"ok": true, "tapped": [{"nth": 2, "of": 3}]}"#).unwrap(), "That is 2 of 3. Say it again for the next one.");
        assert!(which_one(r#"{"ok": true, "tapped": [{"nth": 1, "of": 1}]}"#).is_none() && which_one(r#"{"ok": true}"#).is_none());
        assert_eq!(t("check"), Some(json!({"do": "check"})));
        assert_eq!(t("check battery"), Some(json!({"do": "check", "about": "battery"})));
        assert_eq!(t("forget"), Some(json!({"do": "forget"})));
        assert_eq!(t("scroll up 3"), Some(json!({"do": "scroll", "down": -3.0})));
        assert_eq!(t("scroll"), Some(json!({"do": "scroll", "down": 5.0})));
        for bad in ["scroll sideways", "write", "dance", "goto 5", "wave now", "check cpu now", "stalk maybe", "write hi --for ever", "write hi --speed", "write hi --speed 0", "write hi --loud", "progress 50%"] {
            assert_eq!(t(bad), None, "{bad}");
        }
    }
}
