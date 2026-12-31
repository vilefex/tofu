//! Requests against YouTube's internal API.

use crate::clients::{Client, WEB};
use crate::error::{Error, Result};
use crate::http::{encode_query, Http};
use serde_json::{json, Value};
use std::sync::Mutex;

const API: &str = "https://www.youtube.com/youtubei/v1/";

pub struct InnerTube {
    pub http: Http,
    /// (interface language, country)
    locale: Mutex<(String, String)>,
    visitor: Mutex<String>,
}

impl InnerTube {
    pub fn new(http: Http) -> Self {
        InnerTube {
            http,
            locale: Mutex::new(("en".into(), "US".into())),
            visitor: Mutex::default(),
        }
    }

    pub fn set_locale(&self, language: &str, country: &str) {
        let valid = |s: &str| !s.is_empty() && s.len() <= 8 && s.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-');
        let mut locale = self.locale.lock().unwrap_or_else(|e| e.into_inner());
        if valid(language) {
            locale.0 = language.to_string();
        }
        if valid(country) {
            locale.1 = country.to_string();
        }
    }

    pub fn language(&self) -> String {
        self.locale.lock().unwrap_or_else(|e| e.into_inner()).0.clone()
    }

    fn call(&self, client: &Client, endpoint: &str, mut body: Value) -> Result<Value> {
        let visitor = self.visitor.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let (hl, gl) = self.locale.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut ctx = json!({
            "clientName": client.name,
            "clientVersion": client.version,
            "userAgent": client.user_agent,
            "hl": hl,
            "gl": gl,
        });
        for (k, v) in client.extra {
            ctx[*k] = json!(v);
        }
        if client.name == "ANDROID" {
            ctx["androidSdkVersion"] = json!(30);
        }
        if client.name == "ANDROID_VR" {
            ctx["androidSdkVersion"] = json!(32);
        }
        let mut headers = vec![
            ("User-Agent", client.user_agent),
            ("X-Youtube-Client-Name", client.id),
            ("X-Youtube-Client-Version", client.version),
            ("Origin", "https://www.youtube.com"),
        ];
        if !visitor.is_empty() {
            ctx["visitorData"] = json!(visitor);
            headers.push(("X-Goog-Visitor-Id", visitor.as_str()));
        }
        body["context"] = json!({ "client": ctx });
        if client.embed {
            body["context"]["thirdParty"] = json!({ "embedUrl": "https://www.reddit.com/" });
        }
        let response = self
            .http
            .post_json(&format!("{API}{endpoint}?prettyPrint=false"), &headers, &body)?;
        if visitor.is_empty() {
            if let Some(v) = response.pointer("/responseContext/visitorData").and_then(Value::as_str) {
                *self.visitor.lock().unwrap_or_else(|e| e.into_inner()) = v.to_string();
            }
        }
        Ok(response)
    }

    /// Obtains an anonymous visitor id; player requests are rejected more often without one.
    pub fn ensure_visitor(&self) {
        if self.visitor.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
            // `call` stores the id from the response context. Failure is not fatal.
            let _ = self.call(&WEB, "visitor_id", json!({}));
        }
    }

    pub fn reset_visitor(&self) {
        self.visitor.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub fn search(&self, query: &str, filter: &str, continuation: Option<&str>) -> Result<Value> {
        let body = match continuation {
            Some(token) => json!({ "continuation": token }),
            None => {
                let params = match filter {
                    "videos" => Some("EgIQAQ=="),
                    "channels" => Some("EgIQAg=="),
                    "playlists" => Some("EgIQAw=="),
                    _ => None,
                };
                let mut body = json!({ "query": query });
                if let Some(p) = params {
                    body["params"] = json!(p);
                }
                body
            }
        };
        self.call(&WEB, "search", body)
    }

    pub fn channel(&self, id: &str, tab: &str, continuation: Option<&str>) -> Result<Value> {
        let body = match continuation {
            Some(token) => json!({ "continuation": token }),
            None => {
                let params = match tab {
                    "shorts" => "EgZzaG9ydHPyBgUKA5oBAA==",
                    "streams" => "EgdzdHJlYW1z8gYECgJ6AA==",
                    "playlists" => "EglwbGF5bGlzdHPyBgQKAkIA",
                    _ => "EgZ2aWRlb3PyBgQKAjoA",
                };
                json!({ "browseId": id, "params": params })
            }
        };
        self.call(&WEB, "browse", body)
    }

    pub fn playlist(&self, id: &str, continuation: Option<&str>) -> Result<Value> {
        let body = match continuation {
            Some(token) => json!({ "continuation": token }),
            None => json!({ "browseId": format!("VL{id}") }),
        };
        self.call(&WEB, "browse", body)
    }

    /// Turns `@handle` style URLs into a channel id.
    pub fn resolve_channel(&self, url: &str) -> Result<String> {
        let response = self.call(&WEB, "navigation/resolve_url", json!({ "url": url }))?;
        response
            .pointer("/endpoint/browseEndpoint/browseId")
            .and_then(Value::as_str)
            .filter(|id| id.starts_with("UC"))
            .map(str::to_string)
            .ok_or_else(|| Error::Invalid("channel not found".into()))
    }

    pub fn next(&self, video_id: &str) -> Result<Value> {
        self.call(&WEB, "next", json!({ "videoId": video_id }))
    }

    pub fn player(&self, client: &Client, video_id: &str) -> Result<Value> {
        self.call(
            client,
            "player",
            json!({ "videoId": video_id, "contentCheckOk": true, "racyCheckOk": true }),
        )
    }

    pub fn suggest(&self, query: &str) -> Result<Vec<String>> {
        let url = format!(
            "https://suggestqueries-clients6.youtube.com/complete/search?client=youtube&ds=yt&hl={}&q={}",
            self.language(),
            encode_query(query)
        );
        parse_suggestions(&self.http.get_text(&url, &[("User-Agent", WEB.user_agent)])?)
    }
}

/// The endpoint answers with JSONP: `window.google.ac.h([...])`.
fn parse_suggestions(body: &str) -> Result<Vec<String>> {
    let start = body.find('(').map_or(0, |i| i + 1);
    let end = body.rfind(')').unwrap_or(body.len());
    let value: Value = serde_json::from_str(body.get(start..end).unwrap_or(""))?;
    Ok(value[1]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e[0].as_str().map(str::to_string))
        .collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_jsonp_suggestions() {
        let got = super::parse_suggestions(r#"window.google.ac.h(["ru",[["rust",0],["rush",0]],{}])"#).unwrap();
        assert_eq!(got, ["rust", "rush"]);
    }
}
