use std::fmt;
use std::io::{self, Read, Write};
use std::mem;
use std::num::NonZeroU16;
use std::process::Command;
use std::sync::{Arc, Mutex};

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use vt100::capture::{
    BasicFormattedCaptureRange, BasicFormattedCaptureState, RowContents, basic_formatted_to_plain,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub rows: u16,
    pub columns: u16,
}

impl Size {
    const fn pty(self) -> PtySize {
        PtySize {
            rows: self.rows,
            cols: self.columns,
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

pub(crate) type Spawned = (
    Box<dyn portable_pty::Child + Send + Sync>,
    Box<dyn Read + Send>,
);

type Writer = Arc<Mutex<Option<Box<dyn Write + Send>>>>;

const CTRL_C: &[u8] = &[3];
const CURSOR_QUERY: &[u8] = b"\x1b[6n";
const CURSOR_ANSWER: &[u8] = b"\x1b[1;1R";
const RESET: &str = "\x1b[0m";

pub(crate) struct Console {
    size: Mutex<Size>,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Writer,
}

impl Console {
    pub(crate) fn new(size: Size) -> Self {
        Self {
            size: Mutex::new(size),
            master: Mutex::new(None),
            writer: Arc::new(Mutex::new(None)),
        }
    }

    pub(crate) fn spawn(&self, builder: CommandBuilder) -> io::Result<Spawned> {
        let size = self.size();
        let pair = native_pty_system()
            .openpty(size.pty())
            .map_err(io::Error::other)?;
        let child = pair
            .slave
            .spawn_command(builder)
            .map_err(io::Error::other)?;
        drop(pair.slave);
        let reader = pair.master.try_clone_reader().map_err(io::Error::other)?;
        let writer = pair.master.take_writer().map_err(io::Error::other)?;
        if let Ok(mut slot) = self.writer.lock() {
            *slot = Some(writer);
        }
        if let Ok(mut slot) = self.master.lock() {
            *slot = Some(pair.master);
        }
        let reader = Answering {
            output: reader,
            writer: Arc::clone(&self.writer),
        };
        Ok((child, Box::new(reader)))
    }

    pub(crate) fn close(&self) {
        if let Ok(mut slot) = self.writer.lock() {
            *slot = None;
        }
        if let Ok(mut slot) = self.master.lock() {
            *slot = None;
        }
    }

    pub(crate) fn write(&self, bytes: &[u8]) {
        send(&self.writer, bytes);
    }

    pub(crate) fn interrupt(&self) {
        send(&self.writer, CTRL_C);
        if let Ok(mut slot) = self.writer.lock() {
            *slot = None;
        }
    }

    pub(crate) fn size(&self) -> Size {
        self.size.lock().map_or(DEFAULT, |size| *size)
    }

    pub(crate) fn resize(&self, size: Size) {
        if let Ok(mut current) = self.size.lock() {
            *current = size;
        }
        if let Ok(slot) = self.master.lock()
            && let Some(master) = slot.as_ref()
        {
            let _ = master.resize(size.pty());
        }
    }
}

fn send(writer: &Writer, bytes: &[u8]) {
    if let Ok(mut slot) = writer.lock()
        && let Some(writer) = slot.as_mut()
    {
        let _ = writer.write_all(bytes).and_then(|()| writer.flush());
    }
}

struct Answering {
    output: Box<dyn Read + Send>,
    writer: Writer,
}

impl Read for Answering {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            let read = self.output.read(buffer)?;
            if read == 0 {
                return Ok(0);
            }
            let kept = answer_cursor_queries(&mut buffer[..read], |bytes| {
                send(&self.writer, bytes);
            });
            if kept > 0 {
                return Ok(kept);
            }
        }
    }
}

fn answer_cursor_queries(bytes: &mut [u8], mut reply: impl FnMut(&[u8])) -> usize {
    let mut kept = 0;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index..].starts_with(CURSOR_QUERY) {
            reply(CURSOR_ANSWER);
            index += CURSOR_QUERY.len();
        } else {
            bytes[kept] = bytes[index];
            kept += 1;
            index += 1;
        }
    }
    kept
}

#[must_use]
pub fn history(parser: &mut vt100::Parser) -> Vec<String> {
    let screen = parser.screen_mut();
    let (rows, columns) = (screen.size().0.get(), screen.size().1.get());
    let kept = screen.scrollback();
    let back = screen.scrollback_len();
    let mut lines = Vec::with_capacity(back + usize::from(rows));
    for offset in (1..=back).rev() {
        screen.set_scrollback(offset);
        lines.extend(screen.rows(0, columns).next());
    }
    screen.set_scrollback(0);
    lines.extend(screen.rows(0, columns));
    screen.set_scrollback(kept);
    lines
}

#[must_use]
pub fn transcript(screen: &vt100::Screen) -> Vec<String> {
    Captured::default().finish(screen)
}

pub struct Recorder(vt100::Parser<Captured>);

impl fmt::Debug for Recorder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Recorder").finish_non_exhaustive()
    }
}

impl Recorder {
    #[must_use]
    pub fn new(size: Size) -> Self {
        let rows = NonZeroU16::new(size.rows).unwrap_or(NonZeroU16::MIN);
        let columns = NonZeroU16::new(size.columns).unwrap_or(NonZeroU16::MIN);
        Self(vt100::Parser::new_with_callbacks(
            rows,
            columns,
            0,
            Captured::default(),
        ))
    }

    pub fn process(&mut self, bytes: &[u8]) {
        self.0.process(bytes);
    }

    #[must_use]
    pub fn finish(mut self) -> Vec<String> {
        let (screen, captured) = self.0.screen_and_callbacks_mut();
        mem::take(captured).finish(screen)
    }
}

#[derive(Default)]
struct Captured {
    text: String,
    state: BasicFormattedCaptureState,
}

impl Captured {
    fn finish(mut self, screen: &vt100::Screen) -> Vec<String> {
        let range = BasicFormattedCaptureRange::Full(&mut self.state);
        let _ = screen.write_contents_formatted_basic(&mut self.text, range);
        let mut lines: Vec<String> = self.text.split('\n').map(line).collect();
        let used = lines
            .iter()
            .rposition(|line| basic_formatted_to_plain(line).any(|part| !part.trim().is_empty()))
            .map_or(0, |last| last + 1);
        lines.truncate(used);
        lines
    }
}

impl vt100::Callbacks for Captured {
    fn on_scroll(&mut self, row: RowContents<'_>, alternate_screen: bool) {
        if !alternate_screen {
            let _ = row.write_formatted_basic(&mut self.text, &mut self.state);
        }
    }
}

fn line(text: &str) -> String {
    let text = text.trim_end();
    if text.contains('\x1b') {
        format!("{text}{RESET}")
    } else {
        text.to_owned()
    }
}

const DEFAULT: Size = Size {
    rows: 24,
    columns: 80,
};

pub(crate) fn builder(command: &Command, strict: bool) -> CommandBuilder {
    let mut builder = CommandBuilder::new(command.get_program());
    if strict {
        builder.env_clear();
    }
    for (key, value) in command.get_envs() {
        match value {
            Some(value) => builder.env(key, value),
            None => builder.env_remove(key),
        }
    }
    if let Some(folder) = command.get_current_dir() {
        builder.cwd(folder);
    }
    builder.args(command.get_args());
    builder
}

#[cfg(windows)]
const COMMAND_VARIABLE: &str = "AXLE_COMMAND";

#[cfg(windows)]
pub(crate) fn shell(builder: &mut CommandBuilder, line: &str) {
    builder.get_argv_mut().truncate(1);
    builder.args(["/e:on", "/v:off", "/d", "/s", "/c"]);
    if line.contains('"') {
        let expanded = expand(line, |name| {
            builder
                .get_env(name)
                .map(|value| value.to_string_lossy().into_owned())
        });
        builder.env(COMMAND_VARIABLE, expanded);
        builder.arg(format!("%{COMMAND_VARIABLE}%"));
    } else {
        builder.arg(line);
    }
}

#[cfg(windows)]
fn expand(line: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let mut expanded = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('%') {
        expanded.push_str(&rest[..start]);
        if let Some(after) = rest[start + 1..].strip_prefix(crate::launcher::LITERAL_PERCENT) {
            expanded.push('%');
            rest = after;
            continue;
        }
        let after = &rest[start + 1..];
        if let Some((end, found)) = after
            .find('%')
            .and_then(|end| value(&after[..end]).map(|found| (end, found)))
        {
            expanded.push_str(&found);
            rest = &after[end + 1..];
        } else {
            expanded.push('%');
            rest = after;
        }
    }
    expanded.push_str(rest);
    expanded
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    #[cfg(windows)]
    use super::expand;
    use super::{CURSOR_ANSWER, Recorder, Size, answer_cursor_queries, history, transcript};

    fn terminal(rows: u16, columns: u16) -> vt100::Parser {
        let size = |value| NonZeroU16::new(value).expect("a size");
        vt100::Parser::new(size(rows), size(columns), 100)
    }

    #[test]
    fn lists_every_row_of_the_history_and_the_screen() {
        let mut parser = terminal(3, 10);
        parser.process(b"one\r\ntwo\r\nthree\r\nfour\x1b[1;1Hfive\r\n");
        assert_eq!(history(&mut parser), ["one", "five", "three", "four"]);
        let mut parser = terminal(3, 10);
        parser.process(b"a line longer than the screen\r\nshort\r\n");
        assert_eq!(
            history(&mut parser),
            ["a line lon", "ger than t", "he screen", "short", ""]
        );
    }

    #[test]
    fn renders_what_the_screen_shows_as_whole_lines_with_their_colours() {
        let mut parser = terminal(3, 10);
        parser.process(b"a line longer than the screen\r\n\x1b[31mred\x1b[0m done\r\n");
        assert_eq!(
            transcript(parser.screen()),
            [
                "a line longer than the screen",
                "\x1b[31mred\x1b[m done\x1b[0m"
            ]
        );
    }

    #[test]
    fn records_lines_as_they_scroll_away() {
        let mut recorder = Recorder::new(Size {
            rows: 2,
            columns: 10,
        });
        for line in ["one", "two", "a line longer than the screen", "four"] {
            recorder.process(line.as_bytes());
            recorder.process(b"\r\n");
        }
        assert_eq!(
            recorder.finish(),
            ["one", "two", "a line longer than the screen", "four"]
        );
    }

    #[test]
    fn answers_and_removes_each_cursor_position_query() {
        let mut bytes = b"\x1b[6nready\x1b[6n\r\n".to_vec();
        let mut replies = Vec::new();
        let kept = answer_cursor_queries(&mut bytes, |reply| replies.push(reply.to_vec()));
        assert_eq!(&bytes[..kept], b"ready\r\n");
        assert_eq!(replies, [CURSOR_ANSWER, CURSOR_ANSWER]);
    }

    #[cfg(windows)]
    #[test]
    fn expands_defined_variables_as_cmd_does_and_leaves_the_rest() {
        let value = |name: &str| (name == "NAME").then(|| "axle".to_owned());
        assert_eq!(expand("echo \"%NAME%\"", value), "echo \"axle\"");
        assert_eq!(
            expand("echo %MISSING% %NAME%", value),
            "echo %MISSING% axle"
        );
        assert_eq!(expand("echo 50% done", value), "echo 50% done");
        assert_eq!(expand("echo \"50%%cd:~,%\"", value), "echo \"50%\"");
    }
}
