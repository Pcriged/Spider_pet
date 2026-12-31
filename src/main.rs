#![windows_subsystem = "windows"]

#[cfg(windows)]
mod digitizer;
#[cfg(windows)]
mod handle;
#[cfg(windows)]
mod machine;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod scout;
#[cfg(windows)]
mod seeker;
#[cfg(windows)]
mod windows_app;

#[cfg(windows)]
fn main() {
    // "spider wave" typed in this folder finds this program rather than the command-line one.
    let words: Vec<String> = std::env::args().skip(1).collect();
    if !words.is_empty() {
        let ctl = std::env::current_exe().unwrap_or_default().with_file_name("spiderctl.exe");
        let _ = std::process::Command::new(ctl).args(words).status();
        return;
    }
    windows_app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The spider lives on Windows desktops. `cargo run --example film_strip` previews it here.");
}
