//! base64url（パディングなし）と 16 進。ADR-0042 決定 §2: `base64` を依存にせず、ここに自前で持つ。
//!
//! どちらも**正規の形だけ**を受ける: パディング（`=`）・範囲外の文字・余った末尾のビット・
//! 大文字の 16 進は断る。同じバイト列に 2 通りの文字列を許さないため。

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub(crate) fn b64url_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        let n = (u32::from(chunk[0]) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(char::from(ALPHABET[(n >> 18) as usize & 63]));
        out.push(char::from(ALPHABET[(n >> 12) as usize & 63]));
        if chunk.len() > 1 {
            out.push(char::from(ALPHABET[(n >> 6) as usize & 63]));
        }
        if chunk.len() > 2 {
            out.push(char::from(ALPHABET[n as usize & 63]));
        }
    }
    out
}

fn b64url_value(c: u8) -> Option<u32> {
    let v = match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'-' => 62,
        b'_' => 63,
        _ => return None,
    };
    Some(u32::from(v))
}

/// 正規でない入力（パディング・範囲外の文字・長さ 4n+1・余った末尾のビット）は `None`。
pub(crate) fn b64url_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3 + 2);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= b64url_value(c)? << (18 - 6 * i);
        }
        match chunk.len() {
            4 => out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]),
            3 if n & 0xff == 0 => out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8]),
            2 if n & 0xffff == 0 => out.push((n >> 16) as u8),
            _ => return None,
        }
    }
    Some(out)
}

pub(crate) fn hex_encode(input: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 0x0f)]));
    }
    out
}

fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

/// 小文字の 16 進だけを、ちょうど `N` バイトに復号する。
pub(crate) fn hex_decode<const N: usize>(input: &str) -> Option<[u8; N]> {
    let bytes = input.as_bytes();
    if bytes.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (slot, pair) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *slot = (hex_value(pair[0])? << 4) | hex_value(pair[1])?;
    }
    Some(out)
}

/// id に使う 16 進（小文字、8〜32 バイト）か。`iss` と `aud` のインスタンスの id の文法。
pub(crate) fn is_hex_id(s: &str) -> bool {
    (16..=64).contains(&s.len())
        && s.len().is_multiple_of(2)
        && s.bytes().all(|c| hex_value(c).is_some())
}

/// `[a-z][a-z0-9_]*`（権限の名前の区切りと同じ文法）。
pub(crate) fn is_segment(s: &str) -> bool {
    let mut bytes = s.bytes();
    bytes.next().is_some_and(|c| c.is_ascii_lowercase())
        && bytes.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b64url_matches_rfc4648_vectors() {
        for (raw, enc) in [
            ("", ""),
            ("f", "Zg"),
            ("fo", "Zm8"),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg"),
            ("fooba", "Zm9vYmE"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(b64url_encode(raw.as_bytes()), enc);
            assert_eq!(b64url_decode(enc).as_deref(), Some(raw.as_bytes()));
        }
        assert_eq!(b64url_encode(&[0xfb, 0xff]), "-_8");
        assert_eq!(b64url_decode("-_8"), Some(vec![0xfb, 0xff]));
    }

    #[test]
    fn b64url_rejects_non_canonical_input() {
        // パディングつき・標準の base64 の文字・空白・長さ 4n+1・余った末尾のビット。
        for bad in [
            "Zg==", "Zm8=", "+/8", "Zm 9v", "Z", "Zm9vY", "Zh", "Zm9", "Zg\n",
        ] {
            assert_eq!(b64url_decode(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn hex_is_lowercase_and_exact_length() {
        assert_eq!(hex_encode(&[0x00, 0xab, 0xff]), "00abff");
        assert_eq!(hex_decode::<3>("00abff"), Some([0x00, 0xab, 0xff]));
        assert_eq!(hex_decode::<3>("00ABFF"), None);
        assert_eq!(hex_decode::<3>("00abf"), None);
        assert_eq!(hex_decode::<3>("00abff00"), None);
        assert_eq!(hex_decode::<1>("0g"), None);
    }

    #[test]
    fn id_and_segment_grammar() {
        assert!(is_hex_id("00112233445566ff"));
        assert!(!is_hex_id("00112233445566f")); // 奇数
        assert!(!is_hex_id("0011223344")); // 短い
        assert!(!is_hex_id("00112233445566FF"));
        assert!(is_segment("hub") && is_segment("a1_b"));
        assert!(!is_segment("") && !is_segment("1a") && !is_segment("Hub") && !is_segment("a.b"));
    }
}
