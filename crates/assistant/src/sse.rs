//! Server-sent events (`text/event-stream`) parser: CRLF / LF / CR line ends, multi-line `data`,
//! comments, events split across any number of reads.

/// One dispatched event: its `event:` name (empty when absent) and its `data:` lines joined by
/// `\n`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SseEvent {
    pub event: String,
    pub data: String,
}

/// Incremental parser: [`SseParser::feed`] the bytes as they arrive.
#[derive(Debug, Default)]
pub struct SseParser {
    buffer: Vec<u8>,
    event: String,
    data: String,
    has_data: bool,
}

impl SseParser {
    pub fn new() -> Self {
        SseParser::default()
    }

    /// Adds `bytes` and returns the events they complete.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<SseEvent> {
        self.buffer.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut start = 0;
        while let Some((end, skip)) = next_line_end(&self.buffer[start..]) {
            let line = String::from_utf8_lossy(&self.buffer[start..start + end]).into_owned();
            start += end + skip;
            self.line(&line, &mut out);
        }
        self.buffer.drain(..start);
        out
    }

    fn line(&mut self, line: &str, out: &mut Vec<SseEvent>) {
        if line.is_empty() {
            if self.has_data || !self.event.is_empty() {
                out.push(SseEvent { event: std::mem::take(&mut self.event), data: std::mem::take(&mut self.data) });
            }
            self.event.clear();
            self.data.clear();
            self.has_data = false;
            return;
        }
        if line.starts_with(':') {
            return; // comment
        }
        let (field, value) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "event" => self.event = value.to_owned(),
            "data" => {
                if self.has_data {
                    self.data.push('\n');
                }
                self.data.push_str(value);
                self.has_data = true;
            }
            _ => {} // id, retry and unknown fields
        }
    }
}

/// The length of the first complete line of `buf` and the length of its line end, or `None` when
/// no complete line is buffered yet (a trailing CR waits for the next byte: it may be a CRLF).
fn next_line_end(buf: &[u8]) -> Option<(usize, usize)> {
    let at = buf.iter().position(|&b| b == b'\n' || b == b'\r')?;
    if buf[at] == b'\n' {
        return Some((at, 1));
    }
    match buf.get(at + 1) {
        None => None,
        Some(b'\n') => Some((at, 2)),
        Some(_) => Some((at, 1)),
    }
}
