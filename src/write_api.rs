//! Interaction write APIs and pure form builders (phase 1).

use serde::Serialize;
use crate::client::{Client, ClientError};

#[derive(Debug)]
pub enum UploadError {
    Client(ClientError),
    Local(String),
}
impl std::fmt::Display for UploadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self { UploadError::Client(e) => write!(f, "{}", e), UploadError::Local(m) => write!(f, "{}", m) }
    }
}
impl UploadError {
    pub fn is_captcha(&self) -> bool { matches!(self, UploadError::Client(ClientError::CaptchaRequired(_))) }
    pub fn exit_code(&self) -> u32 {
        match self {
            UploadError::Client(e) => e.exit_code(),
            UploadError::Local(_) => 2,
        }
    }
}
impl From<String> for UploadError {
    fn from(s: String) -> Self { UploadError::Local(s) }
}
impl From<ClientError> for UploadError {
    fn from(e: ClientError) -> Self { UploadError::Client(e) }
}

#[derive(Debug, Clone, Serialize)]
pub struct WriteResult {
    pub action: String,
    pub dry_run: bool,
    pub ok: bool,
    pub link_id: Option<String>,
    pub comment_id: Option<String>,
    pub preview: serde_json::Value,
    pub msg: String,
}

pub fn parse_numeric_id(s: &str, field_name: &str) -> Result<String, String> {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        Ok(s.to_string())
    } else {
        Err(format!("{} 必须是纯数字 ID，收到 {:?}", field_name, s))
    }
}

pub fn comment_form(link_id: &str, text: &str, reply: &str, root: &str, imgs: &[String]) -> Result<Vec<(String, String)>, String> {
    parse_numeric_id(link_id, "link_id")?;
    if !reply.is_empty() && reply != "-1" { parse_numeric_id(reply, "reply_id")?; }
    if !root.is_empty() && root != "-1" { parse_numeric_id(root, "root_id")?; }
    if text.trim().is_empty() {
        return Err("评论内容不能为空".to_string());
    }
    let reply_v = if reply.trim().is_empty() { "-1" } else { reply };
    let root_v = if root.trim().is_empty() { "-1" } else { root };
    let mut out = vec![
        ("is_cy".to_string(), "0".to_string()),
        ("link_id".to_string(), link_id.to_string()),
        ("reply_id".to_string(), reply_v.to_string()),
        ("root_id".to_string(), root_v.to_string()),
        ("text".to_string(), text.to_string()),
    ];
    if !imgs.is_empty() {
        out.push(("imgs".to_string(), imgs.join(";")));
    }
    Ok(out)
}

pub fn favour_form(link_id: &str, favour_type: u32, on: bool, folder_id: Option<&str>) -> Vec<(String, String)> {
    let ft = if favour_type == 2 { "2" } else { "1" };
    let mut out = vec![
        ("favour_type".to_string(), ft.to_string()),
        ("link_id".to_string(), link_id.to_string()),
        ("favour".to_string(), if on { "1".into() } else { "0".into() }),
    ];
    if let Some(f) = folder_id.filter(|s| !s.trim().is_empty()) {
        out.push(("folder_id".to_string(), f.to_string()));
    }
    out
}

pub fn comment_support_form(comment_id: &str, link_id: Option<&str>) -> Vec<(String, String)> {
    let mut out = vec![("comment_id".to_string(), comment_id.to_string())];
    if let Some(l) = link_id.filter(|s| !s.trim().is_empty()) {
        out.push(("link_id".to_string(), l.to_string()));
    }
    out
}

pub const LINK_TAG: &str = "27";
pub const ENDPOINT_COMMENT: &str = "/bbs/app/comment/create";
pub const ENDPOINT_FAVOUR: &str = "/bbs/app/link/favour";
pub const ENDPOINT_COMMENT_SUPPORT: &str = "/bbs/app/comment/support";
pub const ENDPOINT_VOTE: &str = "/bbs/app/link/vote";
pub const ENDPOINT_COIN: &str = "/bbs/app/profile/award/link";
pub const ENDPOINT_POST: &str = "/bbs/app/api/link/post";
pub const ENDPOINT_UPLOAD_INFO: &str = "/bbs/app/api/qcloud/cos/upload/info/v2";
pub const ENDPOINT_UPLOAD_TOKEN: &str = "/bbs/app/api/qcloud/cos/upload/token/v2";
pub const ENDPOINT_UPLOAD_CALLBACK: &str = "/bbs/app/api/qcloud/cos/upload/callback/v2";

use hmac::{Hmac, KeyInit, Mac};
use sha1::{Digest, Sha1};
use std::path::Path;

pub fn image_mime(path: &Path) -> Result<&'static str, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => Ok("image/png"),
        "jpg" | "jpeg" => Ok("image/jpeg"),
        "gif" => Ok("image/gif"),
        "webp" => Ok("image/webp"),
        _ => Err(format!("不支持的图片格式 {:?}（支持 png/jpg/jpeg/gif/webp）", path.display())),
    }
}

pub fn image_dimensions(bytes: &[u8]) -> (u32, u32) {
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return (w, h);
    }
    if bytes.len() >= 10 && &bytes[0..3] == b"GIF" {
        let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
        let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
        return (w, h);
    }
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 4 <= bytes.len() {
            if bytes[i] != 0xFF { i += 1; continue; }
            while i < bytes.len() && bytes[i] == 0xFF { i += 1; }
            if i >= bytes.len() { break; }
            let marker = bytes[i];
            i += 1;
            if marker == 0xD8 || marker == 0xD9 || (0xD0..=0xD7).contains(&marker) { continue; }
            if i + 2 > bytes.len() { break; }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 { break; }
            if matches!(marker, 0xC0..=0xCF if marker != 0xC4 && marker != 0xC8 && marker != 0xCC) && i + 7 <= bytes.len() {
                let h = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                return (w, h);
            }
            i += seg_len;
        }
    }
    if bytes.len() >= 30 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        match &bytes[12..16] {
            b"VP8X" => {
                let w = 1 + (bytes[24] as u32 | ((bytes[25] as u32) << 8) | ((bytes[26] as u32) << 16));
                let h = 1 + (bytes[27] as u32 | ((bytes[28] as u32) << 8) | ((bytes[29] as u32) << 16));
                return (w, h);
            }
            b"VP8 " => {
                const VP8_START_CODE: [u8; 3] = [0x9d, 0x01, 0x2a];
                if bytes.len() >= 30 && bytes[23..26] == VP8_START_CODE {
                    let w = u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3fff;
                    let h = u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3fff;
                    return (w as u32, h as u32);
                }
            }
            b"VP8L" if bytes.len() >= 25 && bytes[20] == 0x2f /* VP8L signature */ => {
                let b0 = bytes[21] as u32;
                let b1 = bytes[22] as u32;
                let b2 = bytes[23] as u32;
                let b3 = bytes[24] as u32;
                let w = 1 + ((b1 & 0x3F) << 8 | b0);
                let h = 1 + (((b3 & 0x0F) << 10) | (b2 << 2) | (b1 >> 6));
                return (w, h);
            }
            _ => {}
        }
    }
    (0, 0)
}

fn hmac_sha1_hex(key: &[u8], msg: &[u8]) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(key).expect("hmac key");
    mac.update(msg);
    mac.finalize().into_bytes().iter().map(|b| format!("{:02x}", b)).collect()
}

fn cos_sign_key_hex(secret_key: &str, sign_time: &str) -> String {
    hmac_sha1_hex(secret_key.as_bytes(), sign_time.as_bytes())
}

pub fn cos_authorization(sign_key_secret: &str, sign_time: &str, host: &str, uri: &str, secret_id: &str) -> String {
    let sign_key_hex = cos_sign_key_hex(sign_key_secret, sign_time);
    let http_string = format!("put\n{}\n\nhost={}\n", uri, host);
    let mut hasher = Sha1::new();
    hasher.update(http_string.as_bytes());
    let http_sha1: String = hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect();
    let string_to_sign = format!("sha1\n{}\n{}\n", sign_time, http_sha1);
    let signature = hmac_sha1_hex(sign_key_hex.as_bytes(), string_to_sign.as_bytes());
    format!(
        "q-sign-algorithm=sha1&q-ak={}&q-sign-time={}&q-key-time={}&q-header-list=host&q-url-param-list=&q-signature={}",
        secret_id, sign_time, sign_time, signature
    )
}

pub fn cos_put_url(bucket: &str, region: &str, key: &str) -> String {
    let uri = if key.starts_with('/') { key.to_string() } else { format!("/{}", key) };
    format!("https://{}.cos.{}.myqcloud.com{}", bucket, region, uri)
}

fn extract_credentials(res: &serde_json::Value) -> Result<(String, String, String, String, String), UploadError> {
    let cred = res.get("credentials").ok_or_else(|| UploadError::from(ClientError::Business("upload_token 响应缺少 credentials".to_string())))?;
    let sid = cred.get("tmpSecretId").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let skey = cred.get("tmpSecretKey").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let token = cred.get("sessionToken").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let parse_ts = |v: Option<&serde_json::Value>, fallback: i64| -> Result<String, UploadError> {
        match v {
            None => Ok(fallback.to_string()),
            Some(serde_json::Value::Null) => Ok(fallback.to_string()),
            Some(serde_json::Value::String(s)) => {
                let t = s.trim();
                if t.is_empty() || t.parse::<u64>().is_err() {
                    return Err(UploadError::from(ClientError::Business("upload_token credentials 时间戳格式异常".to_string())));
                }
                Ok(t.to_string())
            }
            Some(serde_json::Value::Number(n)) => Ok(n.to_string()),
            Some(_) => Err(UploadError::from(ClientError::Business("upload_token credentials 时间戳格式异常".to_string()))),
        }
    };
    let st = parse_ts(res.get("startTime"), chrono::Utc::now().timestamp() - 60)?;
    let et = parse_ts(res.get("expiredTime"), chrono::Utc::now().timestamp() + 3600)?;
    if sid.is_empty() || skey.is_empty() || token.is_empty() {
        return Err(UploadError::from(ClientError::Business("upload_token credentials 字段不完整".to_string())));
    }
    Ok((sid, skey, token, st, et))
}

pub async fn upload_one(client: &Client, path: &Path, cos_endpoint_override: Option<&str>) -> Result<String, UploadError> {
    let (bytes, mime, w, h) = read_local_image(path).map_err(UploadError::Local)?;
    upload_one_with_data(client, path, &bytes, mime, w, h, cos_endpoint_override).await
}

pub(crate) fn check_image_magic(mime: &str, bytes: &[u8]) -> bool {
    match mime {
        "image/png" => bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
        "image/jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "image/gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "image/webp" => bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        _ => false,
    }
}

pub fn read_local_image(path: &Path) -> Result<(Vec<u8>, &'static str, u32, u32), String> {
    let mime = image_mime(path)?;
    let meta = std::fs::metadata(path).map_err(|e| format!("图片文件不存在或无法读取: {} ({})", path.display(), e))?;
    let size = meta.len();
    if size == 0 {
        return Err(format!("图片文件为空（0 字节）: {}", path.display()));
    }
    if size > 20 * 1024 * 1024 {
        return Err(format!("图片超过 20MB 上限: {}", path.display()));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("读取图片失败: {}", crate::cookie::redact_secrets(&e.to_string())))?;
    if !check_image_magic(mime, &bytes) {
        return Err(format!("文件内容不是有效的 {} 图片: {}", mime, path.display()));
    }
    let (w, h) = image_dimensions(&bytes);
    Ok((bytes, mime, w, h))
}

pub fn inspect_local_image_meta(path: &Path) -> Result<(String, u32, u32), String> {
    let (_bytes, mime, w, h) = read_local_image(path)?;
    Ok((mime.to_string(), w, h))
}

pub async fn upload_one_with_data(client: &Client, path: &Path, bytes: &[u8], mime: &str, w: u32, h: u32, cos_endpoint_override: Option<&str>) -> Result<String, UploadError> {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("image.png").to_string();
    let file_infos = serde_json::json!([{
        "name": name, "mimetype": mime, "fsize": bytes.len(),
        "width": w, "height": h, "duration": 0
    }]).to_string();
    let info_form = vec![
        ("file_infos".to_string(), file_infos),
        ("scope".to_string(), "bbs".to_string()),
        ("need_cache".to_string(), "0".to_string()),
    ];
    let info = client.post_form(ENDPOINT_UPLOAD_INFO, &[], &info_form).await?;
    let keys = info.get("keys").and_then(|v| v.as_array()).ok_or_else(|| UploadError::from(ClientError::Business("upload_info 响应缺少 keys".to_string())))?.clone();
    if !keys.first().and_then(|k| k.as_str()).map(|s| !s.is_empty()).unwrap_or(false) {
        return Err(UploadError::from(ClientError::Business("upload_info 返回的 keys 为空".to_string())));
    }
    let region = info.get("region").and_then(|v| v.as_str()).unwrap_or("ap-shanghai").to_string();
    let bucket = info.get("bucket").and_then(|v| v.as_str()).ok_or_else(|| UploadError::from(ClientError::Business("upload_info 响应缺少 bucket".to_string())))?.to_string();

    let mimetypes: Vec<&str> = keys.iter().map(|_| mime).collect();
    let tok_form = vec![
        ("bucket".to_string(), bucket.clone()),
        ("keys".to_string(), serde_json::Value::Array(keys.clone()).to_string()),
        ("mimetypes".to_string(), serde_json::to_string(&mimetypes).map_err(|e| UploadError::from(ClientError::Business(e.to_string())))?),
    ];
    let tok = client.post_form(ENDPOINT_UPLOAD_TOKEN, &[], &tok_form).await.map_err(UploadError::Client)?;
    let (sid, skey, token, st, et) = extract_credentials(&tok)?;
    let sign_time = format!("{};{}", st, et);

    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(120)).build().map_err(|e| UploadError::from(ClientError::Business(e.to_string())))?;
    for key_val in &keys {
        let key = key_val.as_str().unwrap_or("");
        let uri = if key.starts_with('/') { key.to_string() } else { format!("/{}", key) };
        let (put_url, host) = if let Some(ov) = cos_endpoint_override {
            (format!("{}{}", ov.trim_end_matches('/'), uri), url_host(ov))
        } else {
            (cos_put_url(&bucket, &region, key), format!("{}.cos.{}.myqcloud.com", bucket, region))
        };
        let auth = cos_authorization(&skey, &sign_time, &host, &uri, &sid);
        let resp = http.put(&put_url)
            .header("Content-Type", mime)
            .header("Authorization", auth)
            .header("x-cos-security-token", &token)
            .body(bytes.to_vec())
            .send().await.map_err(|e| UploadError::Client(ClientError::Network(format!("COS PUT 网络失败: {}", crate::cookie::redact_secrets(&e.to_string())))))?;
        if !resp.status().is_success() {
            let code = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(UploadError::Client(ClientError::Network(format!("COS PUT 失败 HTTP {}: {}", code, crate::cookie::redact_secrets(&body.chars().take(200).collect::<String>())))));
        }
    }

    let cb_form = vec![
        ("is_finished".to_string(), "True".to_string()),
        ("keys".to_string(), serde_json::Value::Array(keys.clone()).to_string()),
    ];
    let cb = client.post_form(ENDPOINT_UPLOAD_CALLBACK, &[], &cb_form).await.map_err(UploadError::Client)?;
    cb.get("preview_urls").and_then(|v| v.as_array()).and_then(|a| a.first()).and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| UploadError::Client(ClientError::Business("upload_callback 未返回 preview_urls[0]".to_string())))
}

fn url_host(base: &str) -> String {
    let s = base.split_once("://").map(|(_, r)| r).unwrap_or(base);
    s.split('/').next().unwrap_or(s).to_string()
}

pub fn parse_topic_ids(raw: &[String]) -> Result<String, String> {
    let mut out: Vec<String> = Vec::new();
    for item in raw {
        for seg in item.split(',') {
            let t = seg.trim();
            if t.is_empty() { continue; }
            parse_numeric_id(t, "topic_id")?;
            if !out.iter().any(|x| x == t) { out.push(t.to_string()); }
        }
    }
    Ok(out.join(","))
}

pub fn post_form_payload(
    title: &str,
    body_text: &str,
    topic_ids: &[String],
    uploaded: &[(String, u32, u32)],
) -> Result<Vec<(String, String)>, String> {
    let link_tag = LINK_TAG;
    let title_t = title.trim();
    if title_t.is_empty() { return Err("帖子标题不能为空".to_string()); }
    if body_text.trim().is_empty() { return Err("帖子正文不能为空".to_string()); }
    let topic_str = parse_topic_ids(topic_ids)?;
    let mut blocks = vec![serde_json::json!({"type":"text","text":body_text})];
    for (u, w, h) in uploaded {
        blocks.push(serde_json::json!({"type":"img","url":u,"width":w,"height":h}));
    }
    let plain: String = body_text.split_whitespace().collect::<Vec<_>>().join(" ");
    let desc: String = if plain.is_empty() { title_t.chars().take(100).collect() } else { plain.chars().take(100).collect() };
    let words_count = body_text.chars().count().to_string();
    let text_json = serde_json::to_string(&blocks).map_err(|e| e.to_string())?;
    Ok(vec![
        ("link_tag".to_string(), link_tag.to_string()),
        ("text".to_string(), text_json),
        ("title".to_string(), title_t.to_string()),
        ("desc".to_string(), desc),
        ("words_count".to_string(), words_count),
        ("topic_ids".to_string(), topic_str),
        ("hashtags".to_string(), "[]".to_string()),
        ("schedule_ts".to_string(), "0".to_string()),
        ("view_limit".to_string(), "1".to_string()),
        ("post_type".to_string(), "1".to_string()),
        ("original".to_string(), "1".to_string()),
        ("declaration".to_string(), "0".to_string()),
    ])
}

pub async fn get_post_limits(client: &Client) -> Result<serde_json::Value, ClientError> {
    client.get_json_typed("/bbs/app/profile/post/limits", &[]).await
}

/// 发帖前按 post/limits 校验权限与标题/正文/图片数量额度（未返回的字段视为不限制）。
pub fn check_post_limits_with_count(limits: &serde_json::Value, title: &str, word_count: usize, img_count: usize) -> Result<(), String> {
    if limits.get("can_post_link").and_then(|v| v.as_bool()) == Some(false) {
        return Err(format!("当前账号无发帖权限（can_post_link=false）{}", limits.get("post_ban_reason").and_then(|v| v.as_str()).map(|r| format!("：{}", r)).unwrap_or_default()));
    }
    let read_u64 = |keys: &[&str]| -> Option<u64> {
        keys.iter().find_map(|k| limits.get(*k).and_then(|v| v.as_u64()))
    };
    if let Some(max_title) = read_u64(&["max_title_len", "max_title_words"]) {
        let n = title.chars().count() as u64;
        if max_title > 0 && n > max_title {
            return Err(format!("标题 {} 字超出限额 {} 字", n, max_title));
        }
    }
    if let Some(max_words) = read_u64(&["max_words", "max_content_len"]) {
        let n = word_count as u64;
        if max_words > 0 && n > max_words {
            return Err(format!("正文 {} 字超出限额 {} 字", n, max_words));
        }
    }
    if let Some(max_img) = read_u64(&["max_image_num", "max_img_num"]) {
        if max_img > 0 && (img_count as u64) > max_img {
            return Err(format!("图片 {} 张超出限额 {} 张", img_count, max_img));
        }
    }
    Ok(())
}

pub fn check_post_limits(limits: &serde_json::Value, title: &str, text: &str, img_count: usize) -> Result<(), String> {
    check_post_limits_with_count(limits, title, text.chars().count(), img_count)
}

pub fn parse_opt_ids(raw: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for seg in raw.split(',') {
        let t = seg.trim();
        if t.is_empty() { continue; }
        parse_numeric_id(t, "opt_id")?;
        if !out.iter().any(|x| x == t) { out.push(t.to_string()); }
    }
    if out.is_empty() { return Err("options 至少需要一个有效选项 ID".to_string()); }
    Ok(out)
}

pub fn vote_form(link_id: &str, opt_ids: &[String]) -> Result<Vec<(String, String)>, String> {
    parse_numeric_id(link_id, "link_id")?;
    if opt_ids.is_empty() { return Err("options 不能为空".to_string()); }
    for o in opt_ids { parse_numeric_id(o, "opt_id")?; }
    Ok(vec![
        ("link_id".to_string(), link_id.to_string()),
        ("opt_ids".to_string(), opt_ids.join(",")),
        ("target".to_string(), "auto".to_string()),
    ])
}

pub fn coin_form(link_id: &str, award: bool) -> Result<Vec<(String, String)>, String> {
    parse_numeric_id(link_id, "link_id")?;
    Ok(vec![
        ("link_id".to_string(), link_id.to_string()),
        ("award_type".to_string(), if award { "1".into() } else { "0".into() }),
        ("target".to_string(), "heybox_app".to_string()),
    ])
}

pub async fn rehost_external_image(client: &Client, url: &str) -> Result<String, UploadError> {
    let form = vec![("url".to_string(), url.to_string())];
    let res = client.post_form("/bbs/app/api/qcloud/cos/copy/image/by/url", &[], &form).await?;
    let u = res.get("url").and_then(|v| v.as_str())
        .or_else(|| res.get("preview_url").and_then(|v| v.as_str()))
        .or_else(|| res.get("preview_urls").and_then(|v| v.as_array()).and_then(|a| a.first()).and_then(|x| x.as_str()))
        .ok_or_else(|| UploadError::from(ClientError::Business("外链转存接口未返回图片 URL".to_string())))?;
    Ok(u.to_string())
}
