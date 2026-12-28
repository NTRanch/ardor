//! PNG decode/encode and base64, for layer ingestion, the
//! atlas, and rendered frames.
//!
//! PNG goes through the `image` crate (the version the ardor
//! workspace already carries), restricted to the PNG format.
//! Base64 is a small local codec: the atlas embeds as
//! `data:image/png;base64,...` and the MCP surface returns
//! frames as base64 — a few lines, no new dependency.

use std::io::Cursor;

/// A decoded RGBA image: row-major, top row first, 4 bytes per
/// pixel.
#[derive(Debug, Clone, PartialEq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl RgbaImage {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }

    pub fn alpha(&self, x: u32, y: u32) -> u8 {
        self.rgba[((y * self.width + x) * 4 + 3) as usize]
    }
}

/// Decode PNG bytes to RGBA. Corrupt bytes are a named refusal,
/// never a panic.
pub fn decode_png(bytes: &[u8]) -> Result<RgbaImage, String> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| format!("not a decodable PNG: {e}"))?;
    let rgba = img.to_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    Ok(RgbaImage {
        width,
        height,
        rgba: rgba.into_raw(),
    })
}

/// Encode RGBA to PNG bytes (deterministic for the same pixels).
pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    image::write_buffer_with_format(
        &mut Cursor::new(&mut out),
        &img.rgba,
        img.width,
        img.height,
        image::ExtendedColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(|e| format!("PNG encode failed: {e}"))?;
    Ok(out)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 encode, with padding.
pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0] as u32,
            *chunk.get(1).unwrap_or(&0) as u32,
            *chunk.get(2).unwrap_or(&0) as u32,
        ];
        let n = (b[0] << 16) | (b[1] << 8) | b[2];
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Standard base64 decode; malformed input is a named refusal.
pub fn b64_decode(text: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() || !clean.len().is_multiple_of(4) {
        return Err("base64 length is not a multiple of 4".to_string());
    }
    let value = |c: u8| -> Result<u32, String> {
        match c {
            b'A'..=b'Z' => Ok((c - b'A') as u32),
            b'a'..=b'z' => Ok((c - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((c - b'0' + 52) as u32),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(format!("invalid base64 character '{}'", c as char)),
        }
    };
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for (i, chunk) in clean.chunks(4).enumerate() {
        let last = i == clean.len() / 4 - 1;
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        if pad > 0 && !last {
            return Err("base64 padding before the final group".to_string());
        }
        if pad > 2 {
            return Err("base64 padding too long".to_string());
        }
        let mut n: u32 = 0;
        for (j, &c) in chunk.iter().enumerate() {
            n |= if c == b'=' {
                0
            } else {
                value(c)? << (18 - 6 * j)
            };
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

/// Encode an image as a `data:image/png;base64,...` URI (the
/// atlas texture form).
pub fn encode_data_uri(img: &RgbaImage) -> Result<String, String> {
    Ok(format!(
        "data:image/png;base64,{}",
        b64_encode(&encode_png(img)?)
    ))
}

/// Decode a `data:image/...;base64,...` URI to an image; any
/// other source is refused (v1 accepts data URIs only — the
/// validator enforces the same rule).
pub fn decode_data_uri(source: &str) -> Result<RgbaImage, String> {
    let Some(rest) = source.strip_prefix("data:image/") else {
        return Err("texture source is not a data:image/ URI".to_string());
    };
    let Some((_, b64)) = rest.split_once(";base64,") else {
        return Err("texture source is not a base64 data URI".to_string());
    };
    decode_png(&b64_decode(b64)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips() {
        for data in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"] {
            if data.is_empty() {
                assert_eq!(b64_encode(data), "");
                continue;
            }
            assert_eq!(b64_decode(&b64_encode(data)).unwrap(), data);
        }
        assert_eq!(b64_encode(b"foobar"), "Zm9vYmFy");
        assert!(b64_decode("Zm9!").is_err());
        assert!(b64_decode("Zm9").is_err());
    }

    #[test]
    fn png_round_trips() {
        let img = RgbaImage {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 255, 0, 128],
        };
        let bytes = encode_png(&img).unwrap();
        assert_eq!(decode_png(&bytes).unwrap(), img);
        assert!(decode_png(b"not a png").is_err());
    }
}
