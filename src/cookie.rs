//! Cookie jar, credential persistence and secret redaction.

use std::path::{Path, PathBuf};

pub const LOGIN_COOKIE_NAMES: [&str; 9] = [
    "heybox_id",
    "user_heybox_id",
    "pkey",
    "user_pkey",
    "nickname",
    "user_nickname",
    "level",
    "avatar",
    "user_avatar",
];

#[derive(Debug, Clone, Default)]
pub struct CookieJar {
    pub pairs: Vec<(String, String)>,
}

impl CookieJar {
    pub fn parse(cookie_header: &str) -> Self {
        let mut jar = Self::default();
        for part in cookie_header.split(';') {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            let Some((name, value)) = p.split_once('=') else {
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            if name.is_empty() || value.is_empty() {
                continue;
            }
            jar.set(name, value);
        }
        jar
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.pairs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn set(&mut self, name: &str, value: &str) {
        if value.is_empty() {
            self.remove(name);
            return;
        }
        if let Some(slot) = self.pairs.iter_mut().find(|(k, _)| k == name) {
            slot.1 = value.to_string();
        } else {
            self.pairs.push((name.to_string(), value.to_string()));
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.pairs.retain(|(k, _)| k != name);
    }

    pub fn to_header(&self) -> String {
        self.pairs
            .iter()
            .map(|(k, v)| format!("{}={}", k, cookie_value_ascii(v)))
            .collect::<Vec<_>>()
            .join("; ")
    }

    pub fn has_user_pkey(&self) -> bool {
        self.get("user_pkey").map(|v| !v.is_empty()).unwrap_or(false)
    }

    pub fn absorb_set_cookie(&mut self, header_value: &str) {
        let first = match header_value.split_once(';') {
            Some((first, _)) => first,
            None => header_value,
        };
        let Some((name, value)) = first.split_once('=') else {
            return;
        };
        let name = name.trim();
        let value = value.trim();
        if name.is_empty() {
            return;
        }
        if value.is_empty() || self.wants_delete(header_value) {
            self.remove(name);
        } else {
            self.set(name, value);
        }
    }

    fn wants_delete(&self, full: &str) -> bool {
        for attr in full.split(';').skip(1) {
            let a = attr.trim();
            if let Some((k, v)) = a.split_once('=') {
                if k.trim().eq_ignore_ascii_case("max-age") {
                    if let Ok(n) = v.trim().parse::<i64>() {
                        if n <= 0 {
                            return true;
                        }
                    }
                } else if k.trim().eq_ignore_ascii_case("expires") {
                    let vs = v.trim();
                    let parsed = chrono::DateTime::parse_from_rfc2822(vs)
                        .or_else(|_| chrono::DateTime::parse_from_str(vs, "%a, %d %b %Y %H:%M:%S %Z"));
                    if let Ok(dt) = parsed {
                        if dt.with_timezone(&chrono::Utc) < chrono::Utc::now() {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn merge_from(&mut self, other: &CookieJar) {
        for (k, v) in &other.pairs {
            if !v.is_empty() {
                self.set(k, v);
            }
        }
    }
}

pub fn cookie_store_path(home: &Path) -> PathBuf {
    home.join("bin").join("cookies.json")
}

pub fn try_load_store(home: &Path) -> Result<CookieJar, String> {
    let path = cookie_store_path(home);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(CookieJar::default()),
        Err(e) => return Err(format!("读取凭据文件失败: {}", e)),
    };
    let val = serde_json::from_str::<serde_json::Value>(&text)
        .map_err(|e| format!("凭据文件已损坏，拒绝覆盖原文件，请备份后删除或重新登录 ({})", e))?;
    let cookie_str = val.get("cookie").and_then(|v| v.as_str()).unwrap_or("");
    let mut jar = CookieJar::parse(cookie_str);
    let json_pkey = val.get("pkey").and_then(|v| v.as_str()).unwrap_or("");
    if jar.get("user_pkey").map(|s| s.is_empty()).unwrap_or(true) && !json_pkey.is_empty() {
        jar.set("user_pkey", json_pkey);
    }
    Ok(jar)
}

pub fn load_store(home: &Path) -> CookieJar {
    try_load_store(home).unwrap_or_default()
}

/// Atomically write a private (0600 on Unix) file via tmp + rename, cleaning up
/// the tmp file on failure. Shared by cookie store and pending-login persistence.
pub fn atomic_write_private(path: &Path, text: &str, err_prefix: &str) -> Result<(), String> {
    static NEXT_TMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let tmp_name = format!(
        "{}.tmp-{}-{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("xhh"),
        std::process::id(),
        NEXT_TMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let tmp = path.with_file_name(tmp_name);
    if let Err(e) = std::fs::write(&tmp, text) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: 写入临时文件失败: {}", err_prefix, e));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    let mut last_err = None;
    for attempt in 0..20 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => { last_err = None; break; }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && attempt < 19 => {
                last_err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(e) => { last_err = Some(e); break; }
        }
    }
    if let Some(e) = last_err {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: 替换文件失败: {}", err_prefix, e));
    }
    Ok(())
}

pub fn save_store(home: &Path, jar: &CookieJar, meta: Option<&serde_json::Value>) -> Result<(), String> {
    let dir = home.join("bin");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建凭据目录失败: {}", e))?;
    let path = cookie_store_path(home);
    let existing_val = match std::fs::read_to_string(&path) {
        Ok(existing) => match serde_json::from_str::<serde_json::Value>(&existing) {
            Ok(v) => Some(v),
            Err(_) => return Err("凭据文件已损坏，拒绝覆盖原文件，请备份后删除或重新登录".to_string()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("读取凭据文件失败: {}", e)),
    };
    let pkey = jar
        .get("user_pkey")
        .filter(|s| !s.is_empty())
        .or_else(|| jar.get("pkey"))
        .unwrap_or("");
    let heybox_id = jar.get("heybox_id").unwrap_or("");
    let existing_ua = existing_val
        .as_ref()
        .and_then(|v| v.get("ua"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    let ua = meta
        .and_then(|m| m.get("ua"))
        .and_then(|v| v.as_str())
        .or(existing_ua)
        .unwrap_or(crate::client::USER_AGENT);
    let cookie_hdr = jar.to_header();
    if let Some(val) = &existing_val {
        let same = val.get("cookie").and_then(|v| v.as_str()) == Some(cookie_hdr.as_str())
            && val.get("pkey").and_then(|v| v.as_str()).unwrap_or("") == pkey
            && val.get("heybox_id").and_then(|v| v.as_str()).unwrap_or("") == heybox_id
            && val.get("ua").and_then(|v| v.as_str()).unwrap_or(ua) == ua;
        if same {
            return Ok(());
        }
    }
    let saved_at = chrono::Utc::now().timestamp();
    let out = serde_json::json!({
        "cookie": cookie_hdr,
        "pkey": pkey,
        "heybox_id": heybox_id,
        "ua": ua,
        "saved_at": saved_at,
    });
    let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
    atomic_write_private(&path, &text, "保存凭据失败")
}

pub fn clear_login(jar: &mut CookieJar, all: bool) {
    if all {
        jar.pairs.clear();
    } else {
        for name in LOGIN_COOKIE_NAMES {
            jar.remove(name);
        }
    }
}

/// Redact sensitive key/value pairs, JSON string values and mainland mobile numbers.
pub fn redact_secrets(text: &str) -> String {
    const KEYS: [&str; 15] = ["user_pkey", "x_xhh_tokenid", "phone_num", "tmpsecretkey", "tmpsecretid", "sessiontoken", "securitytoken", "authorization", "signature", "pkey", "phone", "code", "q-ak", "token", "secretkey"];
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < b.len() {
        let mut matched = false;
        if i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
            for key in KEYS {
                let kb = key.as_bytes();
                if i + kb.len() <= b.len() && text.as_bytes()[i..i + kb.len()].eq_ignore_ascii_case(kb) {
                    let mut j = i + kb.len();
                    while j < b.len() && (b[j] == b'"' || b[j] == b'\'' || b[j].is_ascii_whitespace()) {
                        j += 1;
                    }
                    if j + 3 <= b.len() && b[j..j + 3].eq_ignore_ascii_case(b"%3D") {
                        j += 3;
                    } else if j < b.len() && (b[j] == b'=' || b[j] == b':') {
                        j += 1;
                    } else {
                        continue;
                    }
                    while j < b.len() && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    let quote = if j < b.len() && (b[j] == b'"' || b[j] == b'\'') { Some(b[j]) } else { None };
                    let vstart = j;
                    if quote.is_some() {
                        j += 1; // 跳过起始引号，替换文本包含起始与闭合引号之间全部内容
                    }
                    if j + 7 <= b.len() && b[j..j + 7].eq_ignore_ascii_case(b"bearer ") {
                        j += 7;
                    }
                    while j < b.len() {
                        if quote.is_some() && b[j] == b'\\' {
                            // 跳过转义对（反斜杠 + 下一个完整 UTF-8 字符）
                            j += 1;
                            if j < b.len() {
                                j += text[j..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                            }
                            continue;
                        }
                        let ch = text[j..].chars().next().unwrap();
                        if let Some(q) = quote {
                            if b[j] == q {
                                break; // 闭合引号留给后续原文输出，保持 JSON 合法
                            }
                            if ch == '\n' || ch == '\r' {
                                break; // JSON 字符串内不允许裸换行，防止截断输入吞掉后续结构
                            }
                            j += ch.len_utf8();
                        } else {
                            if ch == '\\' && j + 1 < b.len() && (b[j + 1] == b'"' || b[j + 1] == b'\'') {
                                // 跳过 JSON 字符串内嵌的转义引号对，避免被误判为值结束引号
                                j += 2;
                                continue;
                            }
                            if ch == ';' || ch == '&' || ch.is_whitespace() || ch == '"' || ch == '\'' || ch == ',' || ch == '}' || ch == ']' {
                                break;
                            }
                            j += ch.len_utf8();
                        }
                    }
                    if j > vstart {
                        out.push_str(&text[i..vstart]);
                        if let Some(q) = quote {
                            out.push(q as char);
                        }
                        out.push_str("<redacted>");
                        i = j;
                        matched = true;
                    }
                }
                if matched {
                    break;
                }
            }
        }
        if !matched {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    mask_phone_numbers(&mask_xml_secrets(&out))
}

fn mask_xml_secrets(s: &str) -> String {
    // 纯字节 ASCII 大小写不敏感匹配，绝不使用 to_lowercase() 偏移原串（避免 İ 等字符改变字节长度）
    const TAGS: [&str; 10] = ["signature", "securitytoken", "secretid", "secretkey", "token", "authorization", "user_pkey", "x_xhh_tokenid", "pkey", "phone"];
    fn find_ci(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
        if from > hay.len() || needle.is_empty() || from + needle.len() > hay.len() { return None; }
        hay[from..].windows(needle.len()).position(|w| w.eq_ignore_ascii_case(needle)).map(|p| from + p)
    }
    let mut cur = s.as_bytes().to_vec();
    for tag in TAGS {
        let needle = format!("<{}", tag).into_bytes();
        let close_needle = format!("</{}", tag).into_bytes();
        let mut out: Vec<u8> = Vec::with_capacity(cur.len());
        let mut pos = 0;
        while pos < cur.len() {
            let Some(p) = find_ci(&cur, &needle, pos) else {
                out.extend_from_slice(&cur[pos..]);
                break;
            };
            let after = p + needle.len();
            if after >= cur.len() || !(cur[after] == b'>' || cur[after].is_ascii_whitespace()) {
                out.extend_from_slice(&cur[pos..after]);
                pos = after;
                continue;
            }
            // 开标签内遇到属性含 '>' 引号包裹的情况属极少数，保持简单查找 '>'，并保证 pos 对齐到字符边界
            let Some(rel_gt) = cur[after..].iter().position(|&b| b == b'>') else {
                out.extend_from_slice(&cur[pos..]);
                break;
            };
            let open_end = after + rel_gt + 1;
            out.extend_from_slice(&cur[pos..open_end]);
            if let Some(cpos) = find_ci(&cur, &close_needle, open_end) {
                out.extend_from_slice(b"<redacted>");
                let close_gt = cur[cpos..].iter().position(|&b| b == b'>').map(|g| cpos + g + 1).unwrap_or(cur.len());
                out.extend_from_slice(&cur[cpos..close_gt]);
                pos = close_gt;
            } else {
                out.extend_from_slice(b"<redacted>");
                pos = cur.len();
            }
        }
        // 保证输出仍是合法 UTF-8（仅替换了纯 ASCII 区间，原边界保留）
        cur = out;
    }
    String::from_utf8(cur).unwrap_or_default()
}

fn mask_phone_numbers(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < n {
        if chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_ascii_digit()) {
            let mut j = i;
            while j < n && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j - i == 11 && chars[i] == '1' && chars[i + 1] >= '3' && chars[i + 1] <= '9' {
                out.extend(&chars[i..i + 3]);
                out.push_str("****");
                out.extend(&chars[i + 7..j]);
            } else {
                out.extend(&chars[i..j]);
            }
            i = j;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn cookie_value_ascii(val: &str) -> String {
    let mut out = String::new();
    for b in val.as_bytes() {
        if b.is_ascii() && !b.is_ascii_whitespace() && !matches!(*b, b';' | b',' | b'"' | b'\\') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}
