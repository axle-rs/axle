use lsp_types::Position;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Spot {
    Header { path: Vec<String> },
    Key { path: Vec<String> },
    Value { key: Vec<String>, quoted: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Context {
    pub(crate) spot: Spot,
    pub(crate) typed: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    Key(Vec<String>),
    Value { key: Vec<String>, text: String },
}

#[derive(Debug)]
struct Frame {
    inline: Option<Vec<String>>,
    value_key: Vec<String>,
}

#[derive(Debug, Default)]
struct Scanner {
    table: Vec<String>,
    frames: Vec<Frame>,
    key: String,
    after_equals: bool,
    value_key: Vec<String>,
    quote: Option<char>,
    escaped: bool,
    string: String,
    comment: bool,
    header: Option<String>,
}

impl Scanner {
    fn base(&self) -> &[String] {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| frame.inline.as_deref())
            .unwrap_or(&self.table)
    }

    fn step(&mut self, char: char) {
        if self.comment {
            if char == '\n' {
                self.comment = false;
                self.newline();
            }
            return;
        }
        if let Some(quote) = self.quote {
            self.quoted(quote, char);
            return;
        }
        if let Some(header) = &mut self.header {
            match char {
                ']' => {
                    self.table = keys(header);
                    self.header = None;
                }
                '\n' => self.header = None,
                _ => header.push(char),
            }
            return;
        }
        self.plain(char);
    }

    fn quoted(&mut self, quote: char, char: char) {
        if self.escaped {
            self.escaped = false;
            self.string.push(char);
        } else if char == '\\' && quote == '"' {
            self.escaped = true;
        } else if char == quote {
            self.quote = None;
            if !self.after_equals {
                self.key.push('"');
                self.key.push_str(&self.string);
                self.key.push('"');
            }
        } else {
            self.string.push(char);
        }
    }

    fn plain(&mut self, char: char) {
        match char {
            '#' => self.comment = true,
            '"' | '\'' => {
                self.quote = Some(char);
                self.string.clear();
            }
            '\n' => self.newline(),
            '[' if !self.after_equals && self.frames.is_empty() => {
                if self.key.trim().is_empty() {
                    self.header = Some(String::new());
                }
            }
            '[' => self.frames.push(Frame {
                inline: None,
                value_key: self.value_key.clone(),
            }),
            '{' if self.after_equals => {
                self.frames.push(Frame {
                    inline: Some(self.value_key.clone()),
                    value_key: self.value_key.clone(),
                });
                self.after_equals = false;
                self.key.clear();
            }
            ']' | '}' => {
                if let Some(frame) = self.frames.pop() {
                    self.value_key = frame.value_key;
                    self.after_equals = true;
                }
            }
            '=' if !self.after_equals => {
                let mut key = self.base().to_vec();
                key.extend(keys(&self.key));
                self.value_key = key;
                self.after_equals = true;
            }
            ',' if self
                .frames
                .last()
                .is_some_and(|frame| frame.inline.is_some()) =>
            {
                self.after_equals = false;
                self.key.clear();
            }
            _ if !self.after_equals => self.key.push(char),
            _ => {}
        }
    }

    fn newline(&mut self) {
        if self.frames.is_empty() {
            self.after_equals = false;
            self.key.clear();
        }
    }

    fn context(self, line: &str) -> Option<Context> {
        if self.comment {
            return None;
        }
        if let Some(header) = &self.header {
            let mut path = keys(header);
            let typed = if header.trim_end().ends_with('.') || header.trim().is_empty() {
                String::new()
            } else {
                path.pop().unwrap_or_default()
            };
            return Some(Context {
                spot: Spot::Header { path },
                typed,
            });
        }
        if self.after_equals {
            let quoted = self.quote.is_some();
            let typed = if quoted {
                self.string
            } else {
                word_before(line).to_owned()
            };
            return Some(Context {
                spot: Spot::Value {
                    key: self.value_key,
                    quoted,
                },
                typed,
            });
        }
        let mut path = self.base().to_vec();
        if self.quote.is_some() {
            path.extend(keys(&self.key));
            return Some(Context {
                spot: Spot::Key { path },
                typed: self.string,
            });
        }
        let mut typed_keys = keys(&self.key);
        let typed = if self.key.trim_end().ends_with('.') || self.key.trim().is_empty() {
            String::new()
        } else {
            typed_keys.pop().unwrap_or_default()
        };
        path.extend(typed_keys);
        Some(Context {
            spot: Spot::Key { path },
            typed,
        })
    }
}

fn keys(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    for char in text.chars() {
        match (quote, char) {
            (None, '"' | '\'') => quote = Some(char),
            (Some(open), _) if open == char => quote = None,
            (None, '.') => found.push(std::mem::take(&mut current).trim().to_owned()),
            _ => current.push(char),
        }
    }
    found.push(current.trim().to_owned());
    found.retain(|key| !key.is_empty());
    found
}

const fn is_word(char: char) -> bool {
    char.is_ascii_alphanumeric() || matches!(char, '_' | '-' | '^' | '#' | '@' | '/' | '!' | ':')
}

fn word_before(line: &str) -> &str {
    let start = line
        .char_indices()
        .rev()
        .find(|(_, char)| !is_word(*char))
        .map_or(0, |(index, char)| index + char.len_utf8());
    &line[start..]
}

pub(crate) fn offset(text: &str, position: Position) -> usize {
    let mut start = 0;
    for _ in 0..position.line {
        match text[start..].find('\n') {
            Some(end) => start += end + 1,
            None => return text.len(),
        }
    }
    let line = text[start..].split('\n').next().unwrap_or_default();
    let mut units = 0;
    for (index, char) in line.char_indices() {
        if units >= position.character as usize {
            return start + index;
        }
        units += char.len_utf16();
    }
    start + line.len()
}

pub(crate) fn position(text: &str, offset: usize) -> Position {
    let before = &text[..text.floor_char_boundary(offset)];
    let line_start = before.rfind('\n').map_or(0, |end| end + 1);
    Position::new(
        u32::try_from(before.matches('\n').count()).unwrap_or(u32::MAX),
        u32::try_from(before[line_start..].encode_utf16().count()).unwrap_or(u32::MAX),
    )
}

pub(crate) fn line_column(text: &str, line: usize, column: usize) -> usize {
    let start = text
        .split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(str::len)
        .sum::<usize>();
    let rest = text[start..].split('\n').next().unwrap_or_default();
    start
        + rest
            .char_indices()
            .nth(column.saturating_sub(1))
            .map_or(rest.len(), |(index, _)| index)
}

pub(crate) fn context(text: &str, offset: usize) -> Option<Context> {
    let before = &text[..offset.min(text.len())];
    let mut scanner = Scanner::default();
    for char in before.chars() {
        scanner.step(char);
    }
    let line = &before[before.rfind('\n').map_or(0, |end| end + 1)..];
    scanner.context(line)
}

pub(crate) fn target(text: &str, offset: usize) -> Option<Target> {
    let at = context(text, offset)?;
    match at.spot {
        Spot::Value { key, quoted: true } => {
            let rest = &text[offset..];
            let end = rest.find(['"', '\'', '\n']).unwrap_or(rest.len());
            Some(Target::Value {
                key,
                text: format!("{}{}", at.typed, &rest[..end]),
            })
        }
        Spot::Value { .. } => None,
        Spot::Header { .. } | Spot::Key { .. } => {
            let end = text[offset..]
                .char_indices()
                .find(|(_, char)| !is_word(*char) && *char != '"')
                .map_or(text.len(), |(index, _)| offset + index);
            let whole = context(text, end)?;
            match whole.spot {
                Spot::Header { mut path } | Spot::Key { mut path } => {
                    if !whole.typed.is_empty() {
                        path.push(whole.typed);
                    }
                    Some(Target::Key(path))
                }
                Spot::Value { .. } => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Context {
        let offset = text.find('|').expect("a cursor");
        let text = text.replace('|', "");
        context(&text, offset).expect("a context")
    }

    fn path(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|key| (*key).to_owned()).collect()
    }

    #[test]
    fn finds_the_table_and_the_key_being_typed() {
        assert_eq!(
            at("[tasks.build]\nout|"),
            Context {
                spot: Spot::Key {
                    path: path(&["tasks", "build"])
                },
                typed: "out".to_owned(),
            }
        );
        assert_eq!(
            at("[tasks.\"web#build\"]\n|"),
            Context {
                spot: Spot::Key {
                    path: path(&["tasks", "web#build"])
                },
                typed: String::new(),
            }
        );
        assert_eq!(
            at("tasks.build.c|"),
            Context {
                spot: Spot::Key {
                    path: path(&["tasks", "build"])
                },
                typed: "c".to_owned(),
            }
        );
    }

    #[test]
    fn finds_the_key_of_a_value_across_lines_and_inline_tables() {
        assert_eq!(
            at("[tasks.build]\ndependsOn = [\n  \"^build\",\n  \"co|"),
            Context {
                spot: Spot::Value {
                    key: path(&["tasks", "build", "dependsOn"]),
                    quoted: true,
                },
                typed: "co".to_owned(),
            }
        );
        assert_eq!(
            at("[tasks.dev]\nready = { port = 3000, ti|"),
            Context {
                spot: Spot::Key {
                    path: path(&["tasks", "dev", "ready"])
                },
                typed: "ti".to_owned(),
            }
        );
        assert_eq!(
            at("[run]\ncontinue = |"),
            Context {
                spot: Spot::Value {
                    key: path(&["run", "continue"]),
                    quoted: false,
                },
                typed: String::new(),
            }
        );
    }

    #[test]
    fn finds_a_header_being_typed_and_ignores_comments() {
        assert_eq!(
            at("[tasks.bu|"),
            Context {
                spot: Spot::Header {
                    path: path(&["tasks"])
                },
                typed: "bu".to_owned(),
            }
        );
        let text = "# [run] here|";
        assert_eq!(context(&text.replace('|', ""), text.len() - 1), None);
    }

    #[test]
    fn finds_the_whole_key_or_string_under_the_cursor() {
        let text = "[tasks.build]\ndependsOn = [\"^codegen\"]\nout = 1\n";
        let inside = text.find("codegen").expect("found") + 2;
        assert_eq!(
            target(text, inside),
            Some(Target::Value {
                key: path(&["tasks", "build", "dependsOn"]),
                text: "^codegen".to_owned(),
            })
        );
        let key = text.find("ependsOn").expect("found");
        assert_eq!(
            target(text, key),
            Some(Target::Key(path(&["tasks", "build", "dependsOn"])))
        );
        let header = text.find("uild").expect("found");
        assert_eq!(
            target(text, header),
            Some(Target::Key(path(&["tasks", "build"])))
        );
    }

    #[test]
    fn converts_between_positions_and_offsets_in_utf16() {
        let text = "a = \"é😀\"\nb = 1\n";
        let emoji_end = text.find('"').expect("found") + 1 + 'é'.len_utf8() + '😀'.len_utf8();
        assert_eq!(position(text, emoji_end), Position::new(0, 8));
        assert_eq!(offset(text, Position::new(0, 8)), emoji_end);
        assert_eq!(
            offset(text, Position::new(1, 2)),
            text.find("= 1").expect("found")
        );
        assert_eq!(offset(text, Position::new(9, 0)), text.len());
        assert_eq!(line_column(text, 2, 3), text.find("= 1").expect("found"));
    }
}
