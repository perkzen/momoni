//! The few parts of IMAP that reading a label needs.
use super::{LARGEST, OFFLINE};
use crate::Result;
use std::io::{BufRead, BufReader, Read, Write};

/// Long enough for the ids of every email in a label.
const LINE: usize = 4_000_000;

/// One response. A message arrives as a literal inside its line.
pub(super) struct Line {
    pub text: String,
    pub literal: Option<Vec<u8>>,
}

pub(super) struct Session<T> {
    stream: BufReader<T>,
    count: u32,
}

impl<T: Read + Write> Session<T> {
    pub fn start(stream: T) -> Result<Self> {
        let mut session = Self {
            stream: BufReader::new(stream),
            count: 0,
        };
        let greeting = session.line()?;
        greeting
            .text
            .starts_with("* OK")
            .then_some(session)
            .ok_or(OFFLINE)
    }

    /// None when the server refuses the command.
    pub fn run(&mut self, command: &str) -> Result<Option<Vec<Line>>> {
        self.count += 1;
        let tag = format!("M{} ", self.count);
        let stream = self.stream.get_mut();
        [tag.as_str(), command, "\r\n"]
            .into_iter()
            .try_for_each(|part| stream.write_all(part.as_bytes()))
            .and_then(|()| stream.flush())
            .map_err(|_| OFFLINE)?;
        let mut lines = vec![];
        loop {
            let line = self.line()?;
            if let Some(status) = line.text.strip_prefix(&tag) {
                return match status.split(' ').next() {
                    Some("OK") => Ok(Some(lines)),
                    Some("NO") => Ok(None),
                    _ => Err(OFFLINE),
                };
            }
            lines.push(line);
        }
    }

    fn line(&mut self) -> Result<Line> {
        let mut line = Line {
            text: String::new(),
            literal: None,
        };
        loop {
            let mut part = vec![];
            (&mut self.stream)
                .take(LINE as u64)
                .read_until(b'\n', &mut part)
                .map_err(|_| OFFLINE)?;
            let part = part.strip_suffix(b"\r\n").ok_or(OFFLINE)?;
            line.text += &String::from_utf8_lossy(part);
            // `{12}` at the end announces twelve raw bytes, then the line goes on.
            let size = line
                .text
                .strip_suffix('}')
                .and_then(|t| t.rsplit_once('{')?.1.parse::<usize>().ok());
            let Some(size) = size else {
                return Ok(line);
            };
            if size > LARGEST || line.literal.is_some() {
                return Err(OFFLINE);
            }
            let mut literal = vec![0; size];
            self.stream.read_exact(&mut literal).map_err(|_| OFFLINE)?;
            line.literal = Some(literal);
            line.text.push(' ');
        }
    }
}
