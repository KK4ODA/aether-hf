//! `aether-box`: the box's front door. `aether-box passcode` sets the passcode from standard
//! input; `aether-box serve` runs the doors and the phone watch.

#![allow(clippy::doc_markdown)]

use std::io::BufRead;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::Duration;

use aether_box::auth::{ITERATIONS, Passcode};
use aether_box::door::{Door, Panel, Shared, serve};
use aether_box::watch::{Panels, Said};

const USAGE: &str = "usage:
  aether-box passcode [--settings FILE]   read a new passcode from standard input and keep its hash
  aether-box serve [--settings FILE] [--aether-port N] [--mail-port N] [--aether ADDR] [--mail ADDR]
                                          the doors (default ports 80 and 8080) to Aether's panel
                                          (127.0.0.1:8515) and the RadioPost client's (127.0.0.1:8620)
The settings file is /var/lib/aether-box/box.json unless named.";

struct Args {
    command: String,
    settings: PathBuf,
    aether_port: u16,
    mail_port: u16,
    aether: String,
    mail: String,
}

fn parse() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let command = it.next().ok_or(USAGE)?;
    let mut args = Args {
        command,
        settings: PathBuf::from("/var/lib/aether-box/box.json"),
        aether_port: 80,
        mail_port: 8080,
        aether: "127.0.0.1:8515".into(),
        mail: "127.0.0.1:8620".into(),
    };
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--settings" => args.settings = PathBuf::from(value()?),
            "--aether-port" => {
                args.aether_port = value()?.parse().map_err(|_| "--aether-port: a port")?;
            }
            "--mail-port" => {
                args.mail_port = value()?.parse().map_err(|_| "--mail-port: a port")?;
            }
            "--aether" => args.aether = value()?,
            "--mail" => args.mail = value()?,
            _ => return Err(format!("unknown argument {flag}\n{USAGE}")),
        }
    }
    Ok(args)
}

fn set_passcode(args: &Args) -> Result<(), String> {
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    let passcode = Passcode::new(line.trim_end_matches(['\r', '\n']), ITERATIONS)?;
    if let Some(dir) = args.settings.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = serde_json::json!({"passcode": passcode.to_json()}).to_string();
    let temp = args.settings.with_extension("json.new");
    write_private(&temp, &text).map_err(|e| format!("{}: {e}", temp.display()))?;
    std::fs::rename(&temp, &args.settings)
        .map_err(|e| format!("{}: {e}", args.settings.display()))?;
    println!("passcode set; every phone signs in again (restart aether-box to take it up)");
    Ok(())
}

#[cfg(unix)]
fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(text.as_bytes())
}

#[cfg(not(unix))]
fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    std::fs::write(path, text)
}

fn run(args: &Args) -> Result<(), String> {
    let text = std::fs::read_to_string(&args.settings).map_err(|e| {
        format!(
            "{}: {e} (set a passcode first: aether-box passcode)",
            args.settings.display()
        )
    })?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let passcode =
        Passcode::from_json(&value["passcode"]).ok_or("the settings file holds no passcode")?;
    let shared = Arc::new(Shared::new(passcode, (args.aether_port, args.mail_port)));
    let mut doors = Vec::new();
    for (panel, port, upstream) in [
        (Panel::Aether, args.aether_port, &args.aether),
        (Panel::Mail, args.mail_port, &args.mail),
    ] {
        let listener =
            TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("port {port}: {e}"))?;
        let door = Arc::new(Door {
            panel,
            upstream: upstream.clone(),
            shared: Arc::clone(&shared),
        });
        println!("door to {panel:?} on port {port}, to {upstream}");
        doors.push(thread::spawn(move || serve(&listener, &door)));
    }
    let mut station = Panels::new(&args.aether, &args.mail);
    loop {
        thread::sleep(Duration::from_secs(10));
        let now = shared.now();
        let said = shared
            .watch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .tick(now, &mut station);
        match said {
            Said::WentQuiet => println!(
                "no phone for 10 minutes: not answering calls or beaconing until one comes back"
            ),
            Said::CameBack => println!("a phone is back: answering and beaconing as before"),
            Said::Nothing => {}
        }
    }
}

fn main() {
    let result = parse().and_then(|args| match args.command.as_str() {
        "passcode" => set_passcode(&args),
        "serve" => run(&args),
        _ => Err(USAGE.into()),
    });
    if let Err(e) = result {
        eprintln!("aether-box: {e}");
        std::process::exit(2);
    }
}
