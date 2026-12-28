//! Server-sent events, as both services stream their answers.

/// More than any event of an answer; a server that sends more is not one.
const LONGEST: usize = 8 * 1024 * 1024;

/// Puts events together from pieces that arrive cut anywhere, even inside a
/// letter.
#[derive(Default)]
pub struct Events {
    /// The line still arriving.
    line: Vec<u8>,
    data: String,
    /// The last piece ended in `\r`: a `\n` next belongs to it.
    after_return: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TooLong;

impl Events {
    /// Takes a piece and gives the data of each event it completes. The
    /// events' names are not needed: both services repeat them in the data.
    pub fn push(&mut self, piece: &[u8]) -> Result<Vec<String>, TooLong> {
        let mut events = Vec::new();
        for &byte in piece {
            let pair = std::mem::take(&mut self.after_return);
            match byte {
                b'\n' if pair => {}
                b'\n' | b'\r' => {
                    self.after_return = byte == b'\r';
                    self.end_line(&mut events);
                }
                _ => self.line.push(byte),
            }
            if self.line.len() + self.data.len() > LONGEST {
                return Err(TooLong);
            }
        }
        Ok(events)
    }

    fn end_line(&mut self, events: &mut Vec<String>) {
        let line = String::from_utf8_lossy(&self.line).into_owned();
        self.line.clear();
        if line.is_empty() {
            if !self.data.is_empty() {
                events.push(std::mem::take(&mut self.data));
            }
        } else if let Some(data) = line.strip_prefix("data:") {
            if !self.data.is_empty() {
                self.data.push('\n');
            }
            self.data.push_str(data.strip_prefix(' ').unwrap_or(data));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_survive_any_cut() {
        let text =
            "event: a\r\ndata: {\"t\":\"o‘zbek 🦀\"}\r\n\r\n: ping\n\ndata: one\ndata:two\n\n";
        let whole = vec!["{\"t\":\"o‘zbek 🦀\"}".to_owned(), "one\ntwo".to_owned()];
        for size in 1..text.len() {
            let mut events = Events::default();
            let mut got = Vec::new();
            for piece in text.as_bytes().chunks(size) {
                got.extend(events.push(piece).unwrap());
            }
            assert_eq!(got, whole, "pieces of {size}");
        }
    }

    #[test]
    fn an_endless_line_is_given_up() {
        let mut events = Events::default();
        let piece = vec![b'x'; LONGEST / 2 + 1];
        assert!(events.push(&piece).is_ok());
        assert_eq!(events.push(&piece), Err(TooLong));
    }
}
