//! Same interface subset and result as parse.sg, using Rust slices and Result.

use std::fmt::Write;

#[derive(Clone, Copy)]
struct Token<'a> {
    text: &'a str,
    line: usize,
    column: usize,
}

impl Token<'_> {
    fn location(self) -> String {
        format!("{}:{}", self.line, self.column)
    }

    fn error(self, code: &str) -> String {
        format!("{code} {}", self.location())
    }
}

fn scan(source: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut eof = Token {
        text: "",
        line: 1,
        column: 1,
    };
    for (row, line) in source.split('\n').enumerate() {
        let mut rest = line.trim_start();
        while !rest.is_empty() {
            let column = line.len() - rest.len() + 1;
            let word = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_';
            let size = if rest.starts_with("///") && !rest.starts_with("////") {
                rest.len()
            } else if rest.starts_with("//") {
                break;
            } else if rest.starts_with("->") {
                2
            } else if word(&rest.as_bytes()[0]) {
                rest.bytes().take_while(word).count()
            } else {
                rest.chars().next().unwrap().len_utf8()
            };
            let (text, tail) = rest.split_at(size);
            tokens.push(Token {
                text,
                line: row + 1,
                column,
            });
            rest = tail.trim_start();
        }
        eof = Token {
            text: "",
            line: row + 1,
            column: line.len() + 1,
        };
    }
    tokens.push(eof);
    tokens
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    at: usize,
    references: Vec<Token<'a>>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Token<'a> {
        self.tokens[self.at]
    }

    fn accept(&mut self, text: &str) -> bool {
        if self.peek().text != text {
            return false;
        }
        self.at += 1;
        true
    }

    fn require(&mut self, text: &str) -> Result<(), String> {
        if self.accept(text) {
            Ok(())
        } else {
            Err(self.peek().error("unexpected-token"))
        }
    }

    fn identifier(&mut self) -> Result<Token<'a>, String> {
        let token = self.peek();
        if !token
            .text
            .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        {
            return Err(token.error("unexpected-token"));
        }
        self.at += 1;
        Ok(token)
    }

    fn declare(&mut self, names: &mut Vec<&'a str>) -> Result<Token<'a>, String> {
        let name = self.identifier()?;
        if names.contains(&name.text) {
            return Err(name.error("duplicate-name"));
        }
        names.push(name.text);
        Ok(name)
    }

    fn type_name(&mut self) -> Result<String, String> {
        if self.accept("Array") {
            self.require("<")?;
            let item = self.type_name()?;
            self.require(">")?;
            return Ok(format!("Array<{item}>"));
        }
        let name = self.identifier()?;
        self.references.push(name);
        Ok(name.text.into())
    }

    fn members(&mut self, fields: bool) -> Result<String, String> {
        let mut names = Vec::new();
        let mut parts = Vec::new();
        let close = if fields { "}" } else { ")" };
        while !self.accept(close) {
            let name = self.declare(&mut names)?;
            self.require(":")?;
            let mode = if fields || !self.accept("&") {
                ""
            } else if self.accept("mut") {
                "&mut "
            } else {
                "&"
            };
            let entry = format!("{}: {mode}{}", name.text, self.type_name()?);
            if fields {
                parts.push(format!("    {entry}\n"));
                if self.peek().line == name.line && self.peek().text != close {
                    return Err(self.peek().error("unexpected-token"));
                }
            } else {
                parts.push(entry);
                if self.peek().text != close {
                    self.require(",")?;
                }
            }
        }
        Ok(parts.join(if fields { "" } else { ", " }))
    }

    fn parse(mut self) -> Result<String, String> {
        let mut structs = Vec::new();
        let mut functions = vec!["print", "replace", "expect"];
        let mut positions = Vec::new();
        let mut declarations = Vec::new();
        while !self.peek().text.is_empty() {
            let mut decl = String::new();
            let first = self.peek();
            while self.peek().text.starts_with("///") {
                writeln!(decl, "{}", self.peek().text).unwrap();
                self.at += 1;
            }
            if self.peek().text.is_empty() {
                return Err(first.error("stray-docs"));
            }
            if self.accept("fn") {
                let name = self.declare(&mut functions)?;
                positions.push(name.location());
                self.require("(")?;
                write!(decl, "fn {}({})", name.text, self.members(false)?).unwrap();
                if self.accept("->") {
                    write!(decl, " -> {}", self.type_name()?).unwrap();
                }
            } else {
                if self.accept("move") {
                    decl.push_str("move ");
                }
                self.require("struct")?;
                let name = self.identifier()?;
                structs.push(name);
                positions.push(name.location());
                self.require("{")?;
                let body = self.members(true)?;
                if body.is_empty() {
                    return Err(name.error("empty-struct"));
                }
                write!(decl, "struct {} {{\n{body}}}", name.text).unwrap();
            }
            if !self.peek().text.is_empty() && self.peek().line == self.tokens[self.at - 1].line {
                return Err(self.peek().error("unexpected-token"));
            }
            decl.push('\n');
            declarations.push(decl);
        }
        let mut types = vec!["Int", "String", "Bool", "Array"];
        for name in structs {
            if types.contains(&name.text) || functions.contains(&name.text) {
                return Err(name.error("duplicate-name"));
            }
            types.push(name.text);
        }
        for name in self.references {
            if !types.contains(&name.text) {
                return Err(name.error("unknown-type"));
            }
        }
        Ok(format!(
            "{}\n{}",
            positions.join(" "),
            declarations.join("\n")
        ))
    }
}

/// Return name positions and canonical declarations, or the first diagnostic.
pub fn parse(source: &str) -> String {
    Parser {
        tokens: scan(source),
        at: 0,
        references: Vec::new(),
    }
    .parse()
    .unwrap_or_else(|error| error)
}
