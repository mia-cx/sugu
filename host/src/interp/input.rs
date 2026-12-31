//! Text from the outside, such as the standard input. The same rules as `line.c`.
use std::io::{self, Read};

const PART: usize = 1 << 16;

/// Keeps what it has read ahead between calls.
pub struct Input {
    source: Box<dyn Read>,
    part: Vec<u8>,
    at: usize,
    ended: bool,
}

pub enum ReadError {
    Failed,
    /// What was printed before couldn't be written, so nothing was read.
    Unwritten(io::Error),
    TooLong,
}

impl Input {
    pub fn new(source: impl Read + 'static) -> Self {
        Self {
            source: Box::new(source),
            part: Vec::new(),
            at: 0,
            ended: false,
        }
    }

    /// Read one line without its end, or all remaining text with line ends intact.
    /// Both give `None` at EOF. `wait` runs before the source may block.
    pub fn read(
        &mut self,
        all: bool,
        most: usize,
        mut wait: impl FnMut() -> io::Result<()>,
    ) -> Result<Option<String>, ReadError> {
        let mut line = Vec::new();
        loop {
            if self.at == self.part.len() {
                if !self.ended {
                    wait().map_err(ReadError::Unwritten)?;
                    self.fill().map_err(|_| ReadError::Failed)?;
                }
                if self.ended {
                    // The last line counts without an end, but not an empty one.
                    return Ok((!line.is_empty()).then(|| text(line)));
                }
            }
            let rest = &self.part[self.at..];
            let end = if all {
                None
            } else {
                rest.iter().position(|byte| *byte == b'\n')
            };
            let size = end.unwrap_or(rest.len());
            // A carriage return at the end may still belong to the line end.
            let last = rest[..size].last().or(line.last());
            if line.len() + size > most + usize::from(!all && last == Some(&b'\r')) {
                return Err(ReadError::TooLong);
            }
            line.extend_from_slice(&rest[..size]);
            self.at += size + usize::from(end.is_some());
            if end.is_some() {
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Ok(Some(text(line)));
            }
        }
    }

    fn fill(&mut self) -> io::Result<()> {
        self.part.resize(PART, 0);
        let got = loop {
            match self.source.read(&mut self.part) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                got => break got,
            }
        };
        self.part.truncate(*got.as_ref().unwrap_or(&0));
        self.at = 0;
        self.ended = got? == 0;
        Ok(())
    }
}

/// Bytes that aren't UTF-8 become U+FFFD, one for each longest invalid part.
pub fn text(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
    }
}

/// Text that a test gives as its input.
pub(super) struct Provided {
    pub text: super::Text,
    pub at: usize,
}

impl Provided {
    pub fn read(&mut self, all: bool) -> Option<String> {
        let rest = &self.text[self.at..];
        if rest.is_empty() {
            return None;
        }
        if all {
            self.at = self.text.len();
            return Some(rest.into());
        }
        let end = rest.find('\n');
        let line = &rest[..end.unwrap_or(rest.len())];
        self.at += line.len() + usize::from(end.is_some());
        // Only a line end takes a carriage return with it.
        let line = match end {
            Some(_) => line.strip_suffix('\r').unwrap_or(line),
            None => line,
        };
        Some(line.into())
    }
}
