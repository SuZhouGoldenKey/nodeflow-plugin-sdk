use flow_core::{Color, CoordinateFrame, ImageData, Point, TemplateMatch, Value};

pub fn expect_image(value: &Value) -> Result<&ImageData, String> {
    match value {
        Value::Image(img) => Ok(img),
        other => Err(format!("expected image input, got {:?}", other.port_type())),
    }
}

pub fn as_image(value: &Value) -> Result<ImageData, String> {
    Ok(expect_image(value)?.clone())
}

pub fn as_rect(value: &Value) -> Result<flow_core::Rect, String> {
    match value {
        Value::Rect(rect) => Ok(*rect),
        other => Err(format!("expected rect input, got {:?}", other.port_type())),
    }
}

pub fn as_point(value: &Value) -> Result<Point, String> {
    match value {
        Value::Point(point) => Ok(*point),
        other => Err(format!("expected point input, got {:?}", other.port_type())),
    }
}

pub fn as_points(value: &Value) -> Result<Vec<Point>, String> {
    typed_array(value, "points", as_point)
}

pub fn as_color(value: &Value) -> Result<Color, String> {
    match value {
        Value::Color(color) => Ok(*color),
        other => Err(format!("expected color input, got {:?}", other.port_type())),
    }
}

pub fn as_frame(value: &Value) -> Result<CoordinateFrame, String> {
    match value {
        Value::Frame(frame) => Ok(*frame),
        other => Err(format!("expected frame input, got {:?}", other.port_type())),
    }
}

pub fn as_match(value: &Value) -> Result<TemplateMatch, String> {
    match value {
        Value::Match(m) => Ok(*m),
        other => Err(format!("expected match input, got {:?}", other.port_type())),
    }
}

pub fn as_matches(value: &Value) -> Result<Vec<TemplateMatch>, String> {
    typed_array(value, "matches", as_match)
}

fn typed_array<T>(
    value: &Value,
    item_type: &str,
    read: impl Fn(&Value) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    value
        .as_array()
        .ok_or_else(|| {
            format!(
                "expected an array of {item_type}, got {:?}",
                value.port_type()
            )
        })?
        .iter()
        .enumerate()
        .map(|(index, item)| read(item).map_err(|error| format!("array item {index}: {error}")))
        .collect()
}

pub fn param_f64(params: &serde_json::Value, key: &str, default: f64) -> Result<f64, String> {
    match params.get(key) {
        None | Some(serde_json::Value::Null) => Ok(default),
        Some(serde_json::Value::Number(n)) => n
            .as_f64()
            .ok_or_else(|| format!("param {} must be a number", key)),
        Some(_) => Err(format!("param {} must be a number", key)),
    }
}

pub fn param_bool(params: &serde_json::Value, key: &str, default: bool) -> Result<bool, String> {
    match params.get(key) {
        None | Some(serde_json::Value::Null) => Ok(default),
        Some(serde_json::Value::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("param {} must be a boolean", key)),
    }
}

pub fn param_string(params: &serde_json::Value, key: &str) -> Result<String, String> {
    match params.get(key) {
        Some(serde_json::Value::String(s)) => Ok(s.clone()),
        _ => Err(format!("param {} must be a string", key)),
    }
}

pub fn param_u32(params: &serde_json::Value, key: &str) -> Result<u32, String> {
    match params.get(key) {
        Some(serde_json::Value::Number(n)) => n
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| format!("param {} must be a non-negative integer", key)),
        _ => Err(format!("param {} must be a non-negative integer", key)),
    }
}

pub fn param_i32(params: &serde_json::Value, key: &str) -> Result<i32, String> {
    match params.get(key) {
        Some(serde_json::Value::Number(n)) => n
            .as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| format!("param {} must be an integer", key)),
        _ => Err(format!("param {} must be an integer", key)),
    }
}

/// Strict string parameter: missing/`null` -> `default`; any non-string JSON type is an error.
pub fn param_str_strict(
    params: &serde_json::Value,
    key: &str,
    default: &str,
) -> Result<String, String> {
    Ok(param_opt_str_strict(params, key)?.unwrap_or_else(|| default.to_string()))
}

/// Strict optional string parameter: missing/`null` -> `None`; non-string types are an error.
pub fn param_opt_str_strict(
    params: &serde_json::Value,
    key: &str,
) -> Result<Option<String>, String> {
    match params.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
        Some(other) => Err(format!(
            "param {key} must be a string, got {}",
            json_type_name(other)
        )),
    }
}

/// Strict boolean parameter: missing/`null` -> `default`; non-boolean types are an error.
pub fn param_bool_strict(
    params: &serde_json::Value,
    key: &str,
    default: bool,
) -> Result<bool, String> {
    match params.get(key) {
        None | Some(serde_json::Value::Null) => Ok(default),
        Some(serde_json::Value::Bool(b)) => Ok(*b),
        Some(other) => Err(format!(
            "param {key} must be a boolean, got {}",
            json_type_name(other)
        )),
    }
}

/// Strict unsigned integer parameter: rejects strings, floats, negatives and out-of-range values.
pub fn param_u64_strict(
    params: &serde_json::Value,
    key: &str,
    default: u64,
) -> Result<u64, String> {
    match params.get(key) {
        None | Some(serde_json::Value::Null) => Ok(default),
        Some(serde_json::Value::Number(n)) => n
            .as_u64()
            .ok_or_else(|| format!("param {key} must be a non-negative integer, got {n}")),
        Some(other) => Err(format!(
            "param {key} must be a non-negative integer, got {}",
            json_type_name(other)
        )),
    }
}

/// Strict signed integer parameter: rejects strings, floats and out-of-range values.
pub fn param_i64_strict(
    params: &serde_json::Value,
    key: &str,
    default: i64,
) -> Result<i64, String> {
    match params.get(key) {
        None | Some(serde_json::Value::Null) => Ok(default),
        Some(serde_json::Value::Number(n)) => n
            .as_i64()
            .ok_or_else(|| format!("param {key} must be an integer, got {n}")),
        Some(other) => Err(format!(
            "param {key} must be an integer, got {}",
            json_type_name(other)
        )),
    }
}

/// Strict floating point parameter: rejects non-numbers and non-finite values.
pub fn param_f64_strict(
    params: &serde_json::Value,
    key: &str,
    default: f64,
) -> Result<f64, String> {
    match params.get(key) {
        None | Some(serde_json::Value::Null) => Ok(default),
        Some(serde_json::Value::Number(n)) => n
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("param {key} must be a finite number, got {n}")),
        Some(other) => Err(format!(
            "param {key} must be a number, got {}",
            json_type_name(other)
        )),
    }
}

fn json_type_name(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "boolean",
        serde_json::Value::Number(_) => "number",
        serde_json::Value::String(_) => "string",
        serde_json::Value::Array(_) => "array",
        serde_json::Value::Object(_) => "object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flow_core::{Color, Point, Rect};

    #[test]
    fn strict_param_helpers_reject_wrong_types_instead_of_defaulting() {
        let p = serde_json::json!({
            "s": "x", "n": 3, "neg": -3, "f": 1.5, "b": true, "nul": null,
            "str_num": "3", "arr": [1]
        });
        assert_eq!(param_str_strict(&p, "s", "d").unwrap(), "x");
        assert_eq!(param_str_strict(&p, "missing", "d").unwrap(), "d");
        assert_eq!(param_str_strict(&p, "nul", "d").unwrap(), "d");
        assert!(param_str_strict(&p, "n", "d")
            .unwrap_err()
            .contains("must be a string"));
        assert_eq!(param_opt_str_strict(&p, "missing").unwrap(), None);
        assert_eq!(param_opt_str_strict(&p, "s").unwrap().as_deref(), Some("x"));
        assert!(param_opt_str_strict(&p, "arr").is_err());
        assert!(param_bool_strict(&p, "b", false).unwrap());
        assert!(param_bool_strict(&p, "missing", true).unwrap());
        assert!(param_bool_strict(&p, "s", false).is_err());
        assert_eq!(param_u64_strict(&p, "n", 0).unwrap(), 3);
        assert_eq!(param_u64_strict(&p, "missing", 7).unwrap(), 7);
        assert!(param_u64_strict(&p, "neg", 0).is_err());
        assert!(param_u64_strict(&p, "f", 0).is_err());
        assert!(param_u64_strict(&p, "str_num", 0).is_err());
        assert_eq!(param_i64_strict(&p, "neg", 0).unwrap(), -3);
        assert!(param_i64_strict(&p, "f", 0).is_err());
        assert!(param_i64_strict(&p, "b", 0).is_err());
        assert_eq!(param_f64_strict(&p, "f", 0.0).unwrap(), 1.5);
        assert_eq!(param_f64_strict(&p, "n", 0.0).unwrap(), 3.0);
        assert!(param_f64_strict(&p, "str_num", 0.0).is_err());
    }

    #[test]
    fn typed_value_helpers_accept_the_right_type_and_describe_wrong_types() {
        assert_eq!(
            as_rect(&Value::Rect(Rect {
                x: 1,
                y: 2,
                width: 3,
                height: 4
            }))
            .unwrap()
            .x,
            1
        );
        assert_eq!(as_point(&Value::Point(Point { x: 1, y: 2 })).unwrap().y, 2);
        assert_eq!(
            as_color(&Value::Color(Color {
                r: 1,
                g: 2,
                b: 3,
                a: 4
            }))
            .unwrap()
            .a,
            4
        );
        assert!(expect_image(&Value::Number(1.0))
            .unwrap_err()
            .contains("expected image input"));
        assert!(as_matches(&Value::String("no".into()))
            .unwrap_err()
            .contains("expected an array of matches"));
    }

    #[test]
    fn parameter_readers_apply_defaults_and_reject_invalid_json_types() {
        let params = serde_json::json!({
            "number": 1.5,
            "flag": true,
            "text": "ok",
            "unsigned": 3,
            "signed": -3,
            "null": null
        });

        assert_eq!(param_f64(&params, "number", 0.0).unwrap(), 1.5);
        assert!(param_bool(&params, "flag", false).unwrap());
        assert_eq!(param_string(&params, "text").unwrap(), "ok");
        assert_eq!(param_u32(&params, "unsigned").unwrap(), 3);
        assert_eq!(param_i32(&params, "signed").unwrap(), -3);
        assert_eq!(param_f64(&params, "null", 2.0).unwrap(), 2.0);
        assert!(param_bool(&params, "number", false).is_err());
        assert!(param_u32(&params, "signed").is_err());
        assert!(param_i32(&params, "number").is_err());
        assert!(param_string(&params, "missing").is_err());
    }
}
