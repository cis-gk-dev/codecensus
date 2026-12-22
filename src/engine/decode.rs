//! Encoding detection and transcoding to UTF-8.
//!
//! Order: byte-order mark, UTF-16 without a mark, binary check, valid UTF-8,
//! then chardetng for the legacy Japanese encodings. A file no supported
//! encoding decodes cleanly is `unknown` and is decoded best effort, so line
//! counting still works.

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{EUC_JP, SHIFT_JIS, UTF_16BE, UTF_16LE};

use super::vocab::Encoding;

/// A NUL in this many leading bytes means binary (UTF-16 excepted).
pub(super) const BINARY_PROBE: usize = 8192;

pub(super) enum Decoded {
    Binary,
    Text { encoding: Encoding, text: String },
}

pub(super) fn decode(bytes: &[u8]) -> Decoded {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return match std::str::from_utf8(rest) {
            Ok(text) => text_of(Encoding::Utf8Bom, text.to_string()),
            Err(_) => lossy(Encoding::Unknown, encoding_rs::UTF_8, rest),
        };
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(Encoding::Utf16Le, rest, false);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(Encoding::Utf16Be, rest, true);
    }

    let probe = &bytes[..bytes.len().min(BINARY_PROBE)];
    if probe.contains(&0) {
        return match guess_bomless_utf16(probe) {
            Some(big_endian) => {
                let encoding = if big_endian {
                    Encoding::Utf16Be
                } else {
                    Encoding::Utf16Le
                };
                match utf16(encoding, bytes, big_endian) {
                    Decoded::Text { text, .. } if !looks_like_text(&text) => Decoded::Binary,
                    decoded => decoded,
                }
            }
            None => Decoded::Binary,
        };
    }

    if let Ok(text) = std::str::from_utf8(bytes) {
        return text_of(Encoding::Utf8, text.to_string());
    }
    legacy(bytes)
}

fn text_of(encoding: Encoding, text: String) -> Decoded {
    Decoded::Text { encoding, text }
}

fn utf16(encoding: Encoding, bytes: &[u8], big_endian: bool) -> Decoded {
    let codec = if big_endian { UTF_16BE } else { UTF_16LE };
    match codec.decode_without_bom_handling_and_without_replacement(bytes) {
        Some(text) => text_of(encoding, text.into_owned()),
        None => lossy(Encoding::Unknown, codec, bytes),
    }
}

fn lossy(encoding: Encoding, codec: &'static encoding_rs::Encoding, bytes: &[u8]) -> Decoded {
    let (text, _) = codec.decode_without_bom_handling(bytes);
    text_of(encoding, text.into_owned())
}

/// UTF-16 text without a mark that holds ASCII (code always does) has a NUL
/// in one byte of most pairs. The side with the NULs says the byte order. The
/// other side may hold a few NULs too: a CJK character whose low byte is 0
/// (U+4E00, U+3000) puts one there. Returns `Some(big_endian)`.
fn guess_bomless_utf16(probe: &[u8]) -> Option<bool> {
    let pairs = probe.len() / 2;
    if pairs < 2 {
        return None;
    }
    let (mut even_nuls, mut odd_nuls) = (0usize, 0usize);
    for pair in probe.as_chunks::<2>().0 {
        even_nuls += usize::from(pair[0] == 0);
        odd_nuls += usize::from(pair[1] == 0);
    }
    let dense = pairs * 3 / 10;
    let (major, minor) = if odd_nuls >= even_nuls {
        (odd_nuls, even_nuls)
    } else {
        (even_nuls, odd_nuls)
    };
    if major < dense || minor * 10 > major {
        return None;
    }
    Some(even_nuls > odd_nuls)
}

/// Text that decodes from a guessed UTF-16 still has to look like text: a
/// stray control character means the bytes were data.
fn looks_like_text(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0C'))
}

/// Bytes that are not valid UTF-8: ask chardetng, accept only a clean decode.
fn legacy(bytes: &[u8]) -> Decoded {
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(bytes, true);
    let guess = detector.guess(None, Utf8Detection::Deny);

    // chardetng can prefer another CJK encoding on short Japanese text, so
    // the two Japanese encodings are always tried, the guess first.
    let candidates: [(&'static encoding_rs::Encoding, Encoding); 2] = if guess == EUC_JP {
        [(EUC_JP, Encoding::EucJp), (SHIFT_JIS, Encoding::ShiftJis)]
    } else {
        [(SHIFT_JIS, Encoding::ShiftJis), (EUC_JP, Encoding::EucJp)]
    };
    let japanese_guess = guess == EUC_JP || guess == SHIFT_JIS;
    let cjk_guess = japanese_guess
        || [
            encoding_rs::EUC_KR,
            encoding_rs::GBK,
            encoding_rs::GB18030,
            encoding_rs::BIG5,
        ]
        .contains(&guess);
    if cjk_guess {
        for (codec, label) in candidates {
            if let Some(text) = codec.decode_without_bom_handling_and_without_replacement(bytes) {
                return text_of(label, text.into_owned());
            }
        }
    }
    lossy(Encoding::Unknown, guess, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(codec: &'static encoding_rs::Encoding, text: &str) -> Vec<u8> {
        codec.encode(text).0.into_owned()
    }

    fn expect_text(decoded: Decoded) -> (Encoding, String) {
        match decoded {
            Decoded::Text { encoding, text } => (encoding, text),
            Decoded::Binary => panic!("expected text"),
        }
    }

    const JAPANESE: &str = "// 顧客情報を取得して請求書を作成する処理です\nclass 請求 {}\n";

    #[test]
    fn plain_utf8() {
        let (encoding, text) = expect_text(decode("class A {}\n".as_bytes()));
        assert_eq!(encoding, Encoding::Utf8);
        assert_eq!(text, "class A {}\n");
    }

    #[test]
    fn utf8_bom_is_stripped() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("class A {}\n".as_bytes());
        let (encoding, text) = expect_text(decode(&bytes));
        assert_eq!(encoding, Encoding::Utf8Bom);
        assert_eq!(text, "class A {}\n");
    }

    #[test]
    fn shift_jis_is_transcoded() {
        let (encoding, text) = expect_text(decode(&encoded(SHIFT_JIS, JAPANESE)));
        assert_eq!(encoding, Encoding::ShiftJis);
        assert_eq!(text, JAPANESE);
    }

    #[test]
    fn euc_jp_is_transcoded() {
        let (encoding, text) = expect_text(decode(&encoded(EUC_JP, JAPANESE)));
        assert_eq!(encoding, Encoding::EucJp);
        assert_eq!(text, JAPANESE);
    }

    #[test]
    fn utf16_with_and_without_a_mark() {
        let units: Vec<u16> = "class A {}\n".encode_utf16().collect();
        let le: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        let be: Vec<u8> = units.iter().flat_map(|u| u.to_be_bytes()).collect();

        let marked_le = [&[0xFF, 0xFE][..], &le].concat();
        let marked_be = [&[0xFE, 0xFF][..], &be].concat();
        assert_eq!(expect_text(decode(&marked_le)).0, Encoding::Utf16Le);
        assert_eq!(expect_text(decode(&marked_be)).0, Encoding::Utf16Be);

        let (encoding, text) = expect_text(decode(&le));
        assert_eq!(
            (encoding, text.as_str()),
            (Encoding::Utf16Le, "class A {}\n")
        );
        let (encoding, text) = expect_text(decode(&be));
        assert_eq!(
            (encoding, text.as_str()),
            (Encoding::Utf16Be, "class A {}\n")
        );
    }

    #[test]
    fn bomless_utf16_with_cjk_is_detected_even_when_a_low_byte_is_nul() {
        // U+4E00 and U+3000 have a zero low byte, so a NUL lands on the
        // "wrong" side of its pair.
        let text = "// 一覧\u{3000}顧客情報を取得する\nclass A {}\nint x = 1;\n";
        let units: Vec<u16> = text.encode_utf16().collect();
        let le: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        let be: Vec<u8> = units.iter().flat_map(|u| u.to_be_bytes()).collect();
        let (encoding, decoded) = expect_text(decode(&le));
        assert_eq!((encoding, decoded.as_str()), (Encoding::Utf16Le, text));
        let (encoding, decoded) = expect_text(decode(&be));
        assert_eq!((encoding, decoded.as_str()), (Encoding::Utf16Be, text));
    }

    #[test]
    fn nul_riddled_data_is_not_mistaken_for_utf16() {
        // Mostly zeros on both sides.
        assert!(matches!(
            decode(&[0, 0, 0, 0, 1, 0, 0, 2, 0, 0, 0, 0]),
            Decoded::Binary
        ));
        // NULs on one side only, but the decoded units are control characters.
        assert!(matches!(
            decode(&[1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0]),
            Decoded::Binary
        ));
    }

    #[test]
    fn nul_bytes_mean_binary() {
        assert!(matches!(
            decode(&[0x7F, b'E', b'L', b'F', 0, 1, 2, 0, 0, 3]),
            Decoded::Binary
        ));
    }

    #[test]
    fn a_legacy_single_byte_encoding_is_unknown() {
        // Latin-1 accented text is not UTF-8 and not Japanese.
        let bytes = b"caf\xe9 cr\xe8me br\xfbl\xe9e\n";
        assert_eq!(expect_text(decode(bytes)).0, Encoding::Unknown);
    }
}
