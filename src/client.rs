//! HTTP client + public params + hkey signing for xiaoheihe.

use crate::sign::generate_code;
use md5::{Digest, Md5};

pub const BASE_URL: &str = "https://api.xiaoheihe.cn";
pub const REFERER: &str = "https://www.xiaoheihe.cn/";
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Percent-encode a query value (application/x-www-form-urlencoded style, space -> %20).
pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Build the query string for a GET request.
///
/// `ts` is the request's `_time`; the hkey is computed with `ts + 1` per the
/// public reference (`generate_hkey` -> `generate_code(endpoint, timestamp + 1, nonce)`).
pub fn build_query(endpoint: &str, params: &[(&str, String)], ts: u64, nonce: &str) -> String {
    let hkey = generate_code(endpoint, ts + 1, nonce);
    let mut pairs: Vec<(String, String)> = params.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    for (k, v) in [
        ("client_type", "heybox_chat"),
        ("x_client_type", "web"),
        ("os_type", "web"),
        ("x_os_type", "Windows"),
        ("device_info", "Chrome"),
        ("x_app", "heybox_chat"),
        ("version", "999.0.3"),
        ("web_version", "1.0.0"),
        ("chat_os_type", "web"),
        ("chat_version", "1.24.4"),
        ("chat_exe_version", ""),
        ("heybox_id", "36331242"),
    ] {
        pairs.push((k.to_string(), v.to_string()));
    }
    pairs.push(("hkey".to_string(), hkey));
    pairs.push(("_time".to_string(), ts.to_string()));
    pairs.push(("nonce".to_string(), nonce.to_string()));
    pairs.push(("imei".to_string(), "58dcf9f48bba35a0".to_string()));
    pairs.push(("build".to_string(), "783".to_string()));
    pairs.iter().map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v))).collect::<Vec<_>>().join("&")
}

pub fn make_nonce(ts: u64) -> String {
    let r: u64 = rand::random();
    let mut h = Md5::new();
    h.update(format!("{}{}", ts, r).as_bytes());
    let bytes = h.finalize();
    bytes.iter().map(|b| format!("{:02X}", b)).collect()
}

/// Format a network failure message; timeouts get an explicit hint, and all
/// network failures suggest retrying.
pub fn format_network_error(is_timeout: bool, detail: &str) -> String {
    if is_timeout {
        format!("网络请求超时: {}，请重试", detail)
    } else {
        format!("网络请求失败: {}，请重试", detail)
    }
}

pub struct Client {
    http: reqwest::Client,
}

impl Client {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("build reqwest client");
        Self { http }
    }

    pub async fn get_json(&self, endpoint: &str, params: &[(&str, String)]) -> Result<serde_json::Value, String> {
        let ts = chrono::Utc::now().timestamp() as u64;
        let nonce = make_nonce(ts);
        let qs = build_query(endpoint, params, ts, &nonce);
        let url = format!("{}{}?{}", BASE_URL, endpoint, qs);
        let resp = self
            .http
            .get(&url)
            .header("User-Agent", USER_AGENT)
            .header("Referer", REFERER)
            .send()
            .await
            .map_err(|e| format_network_error(e.is_timeout(), &e.to_string()))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| format!("读取响应失败: {}", e))?;
        if !status.is_success() {
            return Err(format!("HTTP {}", status));
        }
        serde_json::from_str(&text).map_err(|e| format!("响应不是合法 JSON: {} (head: {})", e, &text.chars().take(120).collect::<String>()))
    }
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}
