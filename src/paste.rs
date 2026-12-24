//! OSC 5522 enhanced paste: the three-packet paste event, the read request,
//! mime priority, image dimension probes and paste-collapse thresholds.
//!
//! Tern delivers each paste as `Input::Clipboard(Vec<u8>)` holding the raw
//! OSC 5522 body: the bytes after `5522;`, before the terminator. Every field
//! value on that wire is base64; this module is the single place that decodes
//! on the way in and encodes on the way out ([`b64_decode`]/[`b64_encode`]),
//! so the rest of the app only ever sees plain bytes and text.

/// Lines above which a pasted text collapses into a chip instead of being
/// typed into the field.
pub const PASTE_MAX_LINES: usize = 10;

/// Characters above which a pasted text collapses into a chip.
pub const PASTE_MAX_CHARS: usize = 1000;

/// omp's paste-read order: images first, richest text last.
pub const MIME_PRIORITY: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/gif",
    "text/html",
    "text/plain",
];

/// `CSI ? 5522 h`: turn enhanced paste on while the composer is focused.
pub fn enable() -> String {
    "\x1b[?5522h".to_string()
}

/// `CSI ? 5522 l`: turn enhanced paste off.
pub fn disable() -> String {
    "\x1b[?5522l".to_string()
}

/// Everything that can go wrong handling a paste packet. `NotPaste` marks a
/// well-formed OSC 5522 body that is not a read event (e.g. `type=write`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasteError {
    NotPaste,
    Malformed(&'static str),
    Base64,
}

/// One step of the paste state machine, reported by [`PasteController::feed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transition {
    /// The packet does not apply in the current state.
    Ignored,
    /// The clipboard listing finished: what it offers and the one-time
    /// password a read request must carry.
    Offered {
        password: Vec<u8>,
        mimes: Vec<String>,
    },
    /// A decoded chunk of the chosen read is available.
    Chunk {
        mime: String,
        bytes: Vec<u8>,
    },
    /// The chosen read finished; `bytes` is the reassembled payload. An empty
    /// `bytes` (and empty `mime`) is the terminal reporting an empty read.
    Done {
        mime: String,
        bytes: Vec<u8>,
    },
    Failed(PasteError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Idle,
    AwaitingChoice {
        password: Vec<u8>,
        offered: Vec<String>,
    },
    Reading {
        password: Vec<u8>,
        mime: Option<String>,
        chunks: Vec<Vec<u8>>,
    },
    Done,
}

/// Parses the OSC 5522 paste event stream.
///
/// Invariant: a `DONE` packet ends only the session whose one-time password
/// it carries, so a stale `DONE` from a previous paste event is ignored
/// rather than mistaken for the current read finishing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasteController {
    state: State,
}

impl PasteController {
    pub fn new() -> Self {
        PasteController { state: State::Idle }
    }

    /// Feed one raw OSC 5522 body (after `5522;`, before the terminator).
    pub fn feed(&mut self, bytes: &[u8]) -> Transition {
        match parse_packet(bytes) {
            Err(PasteError::NotPaste) => Transition::Ignored,
            Err(e) => Transition::Failed(e),
            Ok(packet) => self.handle(packet),
        }
    }

    fn handle(&mut self, packet: Packet) -> Transition {
        let state = std::mem::replace(&mut self.state, State::Idle);
        match (state, packet) {
            // A new OK starts a listing wherever we were: an unfinished read
            // from the previous paste event is superseded.
            (State::Idle, Packet::Ok { password })
            | (State::Done, Packet::Ok { password })
            | (State::AwaitingChoice { .. }, Packet::Ok { password })
            | (State::Reading { .. }, Packet::Ok { password }) => {
                self.state = State::AwaitingChoice {
                    password,
                    offered: Vec::new(),
                };
                Transition::Ignored
            }

            // The listing: collect offered mimes. Kitty answers the listing
            // as a single DATA with `mime="."` and the type list in the
            // payload; other terminals send one DATA per type.
            (
                State::AwaitingChoice {
                    password,
                    mut offered,
                },
                Packet::Data { mime, data },
            ) => {
                if mime == "." {
                    offered = listing_lines(&data);
                } else {
                    offered.push(mime);
                }
                self.state = State::AwaitingChoice { password, offered };
                Transition::Ignored
            }
            (state @ State::Idle, Packet::Data { .. })
            | (state @ State::Done, Packet::Data { .. }) => {
                self.state = state;
                Transition::Ignored
            }
            (
                State::Reading {
                    password,
                    mut mime,
                    mut chunks,
                },
                Packet::Data {
                    mime: read_mime,
                    data,
                },
            ) => {
                chunks.push(data.clone());
                mime.get_or_insert_with(|| read_mime.clone());
                self.state = State::Reading {
                    password,
                    mime,
                    chunks,
                };
                Transition::Chunk {
                    mime: read_mime,
                    bytes: data,
                }
            }

            // DONE carries the session password; a mismatch is a stale
            // packet from an earlier paste event.
            (State::AwaitingChoice { password, offered }, Packet::Done { password: done_pw })
                if done_pw == password =>
            {
                self.state = State::Reading {
                    password: password.clone(),
                    mime: None,
                    chunks: Vec::new(),
                };
                Transition::Offered {
                    password,
                    mimes: offered,
                }
            }
            (
                State::Reading {
                    password,
                    mime,
                    chunks,
                },
                Packet::Done { password: done_pw },
            ) if done_pw == password => {
                let bytes = chunks.concat();
                self.state = State::Done;
                Transition::Done {
                    mime: mime.unwrap_or_default(),
                    bytes,
                }
            }
            (state @ State::Idle, Packet::Done { .. })
            | (state @ State::Done, Packet::Done { .. })
            | (state @ State::AwaitingChoice { .. }, Packet::Done { .. })
            | (state @ State::Reading { .. }, Packet::Done { .. }) => {
                self.state = state;
                Transition::Ignored
            }
        }
    }
}

impl Default for PasteController {
    fn default() -> Self {
        Self::new()
    }
}

/// One decoded OSC 5522 read packet.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Packet {
    Ok { password: Vec<u8> },
    Data { mime: String, data: Vec<u8> },
    Done { password: Vec<u8> },
}

fn parse_packet(bytes: &[u8]) -> Result<Packet, PasteError> {
    let (header, data) = match bytes.iter().position(|&b| b == b';') {
        Some(i) => (&bytes[..i], &bytes[i + 1..]),
        None => (bytes, &[][..]),
    };
    let mut status = None;
    let mut pw = None;
    let mut mime = None;
    for field in header.split(|&b| b == b':') {
        let (key, value) = match field.iter().position(|&b| b == b'=') {
            Some(i) => (&field[..i], &field[i + 1..]),
            None => return Err(PasteError::Malformed("field without '='")),
        };
        match key {
            b"type" => {
                if value != b"read" {
                    return Err(PasteError::NotPaste);
                }
            }
            b"status" => status = Some(value),
            b"pw" => pw = Some(value),
            b"mime" => mime = Some(value),
            _ => return Err(PasteError::Malformed("unknown field")),
        }
    }
    match status.ok_or(PasteError::Malformed("missing status"))? {
        b"OK" => Ok(Packet::Ok {
            password: b64_decode(pw.ok_or(PasteError::Malformed("OK without pw"))?)?,
        }),
        b"DATA" => Ok(Packet::Data {
            mime: b64_decode(mime.ok_or(PasteError::Malformed("DATA without mime"))?).and_then(
                |raw| String::from_utf8(raw).map_err(|_| PasteError::Malformed("mime not UTF-8")),
            )?,
            data: b64_decode(data)?,
        }),
        b"DONE" => Ok(Packet::Done {
            password: b64_decode(pw.ok_or(PasteError::Malformed("DONE without pw"))?)?,
        }),
        _ => Err(PasteError::Malformed("unknown status")),
    }
}

/// The read request for one clipboard type, answered with DATA chunks and a
/// DONE. The password is the decoded one-time password from the listing;
/// it is re-encoded here, so callers never handle wire encoding.
/// An empty `name` omits the optional `:name=` field.
pub fn read_request(password: &[u8], mime: &str, name: &str) -> String {
    let mut out = String::from("\x1b]5522;type=read:pw=");
    out.push_str(&b64_encode(password));
    if !name.is_empty() {
        out.push_str(":name=");
        out.push_str(&b64_encode(name.as_bytes()));
    }
    out.push(';');
    out.push_str(&b64_encode(mime.as_bytes()));
    out.push_str("\x1b\\");
    out
}

/// omp's paste-read choice over what the clipboard offered.
pub fn choose_mime(offered: &[String]) -> Option<String> {
    MIME_PRIORITY
        .iter()
        .find(|preferred| offered.iter().any(|m| m == *preferred))
        .map(|m| m.to_string())
}

/// A pasted text collapses into a chip when it exceeds the line or
/// character budget (`PASTE_MAX_LINES` / `PASTE_MAX_CHARS`).
pub fn should_collapse_text(text: &str) -> bool {
    text.split('\n').count() > PASTE_MAX_LINES || text.chars().count() > PASTE_MAX_CHARS
}

/// Width and height of encoded image bytes, by mime type. Pure header
/// probes: PNG IHDR, GIF logical screen, JPEG SOF0/SOF2, WebP VP8/VP8L/VP8X.
pub fn decode_image_dim(bytes: &[u8], mime: &str) -> Option<(u32, u32)> {
    match mime {
        "image/png" => png_dim(bytes),
        "image/gif" => gif_dim(bytes),
        "image/jpeg" => jpeg_dim(bytes),
        "image/webp" => webp_dim(bytes),
        _ => None,
    }
}

fn png_dim(b: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    if b.len() < 24 || &b[..8] != SIG || &b[12..16] != b"IHDR" {
        return None;
    }
    Some((
        u32::from_be_bytes(b[16..20].try_into().ok()?),
        u32::from_be_bytes(b[20..24].try_into().ok()?),
    ))
}

fn gif_dim(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 10 || &b[..4] != b"GIF8" {
        return None;
    }
    Some((
        u16::from_le_bytes([b[6], b[7]]).into(),
        u16::from_le_bytes([b[8], b[9]]).into(),
    ))
}

fn jpeg_dim(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 4 || &b[..2] != b"\xff\xd8" {
        return None;
    }
    let mut i = 2;
    while i + 1 < b.len() {
        if b[i] != 0xff {
            return None;
        }
        let marker = b[i + 1];
        // Standalone markers carry no length.
        if (0xd0..=0xd9).contains(&marker) || marker == 0x01 {
            i += 2;
            continue;
        }
        if i + 4 > b.len() {
            return None;
        }
        let len = usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]]));
        let is_sof = (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc);
        if is_sof {
            if i + 9 > b.len() {
                return None;
            }
            let height = u16::from_be_bytes([b[i + 5], b[i + 6]]);
            let width = u16::from_be_bytes([b[i + 7], b[i + 8]]);
            return Some((width.into(), height.into()));
        }
        if marker == 0xda {
            // Start of scan: no SOF header exists.
            return None;
        }
        i += 2 + len;
    }
    None
}

fn webp_dim(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WEBP" {
        return None;
    }
    match &b[12..16] {
        // Extended format: 24-bit little-endian canvas size minus one.
        b"VP8X" if b.len() >= 30 => {
            let width = u32::from_le_bytes([b[24], b[25], b[26], 0]) + 1;
            let height = u32::from_le_bytes([b[27], b[28], b[29], 0]) + 1;
            Some((width, height))
        }
        // Lossy: frame tag, sync code, then 14-bit little-endian pairs.
        b"VP8 " if b.len() >= 30 => {
            if b[23..26] != [0x9d, 0x01, 0x2a] {
                return None;
            }
            let width = u16::from_le_bytes([b[26], b[27]]) & 0x3fff;
            let height = u16::from_le_bytes([b[28], b[29]]) & 0x3fff;
            Some((width.into(), height.into()))
        }
        // Lossless: signature, then 14-bit pairs minus one.
        b"VP8L" if b.len() >= 25 => {
            if b[20] != 0x2f {
                return None;
            }
            let bits = u32::from_le_bytes([b[21], b[22], b[23], b[24]]);
            let width = (bits & 0x3fff) + 1;
            let height = ((bits >> 14) & 0x3fff) + 1;
            Some((width, height))
        }
        _ => None,
    }
}

/// Kitty's `mime="."` listing payload: one type per line.
fn listing_lines(data: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(data)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding, the one wire encoding for OSC 5522 values.
pub fn b64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, &b)| acc | (u32::from(b) << (16 - 8 * i)));
        out.push(B64_ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(B64_ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[(n >> 6) as usize & 63] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[n as usize & 63] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Inverse of [`b64_encode`]; padding must terminate the input.
pub fn b64_decode(input: &[u8]) -> Result<Vec<u8>, PasteError> {
    let mut vals = Vec::with_capacity(input.len());
    let mut pad = 0;
    for &b in input {
        if b == b'=' {
            pad += 1;
        } else {
            if pad > 0 {
                return Err(PasteError::Base64);
            }
            vals.push(
                B64_ALPHABET
                    .iter()
                    .position(|&c| c == b)
                    .ok_or(PasteError::Base64)? as u32,
            );
        }
    }
    if vals.len() % 4 == 1 {
        return Err(PasteError::Base64);
    }
    let mut out = Vec::with_capacity(vals.len() / 4 * 3 + vals.len() % 4);
    for chunk in vals.chunks(4) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, &v)| acc | (v << (18 - 6 * i)));
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Ok(out)
}
