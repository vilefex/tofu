//! Small helpers for walking InnerTube's deeply nested JSON.

use serde_json::Value;

/// First value stored under `key` anywhere below `v` (depth first).
pub fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|c| find(c, key))),
        Value::Array(list) => list.iter().find_map(|c| find(c, key)),
        _ => None,
    }
}

/// Text of a `simpleText` / `runs` / `content` node.
pub fn text(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    if let Some(s) = v.get("simpleText").or_else(|| v.get("content")).and_then(Value::as_str) {
        return s.to_string();
    }
    v.get("runs")
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .filter_map(|r| r.get("text").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default()
}

pub fn str_at<'a>(v: &'a Value, pointer: &str) -> &'a str {
    v.pointer(pointer).and_then(Value::as_str).unwrap_or("")
}

/// Largest image of a `thumbnails` / `sources` array, with a usable scheme.
pub fn best_image(list: &Value) -> String {
    let url = list
        .as_array()
        .and_then(|l| {
            l.iter()
                .max_by_key(|t| t.get("width").and_then(Value::as_u64).unwrap_or(0))
        })
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if url.starts_with("//") {
        format!("https:{url}")
    } else {
        url.to_string()
    }
}

/// Accepts both `123` and `"123"`.
pub fn num(v: Option<&Value>) -> u64 {
    match v {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}
