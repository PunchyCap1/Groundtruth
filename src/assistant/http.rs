//! One JSON POST with the retry and timeout rules every provider shares.

use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::time::Duration;

/// Overload errors (429/5xx) are usually brief, so back off and retry before giving up.
const RETRY_DELAYS_SECS: [u64; 3] = [1, 2, 4];
/// Without a timeout a dead connection leaves the lab partner spinning forever.
const TIMEOUT: Duration = Duration::from_secs(45);

/// POSTs `body` to `url` and returns the parsed JSON of a 2xx reply. `who` names the
/// provider in errors; `error_message` pulls the provider's error text out of a failed reply.
pub fn post_json(who: &str, url: &str, headers: &[(&str, &str)], body: &Value, error_message: fn(&Value) -> Option<&str>) -> Result<Value> {
    let mut attempt = 0;
    loop {
        let mut req = ureq::post(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let mut resp = req
            .config()
            .http_status_as_error(false)
            .timeout_global(Some(TIMEOUT))
            .build()
            .send_json(body)
            .with_context(|| format!("calling {who}"))?;
        let status = resp.status();
        // Read as text first: 5xx errors are often HTML, and must still reach the retry below.
        let raw = resp.body_mut().read_to_string().with_context(|| format!("reading {who} response"))?;
        let reply: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
        if status.is_success() {
            if reply.is_null() {
                bail!("{who} returned something that isn't JSON: {raw}");
            }
            return Ok(reply);
        }
        let transient = matches!(status.as_u16(), 429 | 500 | 503 | 504);
        if transient && attempt < RETRY_DELAYS_SECS.len() {
            std::thread::sleep(Duration::from_secs(RETRY_DELAYS_SECS[attempt]));
            attempt += 1;
            continue;
        }
        let msg = error_message(&reply).unwrap_or("unknown error");
        bail!("{who} returned {status} after {} attempt(s): {msg}", attempt + 1);
    }
}

/// GETs `url` once (no retries) and returns the parsed JSON of a 2xx reply. Used for
/// quick checks such as "is this key valid?", where a fast answer beats a retry.
pub fn get_json(who: &str, url: &str, headers: &[(&str, &str)], error_message: fn(&Value) -> Option<&str>) -> Result<Value> {
    let mut req = ureq::get(url);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let mut resp = req
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .call()
        .with_context(|| format!("calling {who}"))?;
    let status = resp.status();
    let raw = resp.body_mut().read_to_string().with_context(|| format!("reading {who} response"))?;
    let reply: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    if !status.is_success() {
        let msg = error_message(&reply).unwrap_or("unknown error");
        bail!("{who} returned {status}: {msg}");
    }
    Ok(reply)
}
