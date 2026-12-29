//! Messages between the app and the plugin helper: a 4-byte length, a tag,
//! then fields. Values are copied; nothing points into the other process.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;

use sugu::Value;

/// Largest message either side accepts.
const MAX_MESSAGE: usize = 16 << 20;

pub struct Message {
    pub tag: u8,
    bytes: Vec<u8>,
    at: usize,
}

/// The other side sent something this side does not understand.
fn malformed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "malformed message")
}

impl Message {
    pub fn new(tag: u8) -> Self {
        Message {
            tag,
            bytes: Vec::new(),
            at: 0,
        }
    }

    pub fn int(mut self, n: u64) -> Self {
        self.bytes.extend(n.to_le_bytes());
        self
    }

    pub fn text(mut self, text: &str) -> Self {
        self = self.int(text.len() as u64);
        self.bytes.extend(text.as_bytes());
        self
    }

    pub fn value(self, value: Option<&Value>) -> Self {
        match value {
            None => self.int(0),
            Some(Value::Int(n)) => self.int(1).int(*n as u32 as u64),
            Some(Value::Bool(b)) => self.int(2).int(u64::from(*b)),
            Some(Value::String(s)) => self.int(3).text(s),
        }
    }

    pub fn values(mut self, values: &[Value]) -> Self {
        self = self.int(values.len() as u64);
        for value in values {
            self = self.value(Some(value));
        }
        self
    }

    pub fn read_int(&mut self) -> io::Result<u64> {
        let end = self.at + 8;
        let bytes = self.bytes.get(self.at..end).ok_or_else(malformed)?;
        self.at = end;
        Ok(u64::from_le_bytes(bytes.try_into().expect("8 bytes")))
    }

    pub fn read_text(&mut self) -> io::Result<String> {
        let len = self.read_int()? as usize;
        let end = self.at.checked_add(len).ok_or_else(malformed)?;
        let bytes = self.bytes.get(self.at..end).ok_or_else(malformed)?;
        self.at = end;
        String::from_utf8(bytes.to_vec()).map_err(|_| malformed())
    }

    pub fn read_value(&mut self) -> io::Result<Option<Value>> {
        Ok(match self.read_int()? {
            0 => None,
            1 => Some(Value::Int(self.read_int()? as u32 as i32)),
            2 => Some(Value::Bool(self.read_int()? == 1)),
            3 => Some(Value::String(self.read_text()?)),
            _ => return Err(malformed()),
        })
    }

    pub fn read_values(&mut self) -> io::Result<Vec<Value>> {
        let count = self.read_int()?;
        (0..count)
            .map(|_| self.read_value()?.ok_or_else(malformed))
            .collect()
    }

    pub fn send(self, mut to: &UnixStream) -> io::Result<()> {
        let mut frame = ((self.bytes.len() + 1) as u32).to_le_bytes().to_vec();
        frame.push(self.tag);
        frame.extend(self.bytes);
        to.write_all(&frame)
    }

    pub fn receive(mut from: &UnixStream) -> io::Result<Self> {
        let mut len = [0; 4];
        from.read_exact(&mut len)?;
        let len = u32::from_le_bytes(len) as usize;
        if len == 0 || len > MAX_MESSAGE {
            return Err(malformed());
        }
        let mut bytes = vec![0; len];
        from.read_exact(&mut bytes)?;
        Ok(Message {
            tag: bytes.remove(0),
            bytes,
            at: 0,
        })
    }
}
