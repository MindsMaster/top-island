/// 认魔数不认扩展名
pub fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP")
        || bytes.starts_with(b"BM")
        || bytes.starts_with(&[0x00, 0x00, 0x01, 0x00])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_formats_are_recognized() {
        for image in [
            &b"\x89PNG\r\n\x1a\nrest"[..],
            &[0xFF, 0xD8, 0xFF, 0xE0],
            b"GIF89a....",
            b"RIFF\x00\x00\x00\x00WEBPvp8",
            b"BMxxxx",
            &[0x00, 0x00, 0x01, 0x00],
        ] {
            assert!(is_image(image), "{image:?}");
        }
        assert!(!is_image(b"MZ\x90\x00"));
        assert!(!is_image(b""));
    }
}
