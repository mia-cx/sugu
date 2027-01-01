//! The text of one field: parts, escapes and folded lines.

const WIDTH: usize = 30;

/// What a character stands for when it follows a backslash.
fn meaning(code: char) -> Option<char> {
    match code {
        '\\' | ';' => Some(code),
        'n' => Some('\n'),
        _ => None,
    }
}

/// Split at the bare semicolons and resolve the escapes.
pub fn split_parts(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut part = String::new();
    let mut chars = text.chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            ';' => parts.push(std::mem::take(&mut part)),
            '\\' => match chars.peek().copied().and_then(meaning) {
                Some(meant) => {
                    chars.next();
                    part.push(meant);
                }
                None => part.push(char),
            },
            _ => part.push(char),
        }
    }
    parts.push(part);
    parts
}

pub fn join_parts(parts: &[String]) -> String {
    let escaped: Vec<String> = parts
        .iter()
        .map(|part| {
            part.replace('\\', r"\\")
                .replace(';', r"\;")
                .replace('\n', r"\n")
        })
        .collect();
    escaped.join(";")
}

/// Break a field into lines. All but the first begin with a space.
pub fn fold(text: &str) -> Vec<String> {
    let (first, mut rest) = text.split_at(text.len().min(WIDTH));
    let mut lines = vec![first.to_owned()];
    while !rest.is_empty() {
        let (line, after) = rest.split_at(rest.len().min(WIDTH - 1));
        lines.push(format!(" {line}"));
        rest = after;
    }
    lines
}
