
pub const PASTE_MAX_LINES: usize = 10;

pub const PASTE_MAX_CHARS: usize = 1000;

pub const MIME_PRIORITY: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/gif",
    "text/html",
    "text/plain",
];

pub fn enable() -> String {
    "\x1b[?5522h".to_string()
}

pub fn disable() -> String {
    "\x1b[?5522l".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasteError {
    NotPaste,
    Malformed(&'static str),
    Base64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transition {
    Ignored,
    Offered {
        password: Vec<u8>,
        mimes: Vec<String>,
    },
    Chunk {
        mime: String,
        bytes: Vec<u8>,
    },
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasteController {
    state: State,
}

impl PasteController {
    pub fn new() -> Self {
        PasteController { state: State::Idle }
    }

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

pub fn choose_mime(offered: &[String]) -> Option<String> {
    MIME_PRIORITY
        .iter()
        .find(|preferred| offered.iter().any(|m| m == *preferred))
        .map(|m| m.to_string())
}

pub fn should_collapse_text(text: &str) -> bool {
    text.split('\n').count() > PASTE_MAX_LINES || text.chars().count() > PASTE_MAX_CHARS
}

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
        b"VP8X" if b.len() >= 30 => {
            let width = u32::from_le_bytes([b[24], b[25], b[26], 0]) + 1;
            let height = u32::from_le_bytes([b[27], b[28], b[29], 0]) + 1;
            Some((width, height))
        }
        b"VP8 " if b.len() >= 30 => {
            if b[23..26] != [0x9d, 0x01, 0x2a] {
                return None;
            }
            let width = u16::from_le_bytes([b[26], b[27]]) & 0x3fff;
            let height = u16::from_le_bytes([b[28], b[29]]) & 0x3fff;
            Some((width.into(), height.into()))
        }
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

fn listing_lines(data: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(data)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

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
