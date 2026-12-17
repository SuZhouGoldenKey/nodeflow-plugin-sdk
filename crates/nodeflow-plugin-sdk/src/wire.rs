//! Framed encoding shared by the host and dynamically loaded plugins.
//!
//! Layout (little endian):
//!
//! ```text
//! u32  value_count
//! repeat value_count times:
//!   u32 port_name_len, port_name bytes
//!   u8  tag (0 = image, 1 = JSON)
//!   image:  u32 width, u32 height, u8 channels, u32 data_len, data bytes
//!   json:   u32 json_len, json bytes (serde_json of the value)
//! ```

use std::collections::HashMap;

use flow_core::{ImageData, Value};

pub type ValueMap = HashMap<String, Value>;

const TAG_IMAGE: u8 = 0;
const TAG_JSON: u8 = 1;

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), String> {
    let len =
        u32::try_from(bytes.len()).map_err(|_| "payload too large for the ABI".to_string())?;
    put_u32(out, len);
    out.extend_from_slice(bytes);
    Ok(())
}

/// Encode a port-name to value map. Keys are sorted so the bytes are stable.
pub fn encode_map(values: &ValueMap) -> Result<Vec<u8>, String> {
    let mut keys: Vec<&String> = values.keys().collect();
    keys.sort();

    enum EncodedValue<'a> {
        Image(&'a ImageData),
        Json(Vec<u8>),
    }

    let mut prepared = Vec::with_capacity(keys.len());
    let mut capacity: usize = 4;
    for key in &keys {
        capacity = capacity
            .saturating_add(4)
            .saturating_add(key.len())
            .saturating_add(1);
        match &values[*key] {
            Value::Image(image) => {
                capacity = capacity
                    .saturating_add(4 + 4 + 1 + 4)
                    .saturating_add(image.data.len());
                prepared.push(EncodedValue::Image(image));
            }
            other => {
                let json = serde_json::to_vec(other).map_err(|e| e.to_string())?;
                capacity = capacity.saturating_add(4).saturating_add(json.len());
                prepared.push(EncodedValue::Json(json));
            }
        }
    }

    let mut out = Vec::with_capacity(capacity);
    put_u32(
        &mut out,
        u32::try_from(keys.len()).map_err(|_| "too many ports".to_string())?,
    );
    for (key, value) in keys.into_iter().zip(prepared) {
        put_bytes(&mut out, key.as_bytes())?;
        match value {
            EncodedValue::Image(image) => {
                out.push(TAG_IMAGE);
                put_u32(&mut out, image.width);
                put_u32(&mut out, image.height);
                out.push(image.channels);
                put_bytes(&mut out, &image.data)?;
            }
            EncodedValue::Json(json) => {
                out.push(TAG_JSON);
                put_bytes(&mut out, &json)?;
            }
        }
    }
    Ok(out)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(len).ok_or("truncated frame")?;
        if end > self.bytes.len() {
            return Err("truncated frame".to_string());
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn string(&mut self) -> Result<String, String> {
        let len = self.u32()? as usize;
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|e| format!("invalid port name: {e}"))
    }
}

/// Decode a frame produced by [`encode_map`].
pub fn decode_map(bytes: &[u8]) -> Result<ValueMap, String> {
    // The ABI shim hands an empty slice over when a call has no inputs.
    if bytes.is_empty() {
        return Ok(ValueMap::new());
    }
    let mut cursor = Cursor::new(bytes);
    let count = cursor.u32()? as usize;
    let mut values = ValueMap::new();
    for _ in 0..count {
        let port = cursor.string()?;
        let tag = cursor.u8()?;
        let value = match tag {
            TAG_IMAGE => {
                let width = cursor.u32()?;
                let height = cursor.u32()?;
                let channels = cursor.u8()?;
                if channels == 0 {
                    return Err(format!("invalid image channels 0 for {port}"));
                }
                let expected = (width as usize)
                    .checked_mul(height as usize)
                    .and_then(|pixels| pixels.checked_mul(channels as usize))
                    .ok_or_else(|| format!("image dimensions overflow for {port}"))?;
                let len = cursor.u32()? as usize;
                if len != expected {
                    return Err(format!(
                        "image buffer length mismatch for {port}: expected {expected} bytes ({width}x{height}x{channels}), got {len}"
                    ));
                }
                let data = cursor.take(len)?.to_vec();
                Value::Image(ImageData::new(width, height, channels, data))
            }
            TAG_JSON => {
                let len = cursor.u32()? as usize;
                let json = cursor.take(len)?;
                serde_json::from_slice(json)
                    .map_err(|e| format!("invalid value for {port}: {e}"))?
            }
            other => return Err(format!("unknown value tag {other}")),
        };
        values.insert(port, value);
    }
    if cursor.pos != bytes.len() {
        return Err(format!(
            "trailing bytes in frame: consumed {} of {}",
            cursor.pos,
            bytes.len()
        ));
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flow_core::{Color, Point, Rect};

    #[test]
    fn image_and_scalars_round_trip() {
        let mut values = ValueMap::new();
        values.insert(
            "image".to_string(),
            Value::Image(ImageData::new(2, 1, 4, vec![1, 2, 3, 4, 5, 6, 7, 8])),
        );
        values.insert("number".to_string(), Value::Number(1.5));
        values.insert("text".to_string(), Value::String("hi".to_string()));
        values.insert(
            "rect".to_string(),
            Value::Rect(Rect {
                x: 1,
                y: 2,
                width: 3,
                height: 4,
            }),
        );
        values.insert(
            "color".to_string(),
            Value::Color(Color {
                r: 1,
                g: 2,
                b: 3,
                a: 4,
            }),
        );
        values.insert("point".to_string(), Value::Point(Point { x: 9, y: 8 }));

        let decoded = decode_map(&encode_map(&values).unwrap()).unwrap();
        assert_eq!(decoded, values);
    }

    #[test]
    fn truncated_frames_are_rejected() {
        let mut values = ValueMap::new();
        values.insert("number".to_string(), Value::Number(1.0));
        let bytes = encode_map(&values).unwrap();
        assert!(decode_map(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn trailing_bytes_and_bad_image_dimensions_are_rejected() {
        let mut values = ValueMap::new();
        values.insert("number".to_string(), Value::Number(1.0));
        let mut with_trailing = encode_map(&values).unwrap();
        with_trailing.push(0xff);
        assert!(decode_map(&with_trailing).is_err());

        let mut bad_image = ValueMap::new();
        bad_image.insert(
            "image".to_string(),
            Value::Image(ImageData::new(4, 4, 4, vec![0; 4])),
        );
        let encoded = encode_map(&bad_image).unwrap();
        assert!(decode_map(&encoded).is_err());

        let mut zero_channels = ValueMap::new();
        zero_channels.insert(
            "image".to_string(),
            Value::Image(ImageData::new(1, 1, 0, vec![])),
        );
        let encoded = encode_map(&zero_channels).unwrap();
        assert!(decode_map(&encoded).is_err());
    }
}
