//! Turns source text into tokens, inserting statement-ending newlines.

use crate::ast::{BinOp, Holes};
use crate::diag::{Code, Diagnostic, Fix, Span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tok {
    Ident(String),
    /// Magnitude of a decimal literal, at most 2^31 so that `-2147483648` fits.
    Int(u32),
    /// The bits of a decimal literal.
    Float(u64),
    Str(String),
    /// The tokens of each value end in `Eof`.
    Holes(Box<Holes<Vec<Token>>>),
    Import,
    Export,
    Struct,
    Enum,
    Move,
    Fn,
    Let,
    If,
    Else,
    While,
    For,
    In,
    Return,
    Break,
    Continue,
    Match,
    Try,
    FatArrow,
    True,
    False,
    None,
    And,
    Or,
    /// `??`
    Fallback,
    Not,
    Amp,
    Mut,
    LParen,
    RParen,
    LBracket,
    RBracket,
    TypeOpen,
    TypeClose,
    LBrace,
    RBrace,
    Comma,
    Colon,
    ColonColon,
    Dot,
    DotDot,
    Hash,
    Arrow,
    Assign,
    /// `+=` and its like.
    Update(BinOp),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    /// One `///` line above a declaration or member, without the marker and one space.
    Doc(String),
    /// A newline that ends a statement.
    Newline,
    Eof,
    /// Text the lexer rejects. Lexing stops here and the parser reports the
    /// error when it reaches this token, so errors surface in source order.
    Invalid(Box<Diagnostic>),
}

#[derive(Clone, Debug, Eq)]
pub struct Token {
    /// Start of the token in source bytes, for precise edits.
    pub byte: usize,
    pub tok: Tok,
    pub span: Span,
}

/// The formatter compares programs whose tokens moved.
impl PartialEq for Token {
    fn eq(&self, other: &Self) -> bool {
        self.tok == other.tok
    }
}

/// Deepest nesting of blocks and expressions; keeps the recursive passes off
/// the end of the host stack.
pub const MAX_NESTING: u32 = 200;

/// Largest literal magnitude: `2147483648`, valid only after a unary minus.
pub const MAX_LITERAL_MAGNITUDE: u32 = 1 << 31;

/// The word that makes a function public. A placeholder until agents have been
/// tested with alternatives, so nothing else spells it out.
pub const EXPORT: &str = "export";

const RESERVED: [&str; 5] = ["async", "await", "region", "trait", "mut"];

/// A single identifier, including no whitespace, comments or reserved words.
pub fn is_identifier(name: &str) -> bool {
    matches!(
        lex(name).as_slice(),
        [ident, end] if ident.tok == Tok::Ident(name.into()) && end.tok == Tok::Eof
    )
}

/// Lexes the whole file. The returned list always ends in `Eof` or `Invalid`.
pub fn lex(src: &str) -> Vec<Token> {
    let mut lexer = Lexer::new(src, None);
    lexer.run();
    lexer.tokens
}

/// A token or comment exactly as it was written, for the formatter.
pub struct Piece {
    /// `None` for a comment or a `#!` line.
    pub tok: Option<Tok>,
    pub text: String,
    pub line: u32,
    pub col: u32,
    /// Its first character, counted from the start of the source.
    pub start: usize,
    /// The tokens of the values in a string. `Eof` ends each value.
    pub inside: Vec<Piece>,
}

/// Lexes a file without errors, keeping comments and leaving out newlines that
/// end statements: the lines of the pieces tell where those were.
pub fn pieces(src: &str) -> Vec<Piece> {
    let mut lexer = Lexer::new(src, Some(Vec::new()));
    lexer.run();
    lexer.pieces.expect("asked for above")
}

struct Lexer {
    chars: Vec<char>,
    pos: usize,
    byte: usize,
    line: u32,
    col: u32,
    paren_depth: u32,
    type_depth: u32,
    brace_depth: u32,
    in_type: bool,
    /// How many strings with values are around the cursor.
    holes: u32,
    tokens: Vec<Token>,
    pieces: Option<Vec<Piece>>,
    /// The pieces in the string that is being read.
    inside: Vec<Piece>,
}

impl Lexer {
    fn new(src: &str, pieces: Option<Vec<Piece>>) -> Self {
        Lexer {
            chars: src.chars().collect(),
            pos: 0,
            byte: 0,
            line: 1,
            col: 1,
            paren_depth: 0,
            type_depth: 0,
            brace_depth: 0,
            in_type: false,
            holes: 0,
            tokens: Vec::new(),
            pieces,
            inside: Vec::new(),
        }
    }

    /// Records what was read since `start`, if anyone wants to know.
    fn keep(&mut self, tok: Option<&Tok>, start: usize, span: Span) {
        if let Some(pieces) = &mut self.pieces {
            pieces.push(Piece {
                tok: tok.cloned(),
                text: self.chars[start..self.pos].iter().collect(),
                line: span.line,
                col: span.col,
                start,
                inside: std::mem::take(&mut self.inside),
            });
        }
    }

    fn run(&mut self) {
        // `#!/usr/bin/env sugu` tells the system how to start the file.
        if self.chars.starts_with(&['#', '!']) {
            while self.peek(0).is_some_and(|c| c != '\n') {
                self.bump();
            }
            self.keep(None, 0, Span { line: 1, col: 1 });
        }
        loop {
            let start = self.pos;
            let byte = self.byte;
            let span = self.span();
            let Some(c) = self.peek(0) else {
                self.push(Tok::Eof, span, byte);
                return;
            };
            let tok = match c {
                ' ' | '\t' | '\r' => {
                    self.bump();
                    continue;
                }
                '\n' => {
                    self.bump();
                    if self.paren_depth == 0 && self.last_ends_statement() {
                        self.push(Tok::Newline, span, byte);
                    }
                    continue;
                }
                '/' if self.peek(1) == Some('/') => {
                    let doc = self.comment();
                    let Some(doc) = doc else {
                        self.keep(None, start, span);
                        continue;
                    };
                    Tok::Doc(doc)
                }
                _ => self.token(c, span),
            };
            self.keep(Some(&tok), start, span);
            let stop = matches!(tok, Tok::Invalid(_));
            self.push(tok, span, byte);
            if stop {
                return;
            }
        }
    }

    fn token(&mut self, c: char, span: Span) -> Tok {
        match c {
            '"' => self.string(span),
            '0'..='9' => self.number(span),
            c if c.is_ascii_alphabetic() || c == '_' => self.word(span),
            _ => self.punct(c, span),
        }
    }

    /// Reads the value in a string from behind its `\(` to the matching `)`. Gives its
    /// tokens, or what is wrong with it.
    fn hole(&mut self, opened: Span) -> Result<Vec<Token>, Tok> {
        if self.holes == MAX_NESTING {
            let message = format!("nesting is too deep; the limit is {MAX_NESTING} levels");
            return Err(invalid(Code::NestingTooDeep, opened, message));
        }
        let outer = std::mem::take(&mut self.tokens);
        let mut inside = std::mem::take(&mut self.inside);
        let pieces = self.pieces.as_mut().map(std::mem::take);
        let depth = self.paren_depth;
        self.paren_depth += 1;
        self.holes += 1;
        let unclosed = || {
            let message = "this value in a string needs its `)` on the same line";
            invalid(Code::UnterminatedString, opened, message)
        };
        let wrong = loop {
            let (start, byte, span) = (self.pos, self.byte, self.span());
            let tok = match self.peek(0) {
                None | Some('\n') => unclosed(),
                Some(' ' | '\t' | '\r') => {
                    self.bump();
                    continue;
                }
                Some('/') if self.peek(1) == Some('/') => {
                    let message = "a comment can't stand inside a string";
                    invalid(Code::InvalidString, span, message)
                }
                Some(')') if self.paren_depth == depth + 1 => {
                    self.keep(Some(&Tok::Eof), start, span);
                    self.push(Tok::Eof, span, byte);
                    self.bump();
                    break None;
                }
                Some(c) => self.token(c, span),
            };
            if let Tok::Invalid(error) = &tok {
                // Without its `)`, the quote that ends the string seems to start another.
                let open = error.code == Code::UnterminatedString;
                break Some(if open { unclosed() } else { tok });
            }
            self.keep(Some(&tok), start, span);
            self.push(tok, span, byte);
        };
        self.holes -= 1;
        self.paren_depth = depth;
        let tokens = std::mem::replace(&mut self.tokens, outer);
        inside.extend(std::mem::replace(&mut self.pieces, pieces).unwrap_or_default());
        self.inside = inside;
        wrong.map_or(Ok(tokens), Err)
    }

    /// Skips a comment. Returns its text if it documents a declaration.
    fn comment(&mut self) -> Option<String> {
        let start = self.pos;
        while self.peek(0).is_some_and(|c| c != '\n') {
            self.bump();
        }
        let [_, _, '/', text @ ..] = &self.chars[start..self.pos] else {
            return None;
        };
        // A row of slashes is decoration.
        if text.first() == Some(&'/') || self.paren_depth > 0 {
            return None;
        }
        // Inside a type only a line of its own between members can document one.
        let above_member = self.in_type
            && self.tokens.last().is_some_and(|last| {
                last.span.line < self.line
                    && matches!(last.tok, Tok::LBrace | Tok::Newline | Tok::Doc(_))
            });
        if self.brace_depth > 0 && !above_member {
            return None;
        }
        let text: String = text.strip_prefix(&[' ']).unwrap_or(text).iter().collect();
        Some(text.trim_end().into())
    }

    /// Whether nothing but blanks stands on this line from there on.
    fn ends_line(&self, ahead: usize) -> bool {
        let rest = self.chars.get(self.pos + ahead..).unwrap_or_default();
        let mut rest = rest.iter().skip_while(|c| matches!(c, ' ' | '\t' | '\r'));
        matches!(rest.next(), None | Some('\n'))
    }

    fn punct(&mut self, c: char, span: Span) -> Tok {
        let next = self.peek(1);
        let (tok, len) = match (c, next) {
            ('-', Some('>')) => (Tok::Arrow, 2),
            ('=', Some('>')) => (Tok::FatArrow, 2),
            ('=', Some('=')) => (Tok::EqEq, 2),
            ('!', Some('=')) => (Tok::NotEq, 2),
            ('<', Some('=')) => (Tok::Le, 2),
            ('<', _) if self.opens_type() => (Tok::TypeOpen, 1),
            ('>', _) if self.type_depth > 0 => (Tok::TypeClose, 1),
            ('>', Some('=')) => (Tok::Ge, 2),
            (':', Some(':')) => (Tok::ColonColon, 2),
            ('&', Some('&')) => return self.word_operator("and", span),
            ('|', Some('|')) => return self.word_operator("or", span),
            ('(', _) => (Tok::LParen, 1),
            (')', _) => (Tok::RParen, 1),
            ('{', _) => (Tok::LBrace, 1),
            ('}', _) => (Tok::RBrace, 1),
            (',', _) => (Tok::Comma, 1),
            (':', _) => (Tok::Colon, 1),
            ('+', Some('+')) => {
                return invalid(
                    Code::UnexpectedToken,
                    span,
                    "write `x += 1` instead of `x++`",
                );
            }
            ('-', Some('-')) if self.ends_line(2) => {
                return invalid(
                    Code::UnexpectedToken,
                    span,
                    "write `x -= 1` instead of `x--`",
                );
            }
            ('+', Some('=')) => (Tok::Update(BinOp::Add), 2),
            ('-', Some('=')) => (Tok::Update(BinOp::Sub), 2),
            ('*', Some('=')) => (Tok::Update(BinOp::Mul), 2),
            ('/', Some('=')) => (Tok::Update(BinOp::Div), 2),
            ('%', Some('=')) => (Tok::Update(BinOp::Rem), 2),
            ('=', _) => (Tok::Assign, 1),
            ('+', _) => (Tok::Plus, 1),
            ('-', _) => (Tok::Minus, 1),
            ('?', Some('?')) => (Tok::Fallback, 2),
            ('*', _) => (Tok::Star, 1),
            ('/', _) => (Tok::Slash, 1),
            ('%', _) => (Tok::Percent, 1),
            ('<', _) => (Tok::Lt, 1),
            ('>', _) => (Tok::Gt, 1),
            ('!', _) => return invalid(Code::WordOperator, span, "use `not` instead of `!`"),
            ('?', _) => {
                let message = "write `try f()` to pass a failure on, or `a ?? b` for another value";
                return invalid(Code::WordOperator, span, message);
            }
            ('&', _) => (Tok::Amp, 1),
            ('#', _) => (Tok::Hash, 1),
            ('.', Some('.')) => (Tok::DotDot, 2),
            ('.', _) => (Tok::Dot, 1),
            ('[', _) => (Tok::LBracket, 1),
            (']', _) => (Tok::RBracket, 1),
            (';', _) => {
                return self.semicolon(span);
            }
            _ if c.is_alphabetic() => {
                return invalid(
                    Code::UnexpectedCharacter,
                    span,
                    format!("unexpected character `{c}`; identifiers are ASCII only"),
                );
            }
            _ => {
                return invalid(
                    Code::UnexpectedCharacter,
                    span,
                    format!("unexpected character `{}`", c.escape_debug()),
                );
            }
        };
        match tok {
            Tok::TypeOpen => self.type_depth += 1,
            Tok::TypeClose => self.type_depth -= 1,
            Tok::LParen | Tok::LBracket => self.paren_depth += 1,
            Tok::RParen | Tok::RBracket => self.paren_depth = self.paren_depth.saturating_sub(1),
            Tok::LBrace => {
                self.brace_depth += 1;
                self.in_type = matches!(&self.tokens[..], [.., keyword, name]
                    if matches!(keyword.tok, Tok::Struct | Tok::Enum) && matches!(name.tok, Tok::Ident(_)));
            }
            Tok::RBrace => {
                self.brace_depth = self.brace_depth.saturating_sub(1);
                self.in_type = false;
            }
            _ => {}
        }
        for _ in 0..len {
            self.bump();
        }
        tok
    }

    // Inside a function call, `x: Array < y` compares a variable named Array.
    fn opens_type(&self) -> bool {
        matches!(&self.tokens[..], [.., before, name]
            if matches!(&name.tok, Tok::Ident(s) if matches!(s.as_str(), "Array" | "Map" | "Result" | "Option"))
                && (self.in_type || self.brace_depth == 0 || self.paren_depth == 0)
                && (matches!(before.tok, Tok::Colon | Tok::Arrow | Tok::Amp | Tok::Mut | Tok::TypeOpen)
                    || self.in_type && before.tok == Tok::LParen
                    || self.type_depth > 0 && before.tok == Tok::Comma))
    }

    fn word(&mut self, span: Span) -> Tok {
        let mut word = String::new();
        while let Some(c) = self
            .peek(0)
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            word.push(c);
            self.bump();
        }
        match word.as_str() {
            "import" => Tok::Import,
            EXPORT => Tok::Export,
            "struct" => Tok::Struct,
            "enum" => Tok::Enum,
            "move" => Tok::Move,
            "fn" => Tok::Fn,
            "let" => Tok::Let,
            "if" => Tok::If,
            "else" => Tok::Else,
            "while" => Tok::While,
            "for" => Tok::For,
            "in" => Tok::In,
            "return" => Tok::Return,
            "break" => Tok::Break,
            "continue" => Tok::Continue,
            "match" => Tok::Match,
            "try" => Tok::Try,
            "true" => Tok::True,
            "false" => Tok::False,
            "None" => Tok::None,
            "and" => Tok::And,
            "or" => Tok::Or,
            "not" => Tok::Not,
            "mut" if self.tokens.last().is_some_and(|t| t.tok == Tok::Amp) => Tok::Mut,
            w if RESERVED.contains(&w) => unsupported(&format!("`{w}`"), span),
            _ => Tok::Ident(word),
        }
    }

    /// Letters and digits, as far as they go.
    fn run_of_letters(&mut self, text: &mut String) {
        while let Some(c) = self
            .peek(0)
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            text.push(c);
            self.bump();
        }
    }

    fn number(&mut self, span: Span) -> Tok {
        let mut text = String::new();
        self.run_of_letters(&mut text);
        if self.peek(0) == Some('.') && self.peek(1).is_some_and(|c| c.is_ascii_digit()) {
            text.push('.');
            self.bump();
            self.run_of_letters(&mut text);
        }
        // Only a sign after the last `e` belongs to the number.
        if text.ends_with(['e', 'E'])
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || b".eE".contains(&b))
            && let Some(sign @ ('+' | '-')) = self.peek(0)
            && self.peek(1).is_some_and(|c| c.is_ascii_digit())
        {
            text.push(sign);
            self.bump();
            self.run_of_letters(&mut text);
        }
        let start = text.trim_start_matches(|c: char| c.is_ascii_digit());
        if start.starts_with(['.', 'e', 'E']) {
            return decimal(&text, span);
        }
        if !text.bytes().all(|b| b.is_ascii_digit()) {
            return invalid(
                Code::InvalidInteger,
                span,
                format!("invalid integer literal `{text}`"),
            );
        }
        if text.len() > 1 && text.starts_with('0') {
            return invalid(
                Code::InvalidInteger,
                span,
                format!("integer literal `{text}` has a leading zero"),
            );
        }
        match text.parse::<u32>() {
            Ok(n) if n <= MAX_LITERAL_MAGNITUDE => Tok::Int(n),
            _ => invalid(
                Code::IntegerRange,
                span,
                format!("integer literal `{text}` is out of range for Int"),
            ),
        }
    }

    /// Lexes a string literal.
    fn string(&mut self, span: Span) -> Tok {
        self.bump();
        let mut value = String::new();
        let mut values = Vec::new();
        loop {
            let here = self.span();
            match self.peek(0) {
                None | Some('\n') => {
                    return invalid(
                        Code::UnterminatedString,
                        span,
                        "unterminated string literal",
                    );
                }
                Some('\0') => {
                    return invalid(
                        Code::InvalidString,
                        here,
                        "string literals cannot contain NUL",
                    );
                }
                Some('"') => {
                    self.bump();
                    if values.is_empty() {
                        return Tok::Str(value);
                    }
                    let last = value;
                    return Tok::Holes(Box::new(Holes { values, last }));
                }
                Some('\\') => {
                    self.bump();
                    let escaped = match self.peek(0) {
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some('r') => '\r',
                        Some('\\') => '\\',
                        Some('"') => '"',
                        Some('(') => {
                            self.bump();
                            match self.hole(here) {
                                Ok(tokens) => values.push((std::mem::take(&mut value), tokens)),
                                Err(wrong) => return wrong,
                            }
                            continue;
                        }
                        _ => {
                            return invalid(
                                Code::InvalidString,
                                here,
                                "unknown escape; use \\n, \\t, \\r, \\\\, \\\" or \\(value)",
                            );
                        }
                    };
                    self.bump();
                    value.push(escaped);
                }
                Some(c) => {
                    self.bump();
                    value.push(c);
                }
            }
        }
    }

    /// `&&` or `||` at the cursor, which Sugu writes as a word. Swapping them is
    /// certain to be right only after an operand.
    fn word_operator(&self, word: &str, span: Span) -> Tok {
        let symbol = if word == "and" { "&&" } else { "||" };
        let message = format!("use `{word}` instead of `{symbol}`");
        let mut error = Diagnostic::new(Code::WordOperator, span, message);
        let after = self.peek(symbol.len());
        if self.last_ends_operand() && !matches!(after, None | Some('&' | '|' | '=')) {
            let before = self.pos.checked_sub(1).and_then(|pos| self.chars.get(pos));
            let pad = |neighbor: Option<char>| match neighbor {
                Some(c) if !c.is_whitespace() => " ",
                _ => "",
            };
            let start = self.byte;
            error = error.with_fix(Fix {
                start,
                end: start + symbol.len(),
                replacement: format!("{}{word}{}", pad(before.copied()), pad(after)),
            });
        }
        Tok::Invalid(Box::new(error))
    }

    /// Dropping a semicolon is certain to be right only where a statement and
    /// its line both end.
    fn semicolon(&self, span: Span) -> Tok {
        let message = "semicolons are not used; end a statement with a newline";
        let mut error = Diagnostic::new(Code::Semicolon, span, message);
        let rest = &self.chars[self.pos + 1..];
        let blank = rest.iter().take_while(|c| matches!(c, ' ' | '\t' | '\r'));
        let ends_line = match &rest[blank.count()..] {
            [] | ['\n', ..] => true,
            // Outside a function, `///` would become documentation.
            ['/', '/', '/', after @ ..] => self.brace_depth > 0 || after.first() == Some(&'/'),
            ['/', '/', ..] => true,
            _ => false,
        };
        if ends_line && self.paren_depth == 0 && self.last_ends_statement() {
            let start = self.byte;
            error = error.with_fix(Fix {
                start,
                end: start + 1,
                replacement: String::new(),
            });
        }
        Tok::Invalid(Box::new(error))
    }

    fn last_ends_statement(&self) -> bool {
        self.tokens
            .last()
            .is_some_and(|last| ends_statement(&last.tok))
    }

    fn last_ends_operand(&self) -> bool {
        self.tokens
            .last()
            .is_some_and(|last| ends_operand(&last.tok))
    }

    fn push(&mut self, tok: Tok, span: Span, byte: usize) {
        self.tokens.push(Token { tok, span, byte });
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.pos + ahead).copied()
    }

    fn bump(&mut self) {
        self.byte += self.chars[self.pos].len_utf8();
        if self.peek(0) == Some('\n') {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        self.pos += 1;
    }

    fn span(&self) -> Span {
        Span {
            line: self.line,
            col: self.col,
        }
    }
}

fn invalid(code: Code, span: Span, message: impl Into<String>) -> Tok {
    Tok::Invalid(Box::new(Diagnostic::new(code, span, message)))
}

fn unsupported(what: &str, span: Span) -> Tok {
    let message = format!("this alpha does not support {what}");
    invalid(Code::UnsupportedFeature, span, message)
}

/// A literal with a point or an exponent.
fn decimal(text: &str, span: Span) -> Tok {
    let plain = |digits: &str| digits == "0" || !digits.starts_with('0');
    let (number, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let whole = number.split('.').next().unwrap_or(number);
    // Everything else that isn't a number is no JSON number either.
    let valid = plain(whole)
        && plain(exponent.strip_prefix('-').unwrap_or(exponent))
        && !text.contains(['E', '+']);
    match crate::float::read(text) {
        Ok(value) if valid => {
            if value == 0.0 && number.bytes().any(|b| b.is_ascii_digit() && b != b'0') {
                let message = format!("`{text}` is too small to differ from zero");
                return invalid(Code::FloatRange, span, message);
            }
            Tok::Float(value.to_bits())
        }
        Err(crate::float::ReadError::TooLarge) if valid => {
            let message = format!("`{text}` is out of range for Float");
            invalid(Code::FloatRange, span, message)
        }
        _ => {
            let message =
                format!("invalid decimal number `{text}`. Write it like `1.5`, `2e10` or `1.5e-7`");
            invalid(Code::InvalidFloat, span, message)
        }
    }
}

/// Whether a newline after this token ends a statement, outside parentheses.
pub fn ends_statement(tok: &Tok) -> bool {
    ends_operand(tok)
        || matches!(
            tok,
            Tok::Return | Tok::Break | Tok::Continue | Tok::RBrace | Tok::TypeClose
        )
}

pub fn ends_operand(tok: &Tok) -> bool {
    matches!(
        tok,
        Tok::Ident(_)
            | Tok::Int(_)
            | Tok::Float(_)
            | Tok::Str(_)
            | Tok::Holes(..)
            | Tok::True
            | Tok::False
            | Tok::None
            | Tok::RParen
            | Tok::RBracket
    )
}
