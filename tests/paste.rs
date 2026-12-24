//! OSC 5522 paste: state machine, wire strings, mime priority, dimension
//! probes and collapse thresholds.

use eukhe_tern::paste::*;

const PW: &[u8] = b"s3cr3t";

fn ok_packet(pw: &[u8]) -> Vec<u8> {
    format!("type=read:status=OK:pw={}", b64_encode(pw)).into_bytes()
}

fn done_packet(pw: &[u8]) -> Vec<u8> {
    format!("type=read:status=DONE:pw={}", b64_encode(pw)).into_bytes()
}

fn data_packet(mime: &str, bytes: &[u8]) -> Vec<u8> {
    format!(
        "type=read:status=DATA:mime={};{}",
        b64_encode(mime.as_bytes()),
        b64_encode(bytes)
    )
    .into_bytes()
}

#[test]
fn ok_data_done_happy_path() {
    let mut c = PasteController::new();
    // Paste event: OK opens the listing.
    assert_eq!(c.feed(&ok_packet(PW)), Transition::Ignored);
    // One DATA per offered type during the listing.
    assert_eq!(c.feed(&data_packet("image/png", b"")), Transition::Ignored);
    // Listing DONE offers the mimes plus the one-time password.
    assert_eq!(
        c.feed(&done_packet(PW)),
        Transition::Offered {
            password: PW.to_vec(),
            mimes: vec!["image/png".to_string()]
        }
    );
    // The read reply: DATA chunks then DONE with the assembled payload.
    assert_eq!(
        c.feed(&data_packet("image/png", b"\x89PNG")),
        Transition::Chunk {
            mime: "image/png".to_string(),
            bytes: b"\x89PNG".to_vec()
        }
    );
    assert_eq!(
        c.feed(&done_packet(PW)),
        Transition::Done {
            mime: "image/png".to_string(),
            bytes: b"\x89PNG".to_vec()
        }
    );
    // After DONE the session is over; further packets are ignored.
    assert_eq!(c.feed(&data_packet("image/png", b"x")), Transition::Ignored);
}

#[test]
fn kitty_dot_listing() {
    let mut c = PasteController::new();
    assert_eq!(c.feed(&ok_packet(PW)), Transition::Ignored);
    // Kitty answers the listing as a single DATA with `mime="."` and the
    // type list in the payload.
    let listing = b"image/png\nimage/jpeg\n";
    assert_eq!(c.feed(&data_packet(".", listing)), Transition::Ignored);
    assert_eq!(
        c.feed(&done_packet(PW)),
        Transition::Offered {
            password: PW.to_vec(),
            mimes: vec!["image/png".to_string(), "image/jpeg".to_string()],
        }
    );
}

#[test]
fn chunk_reassembly() {
    let mut c = PasteController::new();
    c.feed(&ok_packet(PW));
    c.feed(&data_packet("image/gif", b""));
    c.feed(&done_packet(PW));

    // DATA chunks are 4096 bytes before encoding; the payload is whatever
    // concatenates them.
    let first = vec![0xab; 4096];
    let rest = b"tail";
    assert_eq!(
        c.feed(&data_packet("image/gif", &first)),
        Transition::Chunk {
            mime: "image/gif".to_string(),
            bytes: first.clone()
        }
    );
    assert_eq!(
        c.feed(&data_packet("image/gif", rest)),
        Transition::Chunk {
            mime: "image/gif".to_string(),
            bytes: rest.to_vec()
        }
    );
    let mut expected = first;
    expected.extend_from_slice(rest);
    assert_eq!(
        c.feed(&done_packet(PW)),
        Transition::Done {
            mime: "image/gif".to_string(),
            bytes: expected
        }
    );
}

#[test]
fn done_with_foreign_password_is_ignored() {
    let mut c = PasteController::new();
    c.feed(&ok_packet(PW));
    // A stale DONE from an earlier paste event must not end this listing.
    assert_eq!(c.feed(&done_packet(b"older")), Transition::Ignored);
    assert_eq!(
        c.feed(&done_packet(PW)),
        Transition::Offered {
            password: PW.to_vec(),
            mimes: vec![]
        }
    );
}

#[test]
fn new_ok_supersedes_unfinished_read() {
    let mut c = PasteController::new();
    c.feed(&ok_packet(PW));
    c.feed(&data_packet("text/plain", b""));
    c.feed(&done_packet(PW));
    // The read was never answered; a fresh paste event starts over its head.
    assert_eq!(c.feed(&ok_packet(b"second")), Transition::Ignored);
    c.feed(&data_packet("image/webp", b""));
    assert_eq!(
        c.feed(&done_packet(b"second")),
        Transition::Offered {
            password: b"second".to_vec(),
            mimes: vec!["image/webp".to_string()]
        }
    );
}

#[test]
fn non_read_packet_is_ignored_and_garbage_fails() {
    let mut c = PasteController::new();
    // OSC 5522 also carries copy-out packets; only read events are ours.
    assert_eq!(c.feed(b"type=write:status=wdata"), Transition::Ignored);
    assert_eq!(
        c.feed(b"type=read:status=OK:pw=!!!"),
        Transition::Failed(PasteError::Base64)
    );
    assert_eq!(
        c.feed(b"type=read:status=DATA;"),
        Transition::Failed(PasteError::Malformed("DATA without mime"))
    );
}

#[test]
fn mime_priority() {
    assert_eq!(choose_mime(&[]), None);
    assert_eq!(choose_mime(&["application/x-custom".to_string()]), None);
    // png beats everything.
    assert_eq!(
        choose_mime(&[
            "text/plain".to_string(),
            "image/gif".to_string(),
            "image/png".to_string()
        ]),
        Some("image/png".to_string())
    );
    // jpeg before webp before gif.
    assert_eq!(
        choose_mime(&[
            "image/gif".to_string(),
            "image/webp".to_string(),
            "image/jpeg".to_string()
        ]),
        Some("image/jpeg".to_string())
    );
    assert_eq!(
        choose_mime(&["image/gif".to_string(), "image/webp".to_string()]),
        Some("image/webp".to_string())
    );
    // Fallback ladder: html then plain.
    assert_eq!(
        choose_mime(&["text/plain".to_string(), "text/html".to_string()]),
        Some("text/html".to_string())
    );
    assert_eq!(
        choose_mime(&["text/plain".to_string()]),
        Some("text/plain".to_string())
    );
}

#[test]
fn png_and_gif_dimensions() {
    let mut png = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    png.extend_from_slice(&[0, 0, 0, 13]); // IHDR length (not probed).
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&800u32.to_be_bytes());
    png.extend_from_slice(&600u32.to_be_bytes());
    png.extend_from_slice(&[0; 5]); // bit depth, color type, crc.
    assert_eq!(decode_image_dim(&png, "image/png"), Some((800, 600)));

    let mut gif = b"GIF89a".to_vec();
    gif.extend_from_slice(&320u16.to_le_bytes());
    gif.extend_from_slice(&240u16.to_le_bytes());
    assert_eq!(decode_image_dim(&gif, "image/gif"), Some((320, 240)));

    // Unknown mime and truncated headers are None, not errors.
    assert_eq!(decode_image_dim(&png, "image/avif"), None);
    assert_eq!(decode_image_dim(b"GIF8", "image/gif"), None);
    assert_eq!(decode_image_dim(b"\x89PNG\r\n", "image/png"), None);
}

#[test]
fn jpeg_and_webp_dimensions() {
    // SOF2 (progressive) found after an APP0 segment.
    let mut jpg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0xaa, 0xbb];
    jpg.extend_from_slice(&[0xff, 0xc2, 0x00, 0x11, 0x08]);
    jpg.extend_from_slice(&600u16.to_be_bytes());
    jpg.extend_from_slice(&800u16.to_be_bytes());
    assert_eq!(decode_image_dim(&jpg, "image/jpeg"), Some((800, 600)));

    // Lossless WebP: 14-bit pairs minus one.
    let bits = 799u32 | (599u32 << 14);
    let mut webp = b"RIFF\x00\x00\x00\x00WEBPVP8L\x00\x00\x00\x00\x2f".to_vec();
    webp.extend_from_slice(&bits.to_le_bytes());
    assert_eq!(decode_image_dim(&webp, "image/webp"), Some((800, 600)));
}

#[test]
fn collapse_thresholds() {
    // At the limits: no collapse.
    let ten_lines = "a\n".repeat(10);
    let ten_lines = ten_lines.trim_end_matches('\n');
    assert_eq!(ten_lines.split('\n').count(), 10);
    assert!(!should_collapse_text(ten_lines));
    assert!(!should_collapse_text(&"x".repeat(1000)));

    // One past either limit: collapse.
    assert!(should_collapse_text(&"a\n".repeat(11)));
    assert!(should_collapse_text(&"x".repeat(1001)));
}

#[test]
fn wire_strings() {
    assert_eq!(enable(), "\x1b[?5522h");
    assert_eq!(disable(), "\x1b[?5522l");
    // Values on the wire are base64; the password is the decoded one-time
    // password from the listing, re-encoded here.
    assert_eq!(
        read_request(PW, "image/png", "Paste event"),
        "\x1b]5522;type=read:pw=czNjcjN0:name=UGFzdGUgZXZlbnQ=;aW1hZ2UvcG5n\x1b\\"
    );
    // An empty name omits the optional `:name=` field.
    assert_eq!(
        read_request(PW, "text/plain", ""),
        "\x1b]5522;type=read:pw=czNjcjN0;dGV4dC9wbGFpbg==\x1b\\"
    );
}

#[test]
fn base64_round_trip() {
    for payload in [
        &b""[..],
        b"f",
        b"fo",
        b"foo",
        b"foob",
        b"fooba",
        b"foobar",
        PW,
    ] {
        assert_eq!(
            b64_decode(b64_encode(payload).as_bytes()).as_deref(),
            Ok(payload)
        );
    }
    assert_eq!(b64_decode(b"A"), Err(PasteError::Base64)); // length % 4 == 1
    assert_eq!(b64_decode(b"A=B="), Err(PasteError::Base64)); // data after padding
    assert_eq!(b64_decode(b"A*=="), Err(PasteError::Base64)); // not in the alphabet
}
