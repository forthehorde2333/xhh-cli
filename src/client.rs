//! HTTP client + public params + hkey signing for xiaoheihe.

use std::path::{Path, PathBuf};

use crate::cookie::{redact_secrets, save_store, try_load_store, CookieJar};
use crate::sign::generate_code;
use md5::{Digest, Md5};

pub const BASE_URL: &str = "https://api.xiaoheihe.cn";
pub const REFERER: &str = "https://www.xiaoheihe.cn/";
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";

pub fn base_url_from_env() -> String {
    std::env::var("XHH_API_BASE_URL").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| BASE_URL.to_string())
}

/// Percent-encode a query value (application/x-www-form-urlencoded style, space -> %20).
const HEX: &[u8; 16] = b"0123456789ABCDEF";

fn push_hex_byte(out: &mut String, b: u8) {
    out.push('%');
    out.push(HEX[(b >> 4) as usize] as char);
    out.push(HEX[(b & 0x0f) as usize] as char);
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => push_hex_byte(&mut out, b),
        }
    }
    out
}

/// Encode a POST form body strictly matching Python urllib.parse.urlencode:
/// space -> '+', safe set 'A-Za-z0-9-_.~', everything else uppercase %XX.
pub fn form_encode(pairs: &[(String, String)]) -> String {
    fn enc(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for &b in s.as_bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
                b' ' => out.push('+'),
                _ => push_hex_byte(&mut out, b),
            }
        }
        out
    }
    let mut out = String::new();
    for (i, (k, v)) in pairs.iter().enumerate() {
        if i > 0 { out.push('&'); }
        out.push_str(&enc(k));
        out.push('=');
        out.push_str(&enc(v));
    }
    out
}

const COMMON: [(&str, &str); 11] = [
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
];

fn build_query_with_heybox(endpoint: &str, params: &[(&str, String)], ts: u64, nonce: &str, heybox_id: Option<&str>) -> String {
    let hkey = generate_code(endpoint, ts + 1, nonce);
    let hbid = heybox_id.filter(|s| !s.is_empty()).unwrap_or("36331242");
    let mut raw: Vec<(&str, String)> = Vec::with_capacity(params.len() + 17);
    for (k, v) in params {
        raw.push((*k, v.clone()));
    }
    for (k, v) in COMMON {
        raw.push((k, v.to_string()));
    }
    raw.push(("heybox_id", hbid.to_string()));
    raw.push(("hkey", hkey));
    raw.push(("_time", ts.to_string()));
    raw.push(("nonce", nonce.to_string()));
    raw.push(("imei", "58dcf9f48bba35a0".to_string()));
    raw.push(("build", "783".to_string()));
    let mut out = String::new();
    for (i, (k, v)) in raw.iter().enumerate() {
        if i > 0 { out.push('&'); }
        out.push_str(&urlencode(k));
        out.push('=');
        out.push_str(&urlencode(v));
    }
    out
}

/// Build the query string for a GET request.
///
/// `ts` is the request's `_time`; the hkey is computed with `ts + 1` per the
/// public reference (`generate_hkey` -> `generate_code(endpoint, timestamp + 1, nonce)`).
pub fn build_query(endpoint: &str, params: &[(&str, String)], ts: u64, nonce: &str) -> String {
    build_query_with_heybox(endpoint, params, ts, nonce, None)
}

pub fn make_nonce(ts: u64) -> String {
    let r: u64 = rand::random();
    let mut h = Md5::new();
    h.update(format!("{}{}", ts, r).as_bytes());
    let bytes = h.finalize();
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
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

#[derive(Debug)]
pub enum ClientError {
    CaptchaRequired(String),
    NotLoggedIn(String),
    Business(String),
    Network(String),
    RateLimited(String),
}

impl ClientError {
    pub fn exit_code(&self) -> u32 {
        match self {
            ClientError::CaptchaRequired(_) => 5,
            ClientError::RateLimited(_) => 6,
            _ => 1,
        }
    }

    pub fn is_captcha(&self) -> bool {
        matches!(self, ClientError::CaptchaRequired(_))
    }
}

impl From<String> for ClientError {
    fn from(s: String) -> Self {
        ClientError::Business(s)
    }
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let msg = match self {
            ClientError::CaptchaRequired(m) | ClientError::NotLoggedIn(m) | ClientError::Business(m) | ClientError::Network(m) | ClientError::RateLimited(m) => m,
        };
        write!(f, "{}", redact_secrets(msg))
    }
}

impl std::error::Error for ClientError {}

pub fn clip_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

/// 统一的频控文案判定，供 request_raw 与 envelope_result 共用。
/// TODO: 词表暂不扩充，待收集到真实接口频控响应样本后再补充（spec D3）。
pub(crate) fn is_freq_text(msg: &str) -> bool {
    msg.contains("操作过于频繁") || msg.contains("请求太频繁") || msg.contains("访问过于频繁")
}

/// Unwrap a xiaoheihe response envelope into `result` (or the envelope itself if no `result` field).
pub fn envelope_result(envelope: serde_json::Value) -> Result<serde_json::Value, ClientError> {
    if let Some(obj) = envelope.as_object() {
        let status = obj.get("status").and_then(|v| v.as_str()).unwrap_or("");
        if status == "show_captcha" {
            return Err(ClientError::CaptchaRequired(
                "触发验证码风控（x_xhh_tokenid 缺失或失效），请运行 xhh-cli login token 或重新登录".to_string(),
            ));
        }
        if obj.contains_key("status") && status != "ok" {
            let msg = obj.get("msg").or_else(|| obj.get("message")).and_then(|v| v.as_str()).unwrap_or("");
            if is_freq_text(msg) {
                return Err(ClientError::RateLimited(crate::cookie::redact_secrets(msg)));
            }
            let text = if msg.is_empty() { format!("业务失败（status={}）", status) } else { format!("{}（status={}）", msg, status) };
            return Err(ClientError::Business(text));
        }
        if let Some(res) = obj.get("result") {
            return Ok(res.clone());
        }
    }
    Ok(envelope)
}

pub struct Client {
    http: reqwest::Client,
    pub base_url: String,
    cookie_inner: std::sync::Mutex<Option<String>>,
    persist_home: Option<PathBuf>,
}

impl Client {
    pub fn new() -> Self {
        Self::with_cookie_and_base_url(None, &base_url_from_env())
    }

    pub fn with_cookie_header(cookie_header: Option<String>) -> Self {
        Self::with_cookie_and_base_url(cookie_header, &base_url_from_env())
    }

    /// 匿名只读请求构造器：若本地有 cookies.json（含 x_xhh_tokenid 等）则顺带携带以降低风控。
    pub fn with_local_cookie_header(home: &std::path::Path) -> Self {
        let jar = crate::cookie::load_store(home);
        let header = if jar.pairs.is_empty() { None } else { Some(jar.to_header()) };
        let mut c = Self::with_cookie_header(header);
        c.persist_home = Some(home.to_path_buf());
        c
    }

    pub fn with_cookie_and_base_url(cookie_header: Option<String>, base_url: &str) -> Self {
        Self::with_cookie_and_base_url_from(cookie_header, base_url, None)
    }

    fn with_cookie_and_base_url_from(cookie_header: Option<String>, base_url: &str, persist_home: Option<PathBuf>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("build reqwest client");
        Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            cookie_inner: std::sync::Mutex::new(cookie_header.filter(|s| !s.trim().is_empty())),
            persist_home,
        }
    }

    pub fn with_persist(mut self, home: &Path) -> Self {
        self.persist_home = Some(home.to_path_buf());
        self
    }

    pub fn cookie_header(&self) -> Option<String> {
        self.cookie_inner.lock().ok().and_then(|g| g.clone())
    }

    pub async fn request_raw(
        &self,
        method: &str,
        endpoint: &str,
        params: &[(String, String)],
        form: Option<&[(String, String)]>,
    ) -> Result<(serde_json::Value, Vec<String>), ClientError> {
        if !crate::throttle::is_loopback_url(&self.base_url) {
            crate::throttle::throttle_request(endpoint).await;
        }
        let ts = chrono::Utc::now().timestamp() as u64;
        let nonce = make_nonce(ts);
        let mut url = self.build_signed_url(endpoint, params, &self.cookie_header(), ts, &nonce);
        let mut last_timeout = false;

        let max_attempts = if method.eq_ignore_ascii_case("GET") { 2 } else { 1 };
        let mut last_err: Option<ClientError> = None;
        let mut last_set_cookies: Vec<String> = Vec::new();
        let mut last_success: Option<bool> = None;

        for attempt in 0..max_attempts {
            if attempt > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                if !crate::throttle::is_loopback_url(&self.base_url) {
                    crate::throttle::throttle_request(endpoint).await;
                }
                if last_timeout {
                    let ts = chrono::Utc::now().timestamp() as u64;
                    let nonce = make_nonce(ts);
                    url = self.build_signed_url(endpoint, params, &self.cookie_header(), ts, &nonce);
                }
            }
            let mut req = if method.eq_ignore_ascii_case("POST") {
                self.http.post(&url).header("Content-Type", "application/x-www-form-urlencoded;charset=UTF-8").body(form.map(form_encode).unwrap_or_default())
            } else {
                self.http.get(&url)
            };
            req = req
                .header("User-Agent", USER_AGENT)
                .header("Referer", REFERER)
                .header("Origin", "https://www.xiaoheihe.cn")
                .header("Accept", "application/json, text/plain, */*");
            if let Some(ck) = self.cookie_header() {
                req = req.header("Cookie", ck);
            }

            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    let is_timeout = e.is_timeout();
                    last_timeout = is_timeout;
                    last_err = Some(ClientError::Network(format_network_error(is_timeout, &redact_secrets(&e.to_string()))));
                    if method.eq_ignore_ascii_case("GET") && is_timeout {
                        continue;
                    }
                    self.flush_last_set_cookies(&last_set_cookies, last_success);
                    return Err(last_err.unwrap());
                }
            };

            last_timeout = false;
            let status = resp.status();
            let set_cookies: Vec<String> = resp.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).map(|s| s.to_string()).collect();
            last_set_cookies = set_cookies;
            last_success = Some(status.is_success());

            let text = match resp.text().await {
                Ok(t) => t,
                Err(e) => {
                    let is_timeout = e.is_timeout();
                    last_timeout = is_timeout;
                    last_err = Some(ClientError::Network(format!("读取响应失败: {}", redact_secrets(&e.to_string()))));
                    if method.eq_ignore_ascii_case("GET") && is_timeout {
                        continue;
                    }
                    self.flush_last_set_cookies(&last_set_cookies, last_success);
                    return Err(last_err.unwrap());
                }
            };

            let parsed: serde_json::Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(e) => {
                    last_err = Some(ClientError::Network(format!(
                        "响应不是合法 JSON (HTTP {}): {} ({})",
                        status.as_u16(),
                        e,
                        clip_chars(&redact_secrets(&text), 120)
                    )));
                    let code = status.as_u16();
                    if code == 429 {
                        self.flush_last_set_cookies(&last_set_cookies, last_success);
                        return Err(ClientError::RateLimited("触发频率限制 HTTP 429，请冷却 3–10 分钟后再试，切勿立即重试".to_string()));
                    }
                    if method.eq_ignore_ascii_case("GET") && matches!(code, 502..=504) {
                        continue;
                    }
                    self.flush_last_set_cookies(&last_set_cookies, last_success);
                    return Err(last_err.unwrap());
                }
            };

            if parsed.get("status").and_then(|v| v.as_str()) == Some("show_captcha") {
                self.flush_last_set_cookies(&last_set_cookies, last_success);
                return Err(ClientError::CaptchaRequired(
                    "触发验证码风控（x_xhh_tokenid 缺失或失效），请运行 xhh-cli login token 或重新登录".to_string(),
                ));
            }

            let msg_str = parsed.get("msg").or_else(|| parsed.get("message")).and_then(|m| m.as_str()).unwrap_or("");
            let freq_hit = is_freq_text(msg_str);
            if status.as_u16() == 429 || freq_hit {
                let clean = if freq_hit { format!("触发频率限制：{}", msg_str) } else { format!("触发频率限制 HTTP 429（{}），请冷却 3–10 分钟后再试", msg_str) };
                self.flush_last_set_cookies(&last_set_cookies, last_success);
                return Err(ClientError::RateLimited(crate::cookie::redact_secrets(&clean)));
            }
            if !status.is_success() {
                let detail = if msg_str.is_empty() { format!("HTTP {}", status.as_u16()) } else { format!("HTTP {}: {}", status.as_u16(), msg_str) };
                last_err = Some(ClientError::Network(redact_secrets(&detail)));
                if method.eq_ignore_ascii_case("GET") && matches!(status.as_u16(), 502..=504) {
                    continue;
                }
                self.flush_last_set_cookies(&last_set_cookies, last_success);
                return Err(last_err.unwrap());
            }
            self.persist_cookies(&last_set_cookies, status.is_success());
            return Ok((parsed, last_set_cookies));
        }

        self.flush_last_set_cookies(&last_set_cookies, last_success);
        Err(last_err.unwrap_or_else(|| ClientError::Network("未知网络错误".to_string())))
    }

    fn flush_last_set_cookies(&self, set_cookies: &[String], is_success: Option<bool>) {
        if set_cookies.is_empty() {
            return;
        }
        self.persist_cookies(set_cookies, is_success.unwrap_or(false));
    }

    fn persist_cookies(&self, set_cookies: &[String], is_success: bool) {
        if set_cookies.is_empty() {
            return;
        }
        let mut jar = if let Some(ref home) = self.persist_home {
            match try_load_store(home) {
                Ok(j) => j,
                Err(_) => return,
            }
        } else {
            match self.cookie_header() {
                Some(h) => CookieJar::parse(&h),
                None => CookieJar::default(),
            }
        };
        for sc in set_cookies {
            let name = sc.split(';').next().and_then(|p| p.split_once('=')).map(|(k, _)| k.trim()).unwrap_or("");
            let empty_value = sc.split(';').next().and_then(|p| p.split_once('=')).map(|(_, v)| v.trim().is_empty()).unwrap_or(false);
            let is_login_key = name == "user_pkey" || name == "pkey";
            if !is_success && is_login_key && empty_value {
                continue;
            }
            jar.absorb_set_cookie(sc);
        }
        if let Some(ref home) = self.persist_home {
            let _ = save_store(home, &jar, None);
        }
        let hdr = jar.to_header();
        if let Ok(mut guard) = self.cookie_inner.lock() {
            *guard = if hdr.is_empty() { None } else { Some(hdr) };
        }
    }

    pub fn refresh_cookie_from_home(&self, home: &Path) {
        let jar = try_load_store(home).unwrap_or_default();
        let hdr = jar.to_header();
        if let Ok(mut guard) = self.cookie_inner.lock() {
            *guard = if hdr.is_empty() { None } else { Some(hdr) };
        }
    }


    pub fn build_signed_url(&self, endpoint: &str, params: &[(String, String)], cookie: &Option<String>, ts: u64, nonce: &str) -> String {
        let query = if let Some(cookie) = cookie {
            let jar = CookieJar::parse(cookie);
            let hbid = jar.get("heybox_id").filter(|s| !s.is_empty()).or_else(|| jar.get("user_heybox_id"));
            let refs: Vec<(&str, String)> = params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            build_query_with_heybox(endpoint, &refs, ts, nonce, hbid)
        } else {
            let refs: Vec<(&str, String)> = params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            build_query(endpoint, &refs, ts, nonce)
        };
        format!("{}{}?{}", self.base_url, endpoint, query)
    }

    pub async fn post_form(
        &self,
        endpoint: &str,
        params: &[(String, String)],
        form: &[(String, String)],
    ) -> Result<serde_json::Value, ClientError> {
        let (env, _) = self.request_raw("POST", endpoint, params, Some(form)).await?;
        envelope_result(env)
    }

    pub async fn get_json_typed(&self, endpoint: &str, params: &[(&str, String)]) -> Result<serde_json::Value, ClientError> {
        let owned: Vec<(String, String)> = params.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        let (v, _) = self.request_raw("GET", endpoint, &owned, None).await?;
        envelope_result(v)
    }

}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}
