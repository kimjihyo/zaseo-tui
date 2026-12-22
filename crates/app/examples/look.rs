//! Shows what a running zaseo looks like without a terminal of its own:
//!
//! ```sh
//! cargo run --example look -- DIRECTORY [KEYS…]
//! ```
//!
//! Each argument after the directory is typed as is, with a pause after it.
//! `^x` is ctrl-x. The screen is printed at the end. `COLUMNS`, `LINES` and
//! `PAUSE_MS` change the size and the pauses.
//!
//! It stays away from the daemon, as keys that miss their target could send a
//! message to a real agent. `LIVE=1` connects, with the user's settings.
#![allow(clippy::print_stdout)]

use std::io::{Read as _, Write as _};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, Result};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};

fn number(variable: &str, fallback: u16) -> u16 {
    std::env::var(variable)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(fallback)
}

fn bytes(keys: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut characters = keys.chars();
    while let Some(character) = characters.next() {
        match (character, characters.clone().next()) {
            ('^', Some(letter)) if letter.is_ascii_alphabetic() => {
                characters.next();
                bytes.push(letter.to_ascii_lowercase() as u8 & 0x1f);
            }
            _ => bytes.extend(character.to_string().bytes()),
        }
    }
    bytes
}

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let directory = arguments.next().context("which directory?")?;
    let size = PtySize {
        rows: number("LINES", 45),
        cols: number("COLUMNS", 190),
        pixel_width: 0,
        pixel_height: 0,
    };
    let pause = Duration::from_millis(number("PAUSE_MS", 1_000).into());
    let program = std::env::current_exe()?
        .ancestors()
        .nth(2)
        .context("finding the build directory")?
        .join("zaseo");
    let pair = native_pty_system().openpty(size)?;
    let mut command = CommandBuilder::new(program);
    command.arg(std::fs::canonicalize(directory)?);
    command.env("TERM", "xterm-256color");
    let home = std::env::temp_dir().join(format!("zaseo-look-{}", std::process::id()));
    if std::env::var_os("LIVE").is_none() {
        std::fs::create_dir_all(home.join("zaseo"))?;
        let settings = "[paseo]\naddress = \"127.0.0.1:1\"\nstarts_daemon = false\n";
        std::fs::write(home.join("zaseo/config.toml"), settings)?;
        command.env("XDG_CONFIG_HOME", &home);
        command.env("XDG_STATE_HOME", &home);
    }
    let mut child = pair.slave.spawn_command(command)?;
    drop(pair.slave);
    let writer = Arc::new(Mutex::new(pair.master.take_writer()?));
    let screen = Arc::new(Mutex::new(vt100::Parser::new(size.rows, size.cols, 0)));
    let mut reader = pair.master.try_clone_reader()?;
    std::thread::spawn({
        let (writer, screen) = (writer.clone(), screen.clone());
        move || {
            let mut buffer = vec![0; 64 * 1024];
            while let Ok(count @ 1..) = reader.read(&mut buffer) {
                let output = buffer.get(..count).unwrap_or_default();
                if output.windows(3).any(|bytes| bytes == b"\x1b[c") {
                    let mut writer = writer.lock().unwrap_or_else(PoisonError::into_inner);
                    writer.write_all(b"\x1b[?62c").ok();
                }
                let mut screen = screen.lock().unwrap_or_else(PoisonError::into_inner);
                screen.process(output);
            }
        }
    });
    std::thread::sleep(pause * 2);
    for keys in arguments {
        let mut writer = writer.lock().unwrap_or_else(PoisonError::into_inner);
        writer.write_all(&bytes(&keys))?;
        writer.flush()?;
        drop(writer);
        std::thread::sleep(pause);
    }
    let contents = screen
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .screen()
        .contents();
    println!("{contents}");
    child.kill().ok();
    child.wait()?;
    std::fs::remove_dir_all(home).ok();
    Ok(())
}
