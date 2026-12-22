//! The terminal pane: a login shell on a pseudo-terminal, and the screen its
//! output draws.

use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};

use anyhow::{Context as _, Result};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

pub use vt100::{Color, MouseProtocolMode};

const SCROLLBACK_LINES: usize = 5_000;
const READ_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Output(Vec<u8>),
    Exited,
}

/// A running shell. It ends when this is dropped.
pub struct Terminal {
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    input: Sender<Vec<u8>>,
}

impl Terminal {
    pub fn start(
        shell: &str,
        directory: &Path,
        columns: u16,
        rows: u16,
    ) -> Result<(Self, UnboundedReceiver<Event>)> {
        let pair = native_pty_system().openpty(pty_size(columns, rows))?;
        let mut command = CommandBuilder::new(shell);
        command.arg("-l");
        command.cwd(directory);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        let child = pair
            .slave
            .spawn_command(command)
            .with_context(|| format!("starting {shell}"))?;
        drop(pair.slave);
        let reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let (input, to_write) = channel();
        let (events, receiver) = unbounded_channel();
        std::thread::spawn(move || write_input(writer, &to_write));
        std::thread::spawn(move || read_output(reader, &events));
        let terminal = Self {
            master: pair.master,
            child,
            input,
        };
        Ok((terminal, receiver))
    }

    pub fn write(&self, bytes: Vec<u8>) {
        // The writer is gone only once the shell exited, which has its own event.
        self.input.send(bytes).ok();
    }

    pub fn resize(&self, columns: u16, rows: u16) {
        self.master.resize(pty_size(columns, rows)).ok();
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn pty_size(columns: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: columns.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn write_input(mut writer: Box<dyn Write + Send>, input: &Receiver<Vec<u8>>) {
    for bytes in input {
        if writer
            .write_all(&bytes)
            .and_then(|()| writer.flush())
            .is_err()
        {
            break;
        }
    }
}

fn read_output(mut reader: Box<dyn Read + Send>, events: &UnboundedSender<Event>) {
    let mut buffer = vec![0; READ_BYTES];
    while let Ok(count) = reader.read(&mut buffer) {
        let Some(bytes) = buffer.get(..count).filter(|bytes| !bytes.is_empty()) else {
            break;
        };
        if events.send(Event::Output(bytes.to_vec())).is_err() {
            return;
        }
    }
    events.send(Event::Exited).ok();
}

fn at_least_one(size: u16) -> NonZeroU16 {
    NonZeroU16::new(size).unwrap_or(NonZeroU16::MIN)
}

/// What the shell's output has drawn.
pub struct Screen {
    parser: vt100::Parser,
}

impl Screen {
    pub fn new(columns: u16, rows: u16) -> Self {
        Self {
            parser: vt100::Parser::new(at_least_one(rows), at_least_one(columns), SCROLLBACK_LINES),
        }
    }

    pub fn write(&mut self, output: &[u8]) {
        self.parser.process(output);
    }

    pub fn resize(&mut self, columns: u16, rows: u16) {
        self.parser
            .screen_mut()
            .set_size(at_least_one(rows), at_least_one(columns));
    }

    /// Moves the view into the lines that scrolled away, or back.
    pub fn scroll(&mut self, lines: isize) {
        let current = self.parser.screen().scrollback();
        self.parser
            .screen_mut()
            .set_scrollback(current.saturating_add_signed(lines));
    }

    pub fn scroll_to_end(&mut self) {
        self.parser.screen_mut().set_scrollback(0);
    }

    /// Forgets the lines that scrolled away.
    pub fn clear_history(&mut self) {
        self.scroll_to_end();
        self.write(b"\x1b[3J");
    }

    pub fn is_scrolled_back(&self) -> bool {
        self.parser.screen().scrollback() > 0
    }

    pub fn contents(&self) -> &vt100::Screen {
        self.parser.screen()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn scrolling_back_shows_earlier_lines() {
        let mut screen = Screen::new(10, 2);
        screen.write(b"one\r\ntwo\r\nthree");
        assert_eq!(screen.contents().contents(), "two\nthree");
        screen.scroll(1);
        assert!(screen.is_scrolled_back());
        assert_eq!(screen.contents().contents(), "one\ntwo");
        screen.scroll_to_end();
        assert_eq!(screen.contents().contents(), "two\nthree");
    }

    #[test]
    fn cleared_history_cannot_be_scrolled_to() {
        let mut screen = Screen::new(10, 2);
        screen.write(b"one\r\ntwo\r\nthree");
        screen.clear_history();
        screen.scroll(1);
        assert_eq!(screen.contents().contents(), "two\nthree");
    }

    #[tokio::test]
    async fn a_shell_runs_in_its_directory_and_reports_its_end() {
        let directory = tempfile::tempdir().unwrap();
        let (terminal, mut events) = Terminal::start("/bin/sh", directory.path(), 200, 10).unwrap();
        terminal.resize(180, 12);
        terminal.write(b"pwd; exit\n".to_vec());
        let mut screen = Screen::new(180, 12);
        let read_all = async {
            while let Some(Event::Output(bytes)) = events.recv().await {
                screen.write(&bytes);
            }
        };
        tokio::time::timeout(Duration::from_secs(10), read_all)
            .await
            .unwrap();
        let name = directory.path().file_name().unwrap().to_string_lossy();
        assert!(screen.contents().contents().contains(&*name));
    }
}
