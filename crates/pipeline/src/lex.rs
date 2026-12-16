//! Tokens of the few Python statements outside node bodies: the
//! `pipeline(...)` call, the decorators and the `def` lines. Only literals
//! a file of the format needs are known; everything else is refused.

use super::Problem;

/// One token and the 1-based line it starts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// A name: `pipeline`, `layer`, `None`, `def`.
    Name(String),
    /// A string literal, unescaped.
    Str(String),
    /// One of `( ) [ ] , = : @`.
    Punct(char),
}

/// The tokens of `text`, which starts on line `first`.
///
/// # Errors
///
/// A [`Problem`] for a character or literal outside the format: comments,
/// numbers, string prefixes, triple quotes, unknown escapes.
pub fn tokens(text: &str, first: usize) -> Result<Vec<(usize, Token)>, Problem> {
    let mut out = Vec::new();
    let mut line = first;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\n' => line += 1,
            ' ' | '\t' | '\r' => {}
            '(' | ')' | '[' | ']' | ',' | '=' | ':' | '@' => out.push((line, Token::Punct(ch))),
            '"' | '\'' => out.push((line, Token::Str(string(&mut chars, ch, line)?))),
            ch if ch == '_' || ch.is_ascii_alphabetic() => {
                let mut name = String::from(ch);
                while let Some(&next) = chars.peek() {
                    if next == '_' || next.is_ascii_alphanumeric() {
                        name.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if matches!(chars.peek(), Some('"' | '\'')) {
                    return Err(Problem::at(line, format!("string prefix `{name}` is not allowed")));
                }
                out.push((line, Token::Name(name)));
            }
            '#' => return Err(Problem::at(line, "comments are allowed only inside a node's body")),
            other => return Err(Problem::at(line, format!("unexpected `{other}`"))),
        }
    }
    Ok(out)
}

/// The rest of a string literal opened by `quote`, unescaped.
fn string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, quote: char, line: usize) -> Result<String, Problem> {
    let mut value = String::new();
    if chars.peek() == Some(&quote) {
        chars.next();
        if chars.peek() == Some(&quote) {
            return Err(Problem::at(
                line,
                "triple-quoted strings are allowed only as docstrings and SQL",
            ));
        }
        return Ok(value);
    }
    loop {
        match chars.next() {
            None | Some('\n') => return Err(Problem::at(line, "string not closed on its line")),
            Some(ch) if ch == quote => return Ok(value),
            Some('\\') => value.push(escape(chars.next(), line)?),
            Some(ch) => value.push(ch),
        }
    }
}

/// The character an escape sequence stands for.
fn escape(next: Option<char>, line: usize) -> Result<char, Problem> {
    match next {
        Some('\\') => Ok('\\'),
        Some('"') => Ok('"'),
        Some('\'') => Ok('\''),
        Some('n') => Ok('\n'),
        Some('t') => Ok('\t'),
        _ => Err(Problem::at(line, "only the escapes \\\\ \\\" \\' \\n \\t are allowed")),
    }
}

/// A keyword argument's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// `None`.
    None,
    /// A string.
    Str(String),
    /// A list of strings.
    List(Vec<String>),
}

/// A call `name(key=value, ...)` read from tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// The called name.
    pub name: String,
    /// The keyword arguments in file order, with the line of each.
    pub args: Vec<(usize, String, Value)>,
}

/// A cursor over tokens.
pub struct Cursor {
    tokens: Vec<(usize, Token)>,
    at: usize,
    last_line: usize,
}

impl Cursor {
    /// A cursor at the first of `tokens`; `last_line` is reported at the end.
    #[must_use]
    pub const fn new(tokens: Vec<(usize, Token)>, last_line: usize) -> Self {
        Self {
            tokens,
            at: 0,
            last_line,
        }
    }

    /// The line of the next token, or the last line at the end.
    #[must_use]
    pub fn line(&self) -> usize {
        self.tokens.get(self.at).map_or(self.last_line, |(line, _)| *line)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).map(|(_, token)| token.clone());
        self.at += 1;
        token
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at).map(|(_, token)| token)
    }

    /// Takes the punctuation `ch` or refuses.
    ///
    /// # Errors
    ///
    /// When the next token is something else.
    pub fn punct(&mut self, ch: char) -> Result<(), Problem> {
        let line = self.line();
        match self.next() {
            Some(Token::Punct(found)) if found == ch => Ok(()),
            _ => Err(Problem::at(line, format!("expected `{ch}`"))),
        }
    }

    /// Takes a name or refuses.
    ///
    /// # Errors
    ///
    /// When the next token is no name.
    pub fn name(&mut self) -> Result<String, Problem> {
        let line = self.line();
        match self.next() {
            Some(Token::Name(name)) => Ok(name),
            _ => Err(Problem::at(line, "expected a name")),
        }
    }

    /// Whether every token was taken.
    #[must_use]
    pub fn done(&self) -> bool {
        self.at >= self.tokens.len()
    }

    /// Refuses tokens left over.
    ///
    /// # Errors
    ///
    /// When a token is left.
    pub fn end(&self) -> Result<(), Problem> {
        if self.done() {
            Ok(())
        } else {
            Err(Problem::at(self.line(), "unexpected text after the statement"))
        }
    }

    /// Reads `name(key=value, ...)`.
    ///
    /// # Errors
    ///
    /// When the tokens are no such call.
    pub fn call(&mut self) -> Result<Call, Problem> {
        let name = self.name()?;
        self.punct('(')?;
        let mut args = Vec::new();
        while self.peek() != Some(&Token::Punct(')')) {
            let line = self.line();
            let key = self.name()?;
            self.punct('=')?;
            args.push((line, key, self.value()?));
            if self.peek() != Some(&Token::Punct(')')) {
                self.punct(',')?;
            }
        }
        self.punct(')')?;
        Ok(Call { name, args })
    }

    /// Reads `( name, ... )`, the parameters of a `def`.
    ///
    /// # Errors
    ///
    /// When the tokens are no such list.
    pub fn parameters(&mut self) -> Result<Vec<String>, Problem> {
        self.punct('(')?;
        let mut names = Vec::new();
        while self.peek() != Some(&Token::Punct(')')) {
            names.push(self.name()?);
            if self.peek() != Some(&Token::Punct(')')) {
                self.punct(',')?;
            }
        }
        self.punct(')')?;
        Ok(names)
    }

    fn value(&mut self) -> Result<Value, Problem> {
        let line = self.line();
        match self.next() {
            Some(Token::Name(name)) if name == "None" => Ok(Value::None),
            Some(Token::Str(text)) => Ok(Value::Str(text)),
            Some(Token::Punct('[')) => {
                let mut items = Vec::new();
                loop {
                    let line = self.line();
                    match self.next() {
                        Some(Token::Punct(']')) => return Ok(Value::List(items)),
                        Some(Token::Str(text)) => items.push(text),
                        _ => return Err(Problem::at(line, "a list holds only strings")),
                    }
                    match self.next() {
                        Some(Token::Punct(']')) => return Ok(Value::List(items)),
                        Some(Token::Punct(',')) => {}
                        _ => return Err(Problem::at(line, "expected `,` or `]`")),
                    }
                }
            }
            _ => Err(Problem::at(line, "a value is a string, a list of strings or None")),
        }
    }
}
