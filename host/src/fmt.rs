//! The one way to lay out Sugu source.
//!
//! Prints from tokens and comments, never from the author's line breaks, except
//! that a blank line between statements stays. A line that fits in `WIDTH` columns
//! stays whole. Otherwise it breaks after its loosest operators, or without any,
//! inside the last brackets that open within `WIDTH`, with one item per line. Then
//! the same goes for each part and for what follows the brackets.

use crate::lexer::{self, Piece, Tok};
use crate::parser;

const WIDTH: usize = 100;
const INDENT: usize = 4;

/// Formats source that parses. `None` means the result would not be the same
/// program with the same comments, which is a bug in this file.
pub fn format(source: &str) -> Option<String> {
    let mut reader = Reader {
        pieces: lexer::pieces(source).into_iter().peekable(),
        line: 0,
    };
    let lines = reader.lines();
    let mut out = String::new();
    for (index, line) in lines.iter().enumerate() {
        if index > 0 && separate(&lines[index - 1], line) {
            out.push('\n');
        }
        print_line(line, 0, &mut out);
    }
    // A comma in brackets that hold no list would look the same to `meaning`,
    // but doesn't parse.
    let parses = parser::parse_either(&out).is_ok();
    (parses && meaning(source) == meaning(&out)).then_some(out)
}

/// Everything the parser and a reader of comments can see. The parser takes a
/// newline before `}` and a comma before a closing bracket or leaves them, so they
/// don't count.
fn meaning(source: &str) -> (Vec<Tok>, Vec<String>) {
    let mut tokens: Vec<Tok> = Vec::new();
    for token in lexer::lex(source) {
        let optional = match token.tok {
            Tok::RBrace | Tok::Eof => Some(Tok::Newline),
            Tok::RParen | Tok::RBracket => Some(Tok::Comma),
            _ => None,
        };
        if optional.is_some() && tokens.last() == optional.as_ref() {
            tokens.pop();
        }
        // After the last service in `needs {Input,}`.
        if token.tok == Tok::RBrace && tokens.last() == Some(&Tok::Comma) {
            tokens.pop();
        }
        tokens.push(token.tok);
    }
    let comments = lexer::pieces(source)
        .into_iter()
        .filter(|piece| piece.tok.is_none())
        .map(|piece| piece.text.trim_end().to_string());
    (tokens, comments.collect())
}

/// Whether a blank line goes between two lines at the top level. A comment stays
/// with what follows it, unless its author left a blank line.
fn separate(above: &Line, below: &Line) -> bool {
    let starts_with =
        |line: &Line, tok: Tok| matches!(line.nodes.first(), Some(Node::Tok(t, _)) if *t == tok);
    let import = |line: &Line| starts_with(line, Tok::Import);
    let comment = |line: &Line| matches!(line.nodes.first(), Some(Node::Comment { .. }));
    if matches!(above.nodes.first(), Some(Node::Tok(Tok::Doc(_), _))) {
        return false;
    }
    if comment(above) || (import(above) && (import(below) || comment(below))) {
        return below.blank_above;
    }
    true
}

/// A statement, a declaration, or a comment on its own.
struct Line {
    nodes: Vec<Node>,
    blank_above: bool,
}

enum Node {
    Tok(Tok, String),
    /// Runs to the end of the line it is on, so something must break after it.
    Comment {
        text: String,
        /// Whether nothing stood before it on its line.
        alone: bool,
    },
    Brackets(Brackets),
    Block(Block),
}

struct Brackets {
    /// `(`, `[`, or the `{` of `needs {Input}`.
    open: char,
    /// A list of arguments, parameters or elements allows trailing commas.
    list: bool,
    items: Vec<Item>,
    /// Comments below the last item.
    end: Vec<String>,
}

#[derive(Default)]
struct Item {
    above: Vec<String>,
    nodes: Vec<Node>,
    beside: Option<String>,
}

struct Block {
    /// A comment beside the `{`.
    beside: Option<String>,
    lines: Vec<Line>,
}

struct Reader {
    pieces: std::iter::Peekable<std::vec::IntoIter<Piece>>,
    /// The source line of the last piece read.
    line: u32,
}

impl Reader {
    fn next(&mut self) -> Option<Piece> {
        let piece = self.pieces.next()?;
        self.line = piece.line;
        Some(piece)
    }

    fn peek(&mut self) -> Option<&Tok> {
        self.pieces.peek()?.tok.as_ref()
    }

    fn on_new_line(&mut self) -> bool {
        let line = self.line;
        self.pieces.peek().is_some_and(|piece| piece.line > line)
    }

    /// The next piece, if it is a comment.
    fn comment(&mut self) -> Option<Node> {
        let alone = self.on_new_line() || self.line == 0;
        if self.pieces.peek()?.tok.is_some() {
            return None;
        }
        let text = self.next()?.text.trim_end().to_string();
        Some(Node::Comment { text, alone })
    }

    /// Reads up to a `}` or the end of the file.
    fn lines(&mut self) -> Vec<Line> {
        let mut lines = Vec::new();
        while self.pieces.peek().is_some() && !matches!(self.peek(), Some(Tok::RBrace | Tok::Eof)) {
            let above = self.line;
            let blank_above = self.pieces.peek().is_some_and(|p| p.line > above + 1);
            let nodes = match self.comment() {
                Some(comment) => vec![comment],
                None => self.statement(),
            };
            lines.push(Line { nodes, blank_above });
        }
        lines
    }

    fn statement(&mut self) -> Vec<Node> {
        let mut nodes = Vec::new();
        // Whether a newline after what was read ends the statement.
        let mut complete = false;
        while !(complete && self.on_new_line()) {
            if let Some(comment) = self.comment() {
                nodes.push(comment);
                continue;
            }
            match self.peek() {
                None | Some(Tok::RBrace | Tok::Eof) => break,
                _ => {}
            }
            let piece = self.next().expect("peeked above");
            let tok = piece.tok.expect("comments are read above");
            let doc = matches!(tok, Tok::Doc(_));
            complete = doc || lexer::ends_statement(&tok);
            let node = match tok {
                Tok::LParen | Tok::LBracket => {
                    complete = true;
                    Node::Brackets(self.brackets(&nodes, &tok))
                }
                Tok::LBrace if names_services(&nodes) => {
                    complete = true;
                    Node::Brackets(self.brackets(&nodes, &tok))
                }
                Tok::LBrace => {
                    complete = true;
                    let before = below(&mut nodes);
                    Node::Block(self.block(before))
                }
                tok => Node::Tok(tok, piece.text.trim_end().into()),
            };
            nodes.push(node);
        }
        nodes
    }

    /// Reads a block after its `{`. Comments that stood `before` it move inside,
    /// because nothing can follow a comment on its line.
    fn block(&mut self, mut before: Vec<String>) -> Block {
        let same_line = !self.on_new_line();
        if let Some(Node::Comment { text, .. }) = same_line.then(|| self.comment()).flatten() {
            before.push(text);
        }
        let beside = if before.len() == 1 {
            before.pop()
        } else {
            None
        };
        let alone = |text| Line {
            nodes: vec![Node::Comment { text, alone: true }],
            blank_above: false,
        };
        let mut lines: Vec<Line> = before.into_iter().map(alone).collect();
        lines.extend(self.lines());
        self.next(); // `}`
        Block { beside, lines }
    }

    fn brackets(&mut self, before: &[Node], open: &Tok) -> Brackets {
        let open = match open {
            Tok::LBracket => '[',
            Tok::LBrace => '{',
            _ => '(',
        };
        let mut before = before
            .iter()
            .rev()
            .filter(|node| !matches!(node, Node::Comment { .. }));
        let last = before.next();
        let list = match open {
            '[' => !last.is_some_and(ends_operand),
            // `if let Some(x)` names one payload, like an arm of `match` below.
            '(' => {
                matches!(last, Some(Node::Tok(Tok::Ident(_), _)))
                    && !matches!(before.next(), Some(Node::Tok(Tok::Let, _)))
            }
            _ => false,
        };
        let mut items: Vec<Item> = Vec::new();
        let mut item = Item::default();
        let mut type_depth = 0;
        loop {
            if let Some(Node::Comment { text, alone }) = self.comment() {
                let ends_item = type_depth == 0
                    && matches!(
                        self.peek(),
                        Some(Tok::Comma | Tok::RParen | Tok::RBracket | Tok::RBrace)
                    );
                let before = items.last_mut().filter(|last| last.beside.is_none());
                if !item.nodes.is_empty() {
                    if !alone && ends_item && item.beside.is_none() {
                        item.beside = Some(text);
                    } else {
                        item.nodes.push(Node::Comment { text, alone });
                    }
                } else if let Some(last) = before
                    && !alone
                    && item.above.is_empty()
                {
                    last.beside = Some(text);
                } else {
                    item.above.push(text);
                }
                continue;
            }
            let piece = self.next().expect("the source parses");
            match piece.tok.expect("comments are read above") {
                Tok::RParen | Tok::RBracket | Tok::RBrace => break,
                Tok::Comma if type_depth == 0 => {
                    let after = below(&mut item.nodes);
                    items.push(std::mem::take(&mut item));
                    item.above = after;
                }
                tok @ (Tok::LParen | Tok::LBracket) => {
                    let brackets = self.brackets(&item.nodes, &tok);
                    item.nodes.push(Node::Brackets(brackets));
                }
                tok => {
                    match tok {
                        Tok::TypeOpen => type_depth += 1,
                        Tok::TypeClose => type_depth -= 1,
                        _ => {}
                    }
                    item.nodes.push(Node::Tok(tok, piece.text));
                }
            }
        }
        let mut end = below(&mut item.nodes);
        if item.nodes.is_empty() {
            end = item.above;
        } else {
            items.push(item);
        }
        Brackets {
            open,
            // A match pattern binds one name and takes no trailing comma.
            list: list && self.peek() != Some(&Tok::FatArrow),
            items,
            end,
        }
    }
}

/// Takes the comments that stand after everything else.
fn below(nodes: &mut Vec<Node>) -> Vec<String> {
    let mut below = Vec::new();
    while let Some(Node::Comment { .. }) = nodes.last() {
        if let Some(Node::Comment { text, .. }) = nodes.pop() {
            below.insert(0, text);
        }
    }
    below
}

fn new_line(indent: usize, out: &mut String) {
    out.push('\n');
    out.extend(std::iter::repeat_n(' ', indent));
}

fn print_line(line: &Line, indent: usize, out: &mut String) {
    out.extend(std::iter::repeat_n(' ', indent));
    let mut rest = &line.nodes[..];
    let mut column = indent;
    while let Some(at) = rest.iter().position(|node| matches!(node, Node::Block(_))) {
        let Node::Block(block) = &rest[at] else {
            unreachable!("found by the line above");
        };
        // Twice the indentation keeps a long condition apart from the block.
        let place = Place {
            column,
            indent,
            hanging: indent + 2 * INDENT,
            after: " {".len(),
        };
        out.push_str(&lay_out(&rest[..at], place));
        out.push_str(" {");
        print_block(block, indent, out);
        out.push('}');
        rest = &rest[at + 1..];
        if !rest.is_empty() {
            out.push(' ');
        }
        column = indent + "} ".len();
    }
    let place = Place {
        column,
        indent,
        hanging: indent + INDENT,
        after: 0,
    };
    out.push_str(&lay_out(rest, place));
    out.push('\n');
}

fn print_block(block: &Block, indent: usize, out: &mut String) {
    if let Some(comment) = &block.beside {
        out.push(' ');
        out.push_str(comment);
    } else if block.lines.is_empty() {
        return;
    }
    out.push('\n');
    for (index, line) in block.lines.iter().enumerate() {
        if index > 0 && line.blank_above {
            out.push('\n');
        }
        print_line(line, indent + INDENT, out);
    }
    out.extend(std::iter::repeat_n(' ', indent));
}

/// Where a part of a line goes.
#[derive(Clone, Copy)]
struct Place {
    /// Where its first character goes.
    column: usize,
    /// The indentation of the line it starts on.
    indent: usize,
    /// The indentation of further lines that no brackets hold.
    hanging: usize,
    /// Columns needed for what follows it on its last line.
    after: usize,
}

impl Place {
    /// A line of its own, further in.
    fn below(self, indent: usize) -> Self {
        Place {
            column: indent,
            indent,
            hanging: indent + INDENT,
            after: self.after,
        }
    }
}

fn lay_out(nodes: &[Node], place: Place) -> String {
    if let Some(at) = nodes
        .iter()
        .position(|node| matches!(node, Node::Comment { .. }))
    {
        let Node::Comment { text, alone } = &nodes[at] else {
            unreachable!("found by the line above");
        };
        let mut out = lay_out(&nodes[..at], place);
        if *alone && at > 0 {
            new_line(place.hanging, &mut out);
        } else if at > 0 {
            out.push(' ');
        }
        out.push_str(text);
        if at + 1 < nodes.len() {
            new_line(place.hanging, &mut out);
            let place = Place {
                hanging: place.hanging,
                ..place.below(place.hanging)
            };
            out.push_str(&lay_out(&nodes[at + 1..], place));
        }
        return out;
    }
    if let Some(line) = one_line(nodes)
        && place.column + line.chars().count() + place.after <= WIDTH
    {
        return line;
    }
    if let Some(loosest) = operators(nodes).map(|(_, strength)| strength).min() {
        let ends = operators(nodes).filter(|(_, strength)| *strength == loosest);
        let mut out = String::new();
        let (mut from, mut place) = (0, place);
        for end in ends.map(|(at, _)| at + 1).chain([nodes.len()]) {
            if from > 0 {
                new_line(place.hanging, &mut out);
                place = Place {
                    hanging: place.hanging,
                    ..place.below(place.hanging)
                };
            }
            out.push_str(&lay_out(&nodes[from..end], place));
            from = end;
        }
        return out;
    }
    // A line isn't broken inside `Some(x)` where that names a payload.
    let breakable = |at: usize| match &nodes[at] {
        Node::Brackets(b) if !b.items.is_empty() => {
            let named = at > 0 && matches!(nodes[at - 1], Node::Tok(Tok::Ident(_), _));
            b.open != '(' || b.list || !named
        }
        _ => false,
    };
    let mut broken = Vec::new();
    let (mut from, mut column) = (0, place.column);
    while from < nodes.len() {
        let mut last = None;
        let mut by_comment = None;
        for at in from..nodes.len() {
            column += usize::from(space_before(nodes, at));
            if breakable(at) && (column < WIDTH || last.is_none()) {
                last = Some(at);
            }
            let Some(text) = one_line(&nodes[at..=at]) else {
                by_comment = Some(at);
                break;
            };
            column += text.chars().count();
        }
        // The line ends with an opening bracket, or with what comes after the nodes.
        column += by_comment.map_or(place.after, |_| 1);
        let end = if column > WIDTH { last } else { None };
        let Some(at) = end.or(by_comment) else {
            break;
        };
        broken.push(at);
        (from, column) = (at + 1, place.indent + 1);
    }
    let mut out = String::new();
    for (at, node) in nodes.iter().enumerate() {
        if space_before(nodes, at) {
            out.push(' ');
        }
        match node {
            Node::Brackets(brackets) if broken.contains(&at) => {
                break_open(brackets, place.indent, &mut out);
            }
            node => out
                .push_str(&one_line(std::slice::from_ref(node)).expect("nothing in it must break")),
        }
    }
    out
}

/// Prints brackets with one item per line.
fn break_open(brackets: &Brackets, indent: usize, out: &mut String) {
    let inner = indent + INDENT;
    out.push(brackets.open);
    for (at, item) in brackets.items.iter().enumerate() {
        // Services and a value in parentheses have no comma after the last one.
        let comma = brackets.list || at + 1 < brackets.items.len();
        for comment in &item.above {
            new_line(inner, out);
            out.push_str(comment);
        }
        new_line(inner, out);
        let place = Place {
            column: inner,
            indent: inner,
            hanging: inner + INDENT,
            after: usize::from(comma),
        };
        out.push_str(&lay_out(&item.nodes, place));
        if comma {
            out.push(',');
        }
        if let Some(comment) = &item.beside {
            out.push(' ');
            out.push_str(comment);
        }
    }
    for comment in &brackets.end {
        new_line(inner, out);
        out.push_str(comment);
    }
    new_line(indent, out);
    out.push(close(brackets.open));
}

/// The nodes without any break, or `None` when a comment forces one.
fn one_line(nodes: &[Node]) -> Option<String> {
    let mut out = String::new();
    for (at, node) in nodes.iter().enumerate() {
        if space_before(nodes, at) {
            out.push(' ');
        }
        match node {
            Node::Tok(_, text) => out.push_str(text),
            Node::Brackets(brackets) => out.push_str(&flat(brackets)?),
            Node::Comment { .. } | Node::Block(_) => return None,
        }
    }
    Some(out)
}

fn flat(brackets: &Brackets) -> Option<String> {
    let quiet = |item: &Item| item.above.is_empty() && item.beside.is_none();
    if !brackets.end.is_empty() || !brackets.items.iter().all(quiet) {
        return None;
    }
    let items: Option<Vec<_>> = brackets
        .items
        .iter()
        .map(|item| one_line(&item.nodes))
        .collect();
    let items = items?.join(", ");
    Some(format!("{}{items}{}", brackets.open, close(brackets.open)))
}

fn close(open: char) -> char {
    match open {
        '(' => ')',
        '[' => ']',
        _ => '}',
    }
}

/// Whether a `{` after these nodes lists services and starts no block.
fn names_services(nodes: &[Node]) -> bool {
    let mut words = nodes
        .iter()
        .filter(|node| !matches!(node, Node::Comment { .. }));
    let Some(Node::Tok(Tok::Ident(word), _)) = words.next_back() else {
        return false;
    };
    let tok = |node: &Node, tok: &Tok| matches!(node, Node::Tok(found, _) if found == tok);
    let before = words.clone().next_back();
    match word.as_str() {
        // After these it is the name of a type.
        "needs" => {
            words.take(2).any(|node| tok(node, &Tok::Fn))
                && !before.is_some_and(|node| tok(node, &Tok::Arrow) || tok(node, &Tok::ColonColon))
        }
        // It starts a statement, which can be the whole arm of a match.
        "provide" => before.is_none_or(|node| tok(node, &Tok::FatArrow)),
        _ => false,
    }
}

fn space_before(nodes: &[Node], at: usize) -> bool {
    let Some(before) = at.checked_sub(1).map(|before| &nodes[before]) else {
        return false;
    };
    match (before, &nodes[at]) {
        // `by: .age`, unlike the dot of `person.age`.
        (Node::Tok(Tok::Colon | Tok::Comma, _), Node::Tok(Tok::Dot, _)) => true,
        (
            _,
            Node::Tok(
                Tok::Comma | Tok::Colon | Tok::ColonColon | Tok::Hash | Tok::Dot | Tok::DotDot,
                _,
            ),
        ) => false,
        (Node::Tok(Tok::ColonColon | Tok::Hash | Tok::Dot | Tok::DotDot | Tok::Amp, _), _) => false,
        (Node::Tok(Tok::Minus, _), _) => at >= 2 && ends_operand(&nodes[at - 2]),
        (_, Node::Tok(Tok::TypeOpen | Tok::TypeClose, _)) | (Node::Tok(Tok::TypeOpen, _), _) => {
            false
        }
        (_, Node::Brackets(brackets)) if brackets.open == '[' => brackets.list,
        (_, Node::Brackets(brackets)) if brackets.open == '{' => true,
        (_, Node::Brackets(_)) => !matches!(before, Node::Tok(Tok::Ident(_), _)),
        _ => true,
    }
}

fn ends_operand(node: &Node) -> bool {
    match node {
        Node::Tok(tok, _) => lexer::ends_operand(tok),
        Node::Brackets(_) => true,
        Node::Comment { .. } | Node::Block(_) => false,
    }
}

/// The binary operators outside brackets that something follows, and how tightly
/// each binds.
fn operators(nodes: &[Node]) -> impl Iterator<Item = (usize, u8)> {
    let inner = nodes.iter().enumerate().take(nodes.len().saturating_sub(1));
    inner.filter_map(|(at, node)| {
        let Node::Tok(tok, _) = node else {
            return None;
        };
        let strength = match tok {
            Tok::Fallback => 0,
            Tok::Or => 1,
            Tok::And => 2,
            Tok::EqEq | Tok::NotEq | Tok::Lt | Tok::Le | Tok::Gt | Tok::Ge => 3,
            Tok::Plus => 4,
            Tok::Minus if at > 0 && ends_operand(&nodes[at - 1]) => 4,
            Tok::Star | Tok::Slash | Tok::Percent => 5,
            _ => return None,
        };
        Some((at, strength))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLES: [&str; 5] = [
        include_str!("../tests/fmt/after.sg"),
        include_str!("../../examples/bayer/main.sg"),
        include_str!("../../examples/bayer/pattern.sg"),
        include_str!("../../examples/pixel/color.sg"),
        include_str!("../../tests/run/struct.sg"),
    ];

    /// Writes the same program with other spacing and line breaks. Changes a
    /// line break only where the language and the comments allow it.
    fn scramble(source: &str, random: &mut impl FnMut(usize) -> usize) -> String {
        let mut out = String::new();
        let mut depth = 0;
        let mut last: Option<Piece> = None;
        for piece in lexer::pieces(source) {
            if piece.tok == Some(Tok::Eof) {
                break;
            }
            if let Some(last) = &last {
                let lines = piece.line - last.line;
                let comment = |piece: &Piece| matches!(piece.tok, None | Some(Tok::Doc(_)));
                let ends = depth == 0 && last.tok.as_ref().is_some_and(lexer::ends_statement);
                let closes = piece.tok == Some(Tok::RBrace);
                let fixed = comment(last) || comment(&piece) || (ends && !(closes && lines == 0));
                match (fixed, lines) {
                    (true, 0) => out.push_str([" ", "\t", "   "][random(3)]),
                    (true, 1) => out.push_str(["\n", "\r\n  ", "  \n\t"][random(3)]),
                    (true, _) => out.push_str(["\n\n", "\n  \n\n\n "][random(2)]),
                    (false, _) => out.push_str([" ", "  ", "\n", "\n\n   "][random(4)]),
                }
            }
            match piece.tok {
                Some(Tok::LParen) => depth += 1,
                Some(Tok::RParen) => depth -= 1,
                _ => {}
            }
            out.push_str(&piece.text);
            last = Some(piece);
        }
        out
    }

    #[test]
    fn any_layout_of_a_program_formats_to_the_same_text() {
        let mut seed: u32 = 20261229;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) as usize % below
        };
        for sample in SAMPLES {
            let formatted = format(sample).unwrap();
            assert_eq!(format(&formatted).unwrap(), formatted, "formatting twice");
            for _ in 0..400 {
                let scrambled = scramble(&formatted, &mut random);
                assert!(
                    crate::parser::parse(lexer::lex(&scrambled)).is_ok(),
                    "{scrambled}"
                );
                assert_eq!(
                    format(&scrambled).as_ref(),
                    Some(&formatted),
                    "from:\n{scrambled}"
                );
            }
        }
    }

    #[test]
    fn a_comment_before_a_block_moves_inside_it() {
        let source =
            "fn f() {\n    if a {\n    } else // one\n    // two\n    { // three\n    }\n}\n";
        let expected = "fn f() {\n    if a {} else {\n        // one\n        // two\n        // three\n    }\n}\n";
        assert_eq!(format(source).as_deref(), Some(expected));
        let source = "fn f() {\n    if a {\n    } else // one\n    {\n    }\n}\n";
        let expected = "fn f() {\n    if a {} else { // one\n    }\n}\n";
        assert_eq!(format(source).as_deref(), Some(expected));
    }

    #[test]
    fn a_comment_between_a_name_and_its_arguments_keeps_the_commas() {
        let source = "fn f() {\n    g(h // why\n    (1, // one\n    2))\n}\n";
        let formatted = format(source).unwrap();
        assert_eq!(format(&formatted).unwrap(), formatted);
    }

    #[test]
    fn comments_stay_with_each_result_type_in_a_parameter() {
        let source = "fn f(r: Result<Int // the value\n, String // why\n>, n: Int) {}\n";
        let formatted = format(source).unwrap();
        assert!(formatted.contains("Result<Int // the value\n        , String // why\n        >,"));
        assert_eq!(format(&formatted).unwrap(), formatted);
    }

    #[test]
    fn long_lines_break_so_that_every_part_fits() {
        let source = format!(
            "fn f() {{ let x = g({0}, {0}, h({0} + {0} * {0} - {0}, {0}), -({0} and not {0})) }}",
            "a_long_variable_name"
        );
        let formatted = format(&source).unwrap();
        let widest = formatted.lines().map(|line| line.chars().count()).max();
        assert!(widest <= Some(WIDTH), "{formatted}");
        assert_eq!(format(&formatted).unwrap(), formatted);
    }

    #[test]
    fn the_brackets_that_break_open_within_the_width() {
        let long = "\"a text of thirty characters or so\"";
        let source = format!(
            "fn f() {{ let x = try g({long}, [{long}, {long}]) else Err(\"cannot g\")\n\
             let y = try g({long}, [{long}, {long}]) else Err({long} + {long} + {long}) }}"
        );
        let expected = format!(
            "fn f() {{\n    let x = try g(\n        {long},\n        [{long}, {long}],\n    ) else Err(\"cannot g\")\n    \
             let y = try g(\n        {long},\n        [{long}, {long}],\n    ) else Err(\n        {long} +\n            {long} +\n            {long},\n    )\n}}\n"
        );
        assert_eq!(format(&source).as_deref(), Some(expected.as_str()));
        assert_eq!(format(&expected).as_deref(), Some(expected.as_str()));
        // What follows a call that a comment breaks has to fit as well.
        let source =
            format!("fn f() {{ let x = try g(1, // why\n2) else Err({long} + {long} + {long}) }}");
        let expected = format!(
            "fn f() {{\n    let x = try g(\n        1, // why\n        2,\n    ) else Err(\n        \
             {long} +\n            {long} +\n            {long},\n    )\n}}\n"
        );
        assert_eq!(format(&source).as_deref(), Some(expected.as_str()));
    }

    #[test]
    fn a_long_list_of_services_keeps_its_commas() {
        let result = "Result<Array<LoadedDocumentCollection>, LoadDocumentError>";
        let source = format!(
            "fn f(path: String, // source\n) -> {result} needs {{FileRead, FileWrite, Programs, Log}} {{ return g() }}"
        );
        let expected = format!(
            "fn f(\n    path: String, // source\n) -> {result} needs {{\n    \
             FileRead,\n    FileWrite,\n    Programs,\n    Log\n}} {{\n    return g()\n}}\n"
        );
        assert_eq!(format(&source).as_deref(), Some(expected.as_str()));
        assert_eq!(format(&expected).as_deref(), Some(expected.as_str()));
        let long: Vec<_> = (0..5).map(|i| format!("aLongParameter{i}: Int")).collect();
        let source = format!(
            "fn f({}) needs {{FileRead, FileWrite}} {{ return }}",
            long.join(", ")
        );
        let expected = format!(
            "fn f(\n    {},\n) needs {{FileRead, FileWrite}} {{\n    return\n}}\n",
            long.join(",\n    ")
        );
        assert_eq!(format(&source).as_deref(), Some(expected.as_str()));
        // A comment stays beside the last service, which has no comma after it.
        let source = "fn f() needs {FileRead, FileWrite, // writes\n} { return }";
        let expected =
            "fn f() needs {\n    FileRead,\n    FileWrite // writes\n} {\n    return\n}\n";
        assert_eq!(format(source).as_deref(), Some(expected));
        assert_eq!(format(expected).as_deref(), Some(expected));
    }

    #[test]
    fn short_braces_stay_on_the_line_and_types_may_have_their_names() {
        let source = "import std::input
struct needs { x: Int }
fn a() -> needs { return needs(x: 1) }
export fn b() -> Option<String> needs {
  Input,
} { return input#line() }
fn main() { let provide = 1
if provide == 1 { print(provide) } }
test \"t\" { match b() { Some(n) => provide {Input = n} { expect(b(), None) }
None => {} } }
";
        let laid_out = "import std::input

struct needs {
    x: Int
}

fn a() -> needs {
    return needs(x: 1)
}

export fn b() -> Option<String> needs {Input} {
    return input#line()
}

fn main() {
    let provide = 1
    if provide == 1 {
        print(provide)
    }
}

test \"t\" {
    match b() {
        Some(n) => provide {Input = n} {
            expect(b(), None)
        }
        None => {}
    }
}
";
        assert_eq!(format(source).as_deref(), Some(laid_out));
        assert_eq!(format(laid_out).as_deref(), Some(laid_out));
    }
}
