//! Login flows (QR code, SMS code, Google 2FA) and local credential commands.

use std::io::BufRead;
use std::path::{Path, PathBuf};

use base64::Engine;
use rsa::pkcs8::DecodePublicKey;
use rsa::Pkcs1v15Encrypt;

use crate::client::{envelope_result, Client, ClientError};
use crate::cookie::{LOGIN_COOKIE_NAMES, clear_login, cookie_store_path, load_store, save_store, CookieJar};

pub const PHONE_RSA_PUBLIC_KEY_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDZgjVwAiKTjZ55nG+mW6r3TSU4\nECvNYqDMIS/bhCj2QaH5GI/KZb2TBp+CBvUj9SLFnmJQ0kzHzHoGZCQ88VevCffF\n7JePGF9cmKQqotlfTKbV4oxV5iLz7JSG6b/Vg7AXtrTolNtWsa8HiB0tI0YClYaQ\nlOXm4UxLeSxQwSFETwIDAQAB\n-----END PUBLIC KEY-----";

pub fn normalize_phone(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    let bytes = s.as_bytes();
    if bytes.len() == 11 && bytes[0] == b'1' && (b'3'..=b'9').contains(&bytes[1]) && bytes[1..].iter().all(|b| b.is_ascii_digit()) {
        return Ok(format!("+86{}", s));
    }
    if let Some(rest) = s.strip_prefix('+') {
        if rest.len() >= 8 && rest.len() <= 15 && rest.starts_with(|c: char| c.is_ascii_digit() && c != '0') && rest.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(s.to_string());
        }
    }
    Err("手机号格式不正确，请使用 11 位大陆手机号或 +区号 国际号码".to_string())
}

pub fn encrypt_phone(phone_normalized: &str) -> Result<String, String> {
    let key = rsa::RsaPublicKey::from_public_key_pem(PHONE_RSA_PUBLIC_KEY_PEM).map_err(|e| format!("加载加密公钥失败: {}", e))?;
    let mut rng = rsa::rand_core::OsRng;
    let encrypted = key.encrypt(&mut rng, Pkcs1v15Encrypt, phone_normalized.as_bytes()).map_err(|e| format!("手机号加密失败: {}", e))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(encrypted))
}

pub fn mask_phone_display(raw: &str) -> String {
    let d: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if d.len() >= 7 {
        format!("{}****{}", &d[..3], &d[d.len() - 4..])
    } else {
        "****".to_string()
    }
}

pub fn pending_path(home: &Path) -> PathBuf {
    home.join(".xhh-pending-login.json")
}

pub fn save_pending(home: &Path, v: &serde_json::Value) -> Result<(), String> {
    std::fs::create_dir_all(home).map_err(|e| format!("创建目录失败: {}", e))?;
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    let p = pending_path(home);
    std::fs::write(&p, text).map_err(|e| format!("写入登录临时状态失败: {}", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn load_pending(home: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(pending_path(home)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn clear_pending(home: &Path) {
    let _ = std::fs::remove_file(pending_path(home));
}

#[derive(Debug, Clone, PartialEq)]
pub enum QrPoll {
    Wait,
    Ready,
    Ok { pkey: String, profile: serde_json::Value },
    Cancelled(String),
    Need2fa,
    Expired,
}

pub fn parse_qr_state_response(envelope: &serde_json::Value) -> QrPoll {
    parse_qr_state_response_with_cookies(envelope, &[])
}

pub fn parse_qr_state_response_with_cookies(envelope: &serde_json::Value, set_cookies: &[String]) -> QrPoll {
    let status = envelope.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status == "need_google_check" {
        return QrPoll::Need2fa;
    }
    if !status.is_empty() && status != "ok" {
        let msg = envelope.get("msg").and_then(|v| v.as_str()).unwrap_or(status);
        return QrPoll::Cancelled(msg.to_string());
    }
    let result = envelope.get("result").cloned().unwrap_or(serde_json::Value::Null);
    let err_str = result.get("error").and_then(|v| v.as_str()).unwrap_or("");
    match err_str {
        "wait" => QrPoll::Wait,
        "ready" => QrPoll::Ready,
        "ok" => {
            let mut pkey = result.get("pkey").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if pkey.is_empty() {
                let mut jar = CookieJar::default();
                for sc in set_cookies {
                    jar.absorb_set_cookie(sc);
                }
                pkey = jar.get("pkey").or_else(|| jar.get("user_pkey")).unwrap_or("").to_string();
            }
            if pkey.is_empty() {
                QrPoll::Cancelled("服务端未返回 pkey".to_string())
            } else {
                QrPoll::Ok { pkey, profile: result.get("profile").cloned().unwrap_or(serde_json::Value::Null) }
            }
        }
        other => {
            let msg = result.get("error_msg").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
            QrPoll::Cancelled(match msg { Some(m) => m.to_string(), None if other.is_empty() => "二维码状态异常".to_string(), None => other.to_string() })
        }
    }
}

pub fn extract_query_param(url: &str, key: &str) -> Option<String> {
    let qpos = url.find('?')?;
    let prefix = format!("{}=", key);
    for seg in url[qpos + 1..].split('&') {
        if let Some(val) = seg.strip_prefix(&prefix) {
            let decoded = percent_decode(val);
            if !decoded.is_empty() { return Some(decoded); }
        }
    }
    None
}

pub fn extract_qr_param(qr_url: &str) -> Result<String, String> {
    let qpos = qr_url.find('?').ok_or_else(|| "二维码链接中找不到查询参数 qr".to_string())?;
    let query = &qr_url[qpos + 1..];
    for seg in query.split('&') {
        if let Some(val) = seg.strip_prefix("qr=") {
            let decoded = percent_decode(val);
            if !decoded.is_empty() {
                return Ok(decoded);
            }
        }
    }
    Err("二维码链接中找不到参数 qr".to_string())
}

pub fn percent_decode(input: &str) -> String {
    let b = input.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(hex) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                out.push(hex);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn build_login_cookie_base(jar: &CookieJar, pkey: &str, heybox_id: &str) -> CookieJar {
    let mut out = jar.clone();
    out.set("pkey", pkey);
    out.set("user_pkey", pkey);
    if !heybox_id.is_empty() {
        out.set("heybox_id", heybox_id);
        out.set("user_heybox_id", heybox_id);
    }
    out
}

pub fn render_qr_terminal(qr_url: &str) -> Result<String, String> {
    let code = qrcode::QrCode::new(qr_url.as_bytes()).map_err(|e| format!("二维码编码失败: {}", e))?;
    let mut r = code.render::<qrcode::render::unicode::Dense1x2>();
    r.quiet_zone(true).module_dimensions(1, 1);
    Ok(r.build())
}

pub async fn qr_start(client: &Client, app: &str) -> Result<(String, String, u64), ClientError> {
    let params = vec![("app".to_string(), app.to_string())];
    let (env, _) = client.request_raw("GET", "/account/get_qrcode_url/", &params, None).await?;
    let res = envelope_result(env)?;
    let qr_url = res.get("qr_url").and_then(|v| v.as_str()).ok_or_else(|| ClientError::from("二维码接口响应缺少 qr_url".to_string()))?.to_string();
    let expire = res.get("expire").and_then(|v| v.as_u64()).unwrap_or(120);
    let qr = extract_qr_param(&qr_url)?;
    Ok((qr_url, qr, expire))
}

pub async fn qr_poll_once(client: &Client, qr: &str, app: &str) -> Result<QrPoll, ClientError> {
    let params = vec![("qr".to_string(), qr.to_string()), ("app".to_string(), app.to_string())];
    let (env, sc) = client.request_raw("GET", "/account/qr_state/", &params, None).await?;
    Ok(parse_qr_state_response_with_cookies(&env, &sc))
}

pub async fn restore_login_envelope(client: &Client) -> Result<(serde_json::Value, Vec<String>), ClientError> {
    client.request_raw("GET", "/account/restore_login", &[], None).await
}

pub fn merge_login_session_fresh(home: &Path, base_jar: &CookieJar, set_cookies: &[String]) -> CookieJar {
    let mut merged = load_store(home);
    for k in LOGIN_COOKIE_NAMES {
        merged.remove(k);
    }
    merged.merge_from(base_jar);
    for sc in set_cookies {
        merged.absorb_set_cookie(sc);
    }
    let _ = save_store(home, &merged, None);
    merged
}

pub fn merge_set_cookies_and_persist(home: &Path, jar: &CookieJar, set_cookies: &[String]) -> CookieJar {
    merge_login_session_fresh(home, jar, set_cookies)
}

pub async fn finalize_login_session(client: &Client, home: &Path, base_jar: &CookieJar, fallback_profile: &serde_json::Value) -> (CookieJar, serde_json::Value) {
    {
        let home = home.to_path_buf();
        let base = base_jar.clone();
        let fb = fallback_profile.clone();
        let c = Client::with_cookie_and_base_url(Some(base.to_header()), &client.base_url);
        match restore_login_envelope(&c).await {
            Ok((env, sc)) => {
                let mut merged = merge_login_session_fresh(&home, &base, &sc);
                let res = envelope_result(env.clone()).unwrap_or(fb.clone());
                let hbid = res.get("heybox_id").or_else(|| res.get("profile").and_then(|p| p.get("heybox_id"))).or_else(|| res.get("account_detail").and_then(|d| d.get("userid"))).or_else(|| fb.get("profile").and_then(|p| p.get("heybox_id"))).or_else(|| fb.get("heybox_id")).map(|v| match v {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                }).unwrap_or_default();
                if !hbid.is_empty() {
                    merged.set("heybox_id", &hbid);
                    merged.set("user_heybox_id", &hbid);
                }
                if let Some(nick) = res.get("nickname").or_else(|| res.get("profile").and_then(|p| p.get("nickname"))).and_then(|n| n.as_str()) {
                    merged.set("nickname", nick);
                }
                let _ = save_store(&home, &merged, None);
                (merged, res)
            }
            Err(_) => {
                let merged = merge_login_session_fresh(&home, &base, &[]);
                (merged, fb)
            }
        }
    }
}

pub async fn sms_send(client: &Client, phone_raw: &str) -> Result<(), ClientError> {
    let norm = normalize_phone(phone_raw)?;
    let enc = encrypt_phone(&norm)?;
    client.post_form("/account/get_login_code/", &[], &[("phone_num".to_string(), enc)]).await?;
    Ok(())
}

pub async fn sms_verify(client: &Client, home: &Path, phone_raw: &str, code: &str) -> Result<(CookieJar, serde_json::Value), ClientError> {
    if code.is_empty() || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ClientError::from("验证码格式不正确：应为纯数字".to_string()));
    }
    let norm = normalize_phone(phone_raw)?;
    let enc = encrypt_phone(&norm)?;
    let params = vec![("code".to_string(), code.to_string()), ("is_new_device".to_string(), "1".to_string())];
    let form = vec![("phone_num".to_string(), enc)];
    let res = client.post_form("/account/login_code/", &params, &form).await?;
    let pkey = res.get("pkey").and_then(|v| v.as_str()).unwrap_or("");
    if pkey.is_empty() {
        return Err(ClientError::from("登录响应缺少 pkey，未保存凭据".to_string()));
    }
    let profile_hid = json_num_str(res.get("profile").and_then(|p| p.get("heybox_id")));
    let detail_uid = json_num_str(res.get("account_detail").and_then(|d| d.get("userid")));
    if !profile_hid.is_empty() && !detail_uid.is_empty() && profile_hid != detail_uid {
        return Err(ClientError::from("登录响应账号校验失败，未保存凭据".to_string()));
    }
    let hbid = if !profile_hid.is_empty() { profile_hid } else { detail_uid };
    let jar = build_login_cookie_base(&CookieJar::default(), pkey, &hbid);
    let profile = res.get("profile").cloned().unwrap_or(res.clone());
    // Persist and try restore_login best-effort
    let (jar, profile) = finalize_login_session(client, home, &jar, &profile).await;
    clear_pending(home);
    Ok((jar, profile))
}

pub fn json_num_str(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub async fn verify_2fa_with_client(client: &Client, home: &Path, code6: &str) -> Result<CookieJar, ClientError> {
    if code6.trim().is_empty() || !code6.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ClientError::from("两步验证码格式不正确：应为纯数字".to_string()));
    }
    let pending = load_pending(home).ok_or_else(|| ClientError::from("没有挂起的两步验证会话，请重新登录".to_string()))?;
    let (env, set_cookies) = client.request_raw("GET", "/account/google_2fa_verify/", &[("code".to_string(), code6.to_string())], None).await?;
    let res_val = envelope_result(env)?;
    let body_pkey = res_val.get("pkey").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string());
    let base_str = pending.get("cookies").and_then(|v| v.as_str()).unwrap_or("");
    let mut base = CookieJar::parse(base_str);
    if let Some(ck) = client.cookie_header() {
        base.merge_from(&CookieJar::parse(&ck));
    }
    for sc in &set_cookies {
        base.absorb_set_cookie(sc);
    }
    if let Some(pk) = body_pkey.or_else(|| pending.get("pkey").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string())) {
        base = build_login_cookie_base(&base, &pk, "");
    }
    save_store(home, &base, None).map_err(ClientError::from)?;
    clear_pending(home);
    Ok(base)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LoginStatus {
    pub logged_in: bool,
    pub has_user_pkey: bool,
    pub has_x_xhh_tokenid: bool,
    pub heybox_id: Option<String>,
    pub nickname: Option<String>,
    pub cookie_count: usize,
}

pub fn login_status_local(home: &Path) -> LoginStatus {
    let jar = load_store(home);
    let has_pk = jar.has_user_pkey();
    let nickname = jar.get("nickname").map(percent_decode).filter(|n| !n.is_empty());
    let heybox_id = jar.get("heybox_id").map(|s| s.to_string()).filter(|s| !s.is_empty());
    LoginStatus {
        logged_in: has_pk,
        has_user_pkey: has_pk,
        has_x_xhh_tokenid: jar.get("x_xhh_tokenid").map(|s| !s.is_empty()).unwrap_or(false),
        heybox_id,
        nickname,
        cookie_count: jar.pairs.len(),
    }
}

pub fn import_cookie_string(home: &Path, cookie_str: &str) -> Result<(), String> {
    let s = cookie_str.trim();
    if s.is_empty() {
        return Err("导入的 cookie 字符串为空".to_string());
    }
    let incoming = CookieJar::parse(s);
    if incoming.pairs.is_empty() {
        return Err("未能从字符串中解析出任何 k=v cookie".to_string());
    }
    let mut local = load_store(home);
    for (k, v) in &incoming.pairs {
        local.set(k, v);
    }
    if let Some(pk) = incoming.get("user_pkey").or_else(|| incoming.get("pkey")) {
        local.set("user_pkey", pk);
        local.set("pkey", pk);
    }
    save_store(home, &local, None)
}

pub fn logout_local(home: &Path, all: bool) -> Result<(), String> {
    if all {
        let p = cookie_store_path(home);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| format!("删除 cookies.json 失败: {}", e))?;
        }
        clear_pending(home);
        return Ok(());
    }
    let mut jar = load_store(home);
    clear_login(&mut jar, false);
    save_store(home, &jar, None)
}

pub fn read_stdin_line(prompt: &str) -> String {
    eprint!("{}", prompt);
    let _ = std::io::Write::flush(&mut std::io::stderr());
    let mut line = String::new();
    let stdin = std::io::stdin();
    let mut handle = stdin.lock();
    let _ = handle.read_line(&mut line);
    line.trim().to_string()
}

pub fn read_stdin_all() -> String {
    use std::io::Read;
    let mut s = String::new();
    let _ = std::io::stdin().read_to_string(&mut s);
    s.trim().to_string()
}


// ================= login token (CDP) =================

pub fn find_browser_executable() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("XHH_BROWSER_PATH") {
        if !p.trim().is_empty() {
            let pb = PathBuf::from(p);
            if pb.is_file() { return Some(pb); }
        }
    }
    let candidates = [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.is_file() { return Some(p); }
    }
    None
}

pub fn filter_xhh_cookies(cookies_json: &serde_json::Value) -> CookieJar {
    let mut jar = CookieJar::default();
    if let Some(list) = cookies_json.get("cookies").and_then(|v| v.as_array()) {
        for c in list {
            let domain = c.get("domain").and_then(|v| v.as_str()).unwrap_or("");
            let stripped = domain.trim_start_matches('.');
            if !(stripped == "xiaoheihe.cn" || stripped.ends_with(".xiaoheihe.cn")) {
                continue;
            }
            let name = c.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let value = c.get("value").and_then(|v| v.as_str()).unwrap_or("");
            if !name.is_empty() && !value.is_empty() {
                jar.set(name, value);
            }
        }
    }
    jar
}

pub fn merge_risk_token_preserving_login(local: &mut CookieJar, token_jar: &CookieJar) {
    let mut filtered = token_jar.clone();
    for k in LOGIN_COOKIE_NAMES {
        filtered.remove(k);
    }
    local.merge_from(&filtered);
}

struct BrowserGuard {
    child: std::process::Child,
    profile_dir: PathBuf,
}

impl Drop for BrowserGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.profile_dir);
    }
}


fn send_ws_nonblocking<S>(ws: &mut tungstenite::WebSocket<S>, msg: tungstenite::Message) -> Result<(), tungstenite::Error>
where
    S: std::io::Read + std::io::Write,
{
    match ws.send(msg) {
        Ok(()) => Ok(()),
        Err(tungstenite::Error::Io(ref e)) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
            // tungstenite 0.30 send = write + flush，WouldBlock 时消息已入写缓冲，循环 flush 直至发出
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                match ws.flush() {
                    Ok(()) => return Ok(()),
                    Err(tungstenite::Error::Io(ref fe)) if fe.kind() == std::io::ErrorKind::WouldBlock || fe.kind() == std::io::ErrorKind::TimedOut => {
                        if std::time::Instant::now() >= deadline {
                            return Err(tungstenite::Error::Io(std::io::Error::new(std::io::ErrorKind::TimedOut, "CDP flush 超时")));
                        }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    Err(other) => return Err(other),
                }
            }
        }
        Err(other) => Err(other),
    }
}

struct CdpClient {
    ws: tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>,
    next_id: u64,
}

impl CdpClient {
    fn send(&mut self, method: &str, params: serde_json::Value, session_id: Option<&str>) -> Result<u64, String> {
        self.next_id += 1;
        let id = self.next_id;
        let mut msg = serde_json::json!({ "id": id, "method": method, "params": params });
        if let Some(sid) = session_id {
            msg["sessionId"] = serde_json::Value::String(sid.to_string());
        }
        send_ws_nonblocking(&mut self.ws, tungstenite::Message::Text(msg.to_string().into())).map_err(|e| format!("CDP 发送 {} 失败: {}", method, e))?;
        Ok(id)
    }

    fn wait_response(&mut self, want_id: u64) -> Result<serde_json::Value, String> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            match self.ws.read() {
                Ok(msg) => {
                    let text = msg.into_text().map_err(|e| e.to_string())?;
                    if text.is_empty() { continue; }
                    let v: serde_json::Value = match serde_json::from_str(&text) {
                        Ok(v) => v,
                        Err(_) => continue,
                    };
                    if v.get("id").and_then(|i| i.as_u64()) == Some(want_id) {
                        if let Some(err) = v.get("error") {
                            return Err(format!("CDP 错误: {}", err));
                        }
                        return Ok(v.get("result").cloned().unwrap_or(serde_json::Value::Null));
                    }
                }
                Err(tungstenite::Error::Io(ref e)) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(e) => return Err(format!("CDP 读取失败: {}", e)),
            }
        }
        Err("CDP 响应超时".to_string())
    }

    fn call(&mut self, method: &str, params: serde_json::Value, session_id: Option<&str>) -> Result<serde_json::Value, String> {
        let id = self.send(method, params, session_id)?;
        self.wait_response(id)
    }
}

pub fn run_cdp_collect(ws_url: &str, target_url: &str, max_polls: usize, poll_delay: std::time::Duration) -> Result<CookieJar, String> {
    let (ws, _) = tungstenite::connect(ws_url).map_err(|e| format!("连接 CDP WebSocket 失败: {}", e))?;
    let _ = ws.get_ref();
    if let tungstenite::stream::MaybeTlsStream::Plain(tcp) = ws.get_ref() {
        let _ = tcp.set_nonblocking(true);
        let _ = tcp.set_write_timeout(Some(std::time::Duration::from_secs(5)));
    }
    let mut cdp = CdpClient { ws, next_id: 0 };
    let created = cdp.call("Target.createTarget", serde_json::json!({ "url": "about:blank" }), None)?;
    let target_id = created.get("targetId").and_then(|v| v.as_str()).ok_or_else(|| "CDP 未返回 targetId".to_string())?.to_string();
    let attached = cdp.call("Target.attachToTarget", serde_json::json!({ "targetId": target_id, "flatten": true }), None)?;
    let session_id = attached.get("sessionId").and_then(|v| v.as_str()).ok_or_else(|| "CDP 未返回 sessionId".to_string())?.to_string();

    cdp.call("Page.enable", serde_json::json!({}), Some(&session_id))?;
    cdp.call("Network.enable", serde_json::json!({}), Some(&session_id))?;
    cdp.call("Page.navigate", serde_json::json!({ "url": target_url }), Some(&session_id))?;

    let mut delay = std::time::Duration::from_millis(150).min(poll_delay);
    for _ in 0..max_polls {
        let res = cdp.call("Network.getAllCookies", serde_json::json!({}), Some(&session_id))?;
        let jar = filter_xhh_cookies(&res);
        if jar.get("x_xhh_tokenid").map(|s| !s.is_empty()).unwrap_or(false) {
            return Ok(jar);
        }
        std::thread::sleep(delay);
        delay = (delay * 2).min(poll_delay);
    }
    Err("页面加载后仍未获取到 x_xhh_tokenid，请重试 login token".to_string())
}

pub fn http_get_json_loopback(port: u16, path: &str) -> Result<serde_json::Value, String> {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect_timeout(&format!("127.0.0.1:{}", port).parse().unwrap(), std::time::Duration::from_millis(500)).map_err(|e| format!("连接本地 CDP 端口失败: {}", e))?;
    stream.set_read_timeout(Some(std::time::Duration::from_millis(2500))).map_err(|e| e.to_string())?;
    write!(stream, "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n", path, port).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    'outer: loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let hdr = String::from_utf8_lossy(&buf[..pos]).to_string();
            for line in hdr.lines().skip(1) {
                if let Some((k, v)) = line.split_once(':') {
                    if k.eq_ignore_ascii_case("content-length") {
                        if let Ok(len) = v.trim().parse::<usize>() {
                            if buf.len() >= pos + 4 + len { break 'outer; }
                        }
                    }
                }
            }
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => break,
            Err(ref e) if e.kind() == std::io::ErrorKind::ConnectionReset && !buf.is_empty() => break,
            Err(e) => return Err(format!("读取本地 CDP 端口响应失败: {}", e)),
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or(("", text.as_ref()));
    let first_line = head.lines().next().unwrap_or("");
    let status_code = first_line.split_whitespace().nth(1).and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
    if status_code != 200 {
        return Err(format!("CDP loopback 返回非 200 状态码（HTTP {}）", status_code));
    }
    if body.trim().is_empty() {
        return Err(format!("空响应（头 {} 字节，总读 {} 字节）", head.len(), buf.len()));
    }
    serde_json::from_str(body).map_err(|e| format!("解析 JSON 失败 (head={}): {} | body[:80]={}", head.replace("\r\n", " "), e, crate::client::clip_chars(body, 80)))
}

pub fn login_token_sync(home: &Path) -> Result<CookieJar, String> {
    let browser = find_browser_executable().ok_or_else(|| {
        "未找到本机 Chrome 或 Edge。请安装 Edge/Chrome，或设置环境变量 XHH_BROWSER_PATH 指向浏览器可执行文件，或改用 xhh-cli login import-cookie --stdin 导入 cookie".to_string()
    })?;

    // Pick a free localhost port
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map_err(|e| format!("分配调试端口失败: {}", e))?
        .port();

    std::fs::create_dir_all(home).map_err(|e| format!("创建目录失败: {}", e))?;
    let profile_dir = home.join(format!(".chrome-tmp-profile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&profile_dir);
    std::fs::create_dir_all(&profile_dir).map_err(|e| format!("创建临时浏览器目录失败: {}", e))?;

    let child = std::process::Command::new(&browser)
        .args([
            "--headless=new",
            &format!("--remote-debugging-port={}", port),
            &format!("--user-data-dir={}", profile_dir.display()),
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-gpu",
            "about:blank",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("启动本机浏览器失败: {}", e))?;

    let _guard = BrowserGuard { child, profile_dir };

    let mut ws_url: Option<String> = None;
    let mut last_probe_err = String::new();
    let probe_deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut probes = 0usize;
    while std::time::Instant::now() < probe_deadline {
        probes += 1;
        match http_get_json_loopback(port, "/json/version") {
            Ok(resp) => {
                if let Some(u) = resp.get("webSocketDebuggerUrl").and_then(|v| v.as_str()) {
                    ws_url = Some(u.to_string());
                    break;
                } else {
                    last_probe_err = "响应缺少 webSocketDebuggerUrl".to_string();
                }
            }
            Err(e) => { last_probe_err = e; }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let ws_url = ws_url.ok_or_else(|| format!("浏览器 CDP 端口 {} 在 30 秒内（尝试 {} 次）未就绪，最后探测错误: {}", port, probes, last_probe_err))?;

    let token_jar = run_cdp_collect(&ws_url, "https://www.xiaoheihe.cn/app/bbs/home", 12, std::time::Duration::from_millis(1500))?;

    let mut local = load_store(home);
    merge_risk_token_preserving_login(&mut local, &token_jar);
    save_store(home, &local, None)?;
    Ok(local)
}




#[cfg(test)]
mod audit_loopback_tests {
    use std::io::Write;

    #[test]
    fn loopback_non_200_returns_err() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            if let Ok((mut s, _)) = l.accept() {
                let mut buf = [0u8; 512];
                let _ = std::io::Read::read(&mut s, &mut buf);
                let body = "{}";
                let resp = format!("HTTP/1.1 404 Not Found\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                let _ = s.write_all(resp.as_bytes());
            }
        });
        let res = super::http_get_json_loopback(port, "/json/version");
        let _ = h.join();
        assert!(res.is_err(), "expected Err on HTTP 404, got {:?}", res);
    }
}
