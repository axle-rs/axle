#[derive(Debug, PartialEq, Eq)]
enum Token<'a> {
    Word { text: &'a str, after_dot: bool },
    Text(String),
    Mark(u8),
}

const BEFORE_EXPRESSION: &[&str] = &[
    "return",
    "typeof",
    "instanceof",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "case",
    "do",
    "else",
    "yield",
    "await",
];

struct Lexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    braces: Vec<usize>,
    depth: usize,
}

const fn word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            at: 0,
            braces: Vec::new(),
            depth: 0,
        }
    }

    fn peek(&self, ahead: usize) -> Option<u8> {
        self.bytes.get(self.at + ahead).copied()
    }

    fn skip_line(&mut self) {
        while let Some(byte) = self.peek(0) {
            if byte == b'\n' {
                return;
            }
            self.at += 1;
        }
    }

    fn skip_block(&mut self) {
        self.at += 2;
        while self.at < self.bytes.len() {
            if self.peek(0) == Some(b'*') && self.peek(1) == Some(b'/') {
                self.at += 2;
                return;
            }
            self.at += 1;
        }
    }

    fn string(&mut self, quote: u8) -> String {
        self.at += 1;
        let mut value = Vec::new();
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            match byte {
                b'\\' => {
                    if let Some(next) = self.peek(0) {
                        value.push(next);
                        self.at += 1;
                    }
                }
                b'\n' => break,
                _ if byte == quote => break,
                _ => value.push(byte),
            }
        }
        String::from_utf8_lossy(&value).into_owned()
    }

    fn template(&mut self) {
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            match byte {
                b'\\' => self.at += 1,
                b'`' => return,
                b'$' if self.peek(0) == Some(b'{') => {
                    self.at += 1;
                    self.depth += 1;
                    self.braces.push(self.depth);
                    return;
                }
                _ => {}
            }
        }
    }

    fn regex(&mut self) {
        self.at += 1;
        let mut class = false;
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            match byte {
                b'\\' => self.at += 1,
                b'[' => class = true,
                b']' => class = false,
                b'/' if !class => break,
                b'\n' => return,
                _ => {}
            }
        }
        while self.peek(0).is_some_and(word_byte) {
            self.at += 1;
        }
    }

    fn regex_allowed(previous: Option<&Token<'_>>) -> bool {
        match previous {
            None => true,
            Some(Token::Mark(mark)) => !matches!(mark, b')' | b']' | b'}'),
            Some(Token::Word { text, .. }) => BEFORE_EXPRESSION.contains(text),
            Some(Token::Text(_)) => false,
        }
    }

    fn next(&mut self, previous: Option<&Token<'_>>) -> Option<Token<'a>> {
        loop {
            let byte = self.peek(0)?;
            match byte {
                _ if byte.is_ascii_whitespace() => self.at += 1,
                b'/' if self.peek(1) == Some(b'/') => self.skip_line(),
                b'/' if self.peek(1) == Some(b'*') => self.skip_block(),
                b'/' if Self::regex_allowed(previous) => self.regex(),
                b'\'' | b'"' => return Some(Token::Text(self.string(byte))),
                b'`' => {
                    self.at += 1;
                    self.template();
                }
                b'{' => {
                    self.at += 1;
                    self.depth += 1;
                    return Some(Token::Mark(byte));
                }
                b'}' => {
                    self.at += 1;
                    if self.braces.last() == Some(&self.depth) {
                        self.braces.pop();
                        self.depth -= 1;
                        self.template();
                        continue;
                    }
                    self.depth = self.depth.saturating_sub(1);
                    return Some(Token::Mark(byte));
                }
                _ if word_byte(byte) => {
                    let after_dot = matches!(previous, Some(Token::Mark(b'.')));
                    let start = self.at;
                    while self.peek(0).is_some_and(word_byte) {
                        self.at += 1;
                    }
                    return Some(Token::Word {
                        text: &self.text[start..self.at],
                        after_dot,
                    });
                }
                _ => {
                    self.at += 1;
                    return Some(Token::Mark(byte));
                }
            }
        }
    }
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut lexer = Lexer::new(text);
    let mut found: Vec<Token<'_>> = Vec::new();
    while let Some(token) = lexer.next(found.last()) {
        found.push(token);
    }
    found
}

#[must_use]
pub fn specifiers(text: &str) -> Vec<String> {
    let tokens = tokens(text);
    let text_at = |place: usize| match tokens.get(place) {
        Some(Token::Text(value)) => Some(value.clone()),
        _ => None,
    };
    let mark_at = |place: usize, mark: u8| tokens.get(place) == Some(&Token::Mark(mark));
    let mut found = Vec::new();
    let mut waiting = false;
    for (place, token) in tokens.iter().enumerate() {
        match token {
            Token::Word {
                text: "import",
                after_dot: false,
            } => {
                if mark_at(place + 1, b'(') {
                    found.extend(text_at(place + 2));
                } else if let Some(value) = text_at(place + 1) {
                    found.push(value);
                } else if !mark_at(place + 1, b'.') {
                    waiting = true;
                }
            }
            Token::Word {
                text: "export",
                after_dot: false,
            } => waiting = true,
            Token::Word {
                text: "require",
                after_dot: false,
            } if mark_at(place + 1, b'(') => found.extend(text_at(place + 2)),
            Token::Word { text: "from", .. } if waiting => {
                if let Some(value) = text_at(place + 1) {
                    found.push(value);
                    waiting = false;
                }
            }
            Token::Mark(b';') => waiting = false,
            _ => {}
        }
    }
    found
}
