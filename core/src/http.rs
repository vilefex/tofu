//! Thin blocking HTTP layer. One shared agent keeps TLS connections alive.

use crate::error::{Error, Result};
use std::io::Read;
use std::time::Duration;

const MAX_TEXT: u64 = 24 * 1024 * 1024;

#[derive(Clone)]
pub struct Http {
    agent: ureq::Agent,
}

impl Default for Http {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(12)))
            .timeout_recv_response(Some(Duration::from_secs(20)))
            .timeout_recv_body(Some(Duration::from_secs(90)))
            .max_idle_connections_per_host(6)
            .build();
        Http { agent: config.into() }
    }
}

impl Http {
    pub fn get_text(&self, url: &str, headers: &[(&str, &str)]) -> Result<String> {
        let mut req = self.agent.get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let mut res = req.call()?;
        check(res.status().as_u16())?;
        Ok(res.body_mut().with_config().limit(MAX_TEXT).read_to_string()?)
    }

    pub fn post_json(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &serde_json::Value,
    ) -> Result<serde_json::Value> {
        let mut req = self.agent.post(url).header("Content-Type", "application/json");
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let mut res = req.send(body.to_string().as_str())?;
        check(res.status().as_u16())?;
        let text = res.body_mut().with_config().limit(MAX_TEXT).read_to_string()?;
        Ok(serde_json::from_str(&text)?)
    }

    /// Fetches `start..=end` of a media resource. Returns the reader and the total size
    /// of the resource when the server reports it.
    pub fn get_range(&self, url: &str, ua: &str, start: u64, end: u64) -> Result<(impl Read, Option<u64>)> {
        let res = self
            .agent
            .get(url)
            .header("User-Agent", ua)
            .header("Accept-Encoding", "identity")
            .header("Range", &format!("bytes={start}-{end}"))
            .call()?;
        let status = res.status().as_u16();
        let header = |name: &str| res.headers().get(name).and_then(|v| v.to_str().ok());
        let total = match status {
            206 => header("content-range")
                .and_then(|v| v.rsplit('/').next())
                .and_then(|v| v.parse().ok()),
            // A server that ignores Range is only usable from the very beginning.
            200 if start == 0 => header("content-length").and_then(|v| v.parse().ok()),
            _ => return Err(Error::Status(status)),
        };
        Ok((res.into_body().into_reader(), total))
    }

    pub fn get_bytes_range(&self, url: &str, ua: &str, start: u64, end: u64) -> Result<Vec<u8>> {
        let (reader, _) = self.get_range(url, ua, start, end)?;
        let mut out = Vec::new();
        reader.take(end - start + 1).read_to_end(&mut out)?;
        Ok(out)
    }
}

fn check(status: u16) -> Result<()> {
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(Error::Status(status))
    }
}

pub fn encode_query(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
