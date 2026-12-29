//! Adapted from the alpha's `host/src/lexer.rs`: same tokens and newline rule,
//! plus the punctuation and keywords this question needs. It borrows its text.

use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tok<'a> {
    Ident(&'a str),
    /// A reserved word, such as `fn`.
    Key(&'a str),
    Int(i64),
    Str(&'a str),
    /// One `///` line without its marker.
    Doc(&'a str),
    /// Punctuation, such as `->`.
    P(&'static str),
    Newline,
    Eof,
    Invalid,
}

/// As a reader sees it, for messages.
impl std::fmt::Debug for Tok<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Tok::Ident(text) | Tok::Key(text) | Tok::Str(text) => write!(f, "`{text}`"),
            Tok::P(text) => write!(f, "`{text}`"),
            Tok::Int(value) => write!(f, "`{value}`"),
            Tok::Doc(_) => f.write_str("a `///` comment"),
            Tok::Newline => f.write_str("the end of the line"),
            Tok::Eof => f.write_str("the end of the file"),
            Tok::Invalid => f.write_str("a character Sugu does not use"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    pub tok: Tok<'a>,
    pub line: u32,
    pub start: usize,
    pub end: usize,
}

const KEYWORDS: [&str; 21] = [
    "fn", "let", "if", "else", "while", "return", "true", "false", "and", "or", "not", "struct",
    "import", "export", "mut", "move", "opaque", "needs", "module", "as", "for",
];

const PUNCT: [&str; 26] = [
    "->", "==", "!=", "<=", ">=", "::", "(", ")", "{", "}", "[", "]", ",", ":", "=", "+", "-", "*",
    "/", "%", "<", ">", "&", "#", ".", "|",
];

pub fn lex(src: &str) -> Vec<Token<'_>> {
    let b = src.as_bytes();
    let mut out: Vec<Token> = Vec::with_capacity(src.len() / 4);
    let (mut i, mut line, mut parens) = (0, 1, 0u32);
    while i < b.len() {
        let start = i;
        let tok = match b[i] {
            b' ' | b'\t' | b'\r' => {
                i += 1;
                continue;
            }
            b'\n' => {
                i += 1;
                line += 1;
                if parens == 0 && out.last().is_some_and(|t| ends_statement(&t.tok)) {
                    out.push(Token {
                        tok: Tok::Newline,
                        line: line - 1,
                        start,
                        end: i,
                    });
                }
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                match src[start..i].strip_prefix("///") {
                    Some(text) => Tok::Doc(text.strip_prefix(' ').unwrap_or(text)),
                    None => continue,
                }
            }
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' && b[i] != b'\n' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
                if i > b.len() {
                    Tok::Invalid
                } else {
                    Tok::Str(&src[start..i])
                }
            }
            b'0'..=b'9' => {
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                src[start..i].parse().map_or(Tok::Invalid, Tok::Int)
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                let word = &src[start..i];
                if KEYWORDS.contains(&word) {
                    Tok::Key(word)
                } else {
                    Tok::Ident(word)
                }
            }
            _ => match PUNCT.iter().find(|p| src[i..].starts_with(**p)) {
                Some(p) => {
                    i += p.len();
                    match *p {
                        "(" => parens += 1,
                        ")" => parens = parens.saturating_sub(1),
                        _ => {}
                    }
                    Tok::P(p)
                }
                None => Tok::Invalid,
            },
        };
        out.push(Token {
            tok,
            line,
            start,
            end: i.min(src.len()),
        });
        if tok == Tok::Invalid {
            return out;
        }
    }
    out.push(Token {
        tok: Tok::Eof,
        line,
        start: src.len(),
        end: src.len(),
    });
    out
}

fn ends_statement(tok: &Tok) -> bool {
    matches!(
        tok,
        Tok::Ident(_)
            | Tok::Int(_)
            | Tok::Str(_)
            | Tok::P(")" | "}" | "]")
            | Tok::Key("true" | "false" | "return")
    )
}

/// Identifies a module's code: ordinary comments, spacing and positions do not count.
pub fn code_hash(tokens: &[Token]) -> u64 {
    let mut h = DefaultHasher::new();
    for t in tokens {
        t.tok.hash(&mut h);
    }
    h.finish()
}
