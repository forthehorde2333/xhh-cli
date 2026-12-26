/// 去 HTML 标签 + 反转义常见 HTML 实体为纯文本（供评测/帖子正文解析共用）。
/// preserve_newlines=false 时把所有空白折叠为单个空格；true 时保留段落换行并逐行 trim。
fn strip_html_tags(s: &str, preserve_newlines: bool) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    let mut last_was_space = false;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if in_tag {
            if ch == '>' {
                in_tag = false;
                if preserve_newlines {
                    // 判断刚闭合的标签是否为换行标签
                    let mut k = i;
                    while k > 0 && chars[k] != '<' { k -= 1; }
                    let tag: String = chars[k + 1..i].iter().collect();
                    let t = tag.trim().to_ascii_lowercase();
                    let is_break = t == "br" || t == "br/" || t.starts_with("br ") || t == "/p" || t.starts_with("/p ")
                        || t == "/div" || t.starts_with("/div ") || t == "/li" || t.starts_with("/li ") || t == "/tr" || t.starts_with("/tr ")
                        || (t.starts_with("/h") && t.len() >= 3 && t.as_bytes()[2].is_ascii_digit() && (t.as_bytes()[2] as char) <= '6');
                    if is_break && !out.ends_with('\n') { out.push('\n'); }
                }
            }
            i += 1;
            continue;
        }
        if ch == '<' {
            let next = chars.get(i + 1).copied();
            let starts_tag = match next {
                Some(c) => c.is_ascii_alphabetic() || c == '/' || c == '!' || c == '?',
                None => false,
            };
            if starts_tag {
                in_tag = true;
                i += 1;
                continue;
            }
            // 字面量 '<' 按普通字符处理
            out.push('<');
            last_was_space = false;
            i += 1;
            continue;
        }
        if ch == '&' {
            let rest: String = chars[i..chars.len().min(i + 12)].iter().collect();
            let entities = [
                ("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""),
                ("&#39;", "'"), ("&apos;", "'"), ("&nbsp;", " "),
            ];
            let mut matched = false;
            for (ent, rep) in entities {
                if rest.starts_with(ent) {
                    out.push_str(rep);
                    i += ent.chars().count();
                    last_was_space = rep == " ";
                    matched = true;
                    break;
                }
            }
            if matched { continue; }
        }
        if preserve_newlines && (ch == '\n' || ch == '\r') {
            if ch == '\r' && i + 1 < chars.len() && chars[i + 1] == '\n' { i += 1; }
            if !out.ends_with('\n') { out.push('\n'); }
            last_was_space = true;
            i += 1;
            continue;
        }
        if ch.is_whitespace() {
            if preserve_newlines && out.ends_with('\n') {
                // 行首空白跳过
            } else if !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
        } else {
            out.push(ch);
            last_was_space = false;
        }
        i += 1;
    }
    if preserve_newlines {
        out.split('\n').map(|l| l.trim()).collect::<Vec<_>>().join("\n").trim().to_string()
    } else {
        out.trim().to_string()
    }
}

pub fn strip_html_basic(s: &str) -> String {
    strip_html_tags(s, false)
}

/// 保留段落换行的 HTML 转纯文本版本
pub fn html_to_plain_text(s: &str) -> String {
    strip_html_tags(s, true)
}

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PostImage {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PostContent {
    pub link_id: String,
    pub title: String,
    pub author: String,
    pub userid: String,
    pub kind: String,
    pub text: String,
    pub images: Vec<PostImage>,
    pub video: Option<serde_json::Value>,
    pub create_at: String,
    pub view_num: i64,
    pub comment_num: i64,
    pub like_num: i64,
    pub share_url: String,
}

pub fn extract_link_id(input: &str) -> Result<String, String> {
    let s = input.trim();
    if s.is_empty() { return Err("link_id 不能为空".to_string()); }
    if s.chars().all(|c| c.is_ascii_digit()) && s.parse::<u64>().map(|n| n > 0).unwrap_or(false) {
        return Ok(s.to_string());
    }
    // URL 形态：https://www.xiaoheihe.cn/app/bbs/link/12345?from=...
    // 从 URL path 提取：找 /link/ 后面的数字
    if let Some(pos) = s.find("/link/") {
        let tail = &s[pos + 6..];
        let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() { return Ok(digits); }
    }
    Err(format!("无法从输入解析帖子 link_id：{}", input))
}

pub fn extract_html_images(html: &str) -> Vec<(String, Option<u32>, Option<u32>)> {
    let mut res = Vec::new();
    let chars: Vec<char> = html.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' {
            let start = i + 1;
            let mut j = start;
            while j < chars.len() && chars[j] != '>' { j += 1; }
            if j >= chars.len() { break; }
            let tag: String = chars[start..j].iter().collect();
            if tag.starts_with("img") && (tag.len() == 3 || tag.as_bytes()[3] == b' ' || tag.as_bytes()[3] == b'/') {
                let attr = |name: &str| -> Option<String> {
                    let bytes = tag.as_bytes();
                    let mut i = 0usize;
                    while i < bytes.len() {
                        // skip whitespace and self-closing slash
                        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') { i += 1; }
                        if i >= bytes.len() { break; }
                        let ks = i;
                        while i < bytes.len() && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() && bytes[i] != b'/' { i += 1; }
                        let key = &tag[ks..i];
                        while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; }
                        if i >= bytes.len() || bytes[i] != b'=' {
                            // attribute without value
                            if key.eq_ignore_ascii_case(name) { return None; }
                            continue;
                        }
                        i += 1;
                        while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; }
                        if i >= bytes.len() { break; }
                        let val: String;
                        if bytes[i] == b'"' || bytes[i] == b'\'' {
                            let q = bytes[i];
                            i += 1;
                            let vs = i;
                            while i < bytes.len() && bytes[i] != q { i += 1; }
                            val = tag[vs..i].to_string();
                            if i < bytes.len() { i += 1; }
                        } else {
                            let vs = i;
                            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' { i += 1; }
                            val = tag[vs..i].to_string();
                        }
                        if key.eq_ignore_ascii_case(name) { return Some(val); }
                    }
                    None
                };
                if let Some(url) = attr("data-original").or_else(|| attr("src")) {
                    if url.starts_with("http") || url.starts_with("//") {
                        let full = if url.starts_with("//") { format!("https:{}", url) } else { url };
                        if !res.iter().any(|(u, _, _)| u == &full) {
                            res.push((full, attr("width").and_then(|w| w.parse().ok()), attr("height").and_then(|h| h.parse().ok())));
                        }
                    }
                }
            }
            i = j + 1;
        } else { i += 1; }
    }
    res
}

pub fn parse_post_content(link: &serde_json::Value, link_id: &str) -> PostContent {
    let title = link.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let text_val = link.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let mut text_parts: Vec<String> = Vec::new();
    let mut images: Vec<PostImage> = Vec::new();
    let mut add_image = |url: String, w: Option<u32>, h: Option<u32>| {
        if !images.iter().any(|im| im.url == url) {
            images.push(PostImage { url, width: w, height: h });
        }
    };
    let mut video = link.get("video").filter(|v| !v.is_null() && v.is_object()).cloned();
    if let Some(v) = &video {
        if video_url_from(v).is_none() { video = None; }
    }

    if let Ok(serde_json::Value::Array(blocks)) = serde_json::from_str::<serde_json::Value>(text_val) {
        for b in blocks {
            let btype = b.get("type").and_then(|t| t.as_str()).unwrap_or("");
            match btype {
                "text" => { if let Some(t) = b.get("text").and_then(|v| v.as_str()) { text_parts.push(t.to_string()); } }
                "html" => {
                    if let Some(h) = b.get("text").and_then(|v| v.as_str()) {
                        text_parts.push(html_to_plain_text(h));
                        for (u, w, hh) in extract_html_images(h) { add_image(u, w, hh); }
                    }
                }
                "img" | "image" => {
                    if let Some(u) = b.get("url").and_then(|v| v.as_str()) {
                        let w = b.get("width").and_then(|v| v.as_u64()).map(|x| x as u32);
                        let h = b.get("height").and_then(|v| v.as_u64()).map(|x| x as u32);
                        add_image(u.to_string(), w, h);
                    }
                }
                "video" => {
                    if video.is_none() { video = Some(b.clone()); }
                }
                _ => {
                    if let Some(t) = b.get("text").and_then(|v| v.as_str()) { text_parts.push(strip_html_basic(t)); }
                }
            }
        }
    } else {
        if !text_val.is_empty() {
            text_parts.push(html_to_plain_text(text_val));
            for (u, w, h) in extract_html_images(text_val) { add_image(u, w, h); }
        }
    }

    // 兜底 imgs（仅 images 为空时追加，见 spec 3.1 第 4 条）
    drop(add_image);
    if images.is_empty() {
        let mut push_fb = |u: String| {
            if !images.iter().any(|im| im.url == u) { images.push(PostImage { url: u, width: None, height: None }); }
        };
        if let Some(imgs) = link.get("imgs") {
            match imgs {
                serde_json::Value::Array(arr) => {
                    for it in arr {
                        if let Some(u) = it.as_str() { push_fb(u.to_string()); }
                        else if let Some(u) = it.get("url").and_then(|v| v.as_str()) { push_fb(u.to_string()); }
                    }
                }
                serde_json::Value::String(s) => {
                    for u in s.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()) { push_fb(u.to_string()); }
                }
                _ => {}
            }
        }
    }

    let has_video_flag = link.get("has_video").and_then(|v| v.as_i64()).unwrap_or(0) != 0
        || link.get("video").map(|v| v.is_object() || v.is_string()).unwrap_or(false);
    // 按 spec 3.1 统一规范为固定五键 {url, thumb, duration, width, height}
    if has_video_flag || video.is_some() {
        let vu = link.get("video_url").and_then(|v| v.as_str()).map(|s| s.to_string())
            .or_else(|| video.as_ref().and_then(video_url_from));
        if let Some(vu) = vu {
            let thumb = link.get("video_thumb").or_else(|| link.get("cover")).and_then(|x| x.as_str()).map(|s| s.to_string())
                .or_else(|| video.as_ref().and_then(|v| v.get("thumb").or_else(|| v.get("pic")).or_else(|| v.get("cover")).and_then(|x| x.as_str()).map(|s| s.to_string())));
            let dur = link.get("video_duration").and_then(|x| x.as_i64()).or_else(|| video.as_ref().and_then(|v| v.get("duration").and_then(|x| x.as_i64()))).unwrap_or(0);
            let vw = link.get("video_width").and_then(|x| x.as_i64()).or_else(|| video.as_ref().and_then(|v| v.get("width").and_then(|x| x.as_i64()))).unwrap_or(0);
            let vh = link.get("video_height").and_then(|x| x.as_i64()).or_else(|| video.as_ref().and_then(|v| v.get("height").and_then(|x| x.as_i64()))).unwrap_or(0);
            video = Some(serde_json::json!({"url": vu, "thumb": thumb, "duration": dur, "width": vw, "height": vh}));
        } else {
            video = None;
        }
    }
    let kind = if video.is_some() { "video".to_string() }
        else if !images.is_empty() { "image".to_string() }
        else { "text".to_string() };
    let mut text = text_parts.into_iter().filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join("\n");
    if text.trim().is_empty() {
        if let Some(desc) = link.get("description").and_then(|v| v.as_str()).map(html_to_plain_text).filter(|s| !s.trim().is_empty()) {
            text = format!("{}\n\n（提示：该帖子类型未下发完整正文 text，以上为摘要，完整内容可见 share_url）", desc);
        }
    }
    let ts = link.get("create_at").and_then(|v| v.as_i64()).unwrap_or(0);
    let create_at = if ts > 0 {
        chrono::DateTime::from_timestamp(ts, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
    } else { String::new() };

    let author = link.get("user").and_then(|u| u.get("username")).and_then(|v| v.as_str()).or_else(|| link.get("username").and_then(|v| v.as_str())).unwrap_or("").to_string();
    let id_of = |v: Option<&serde_json::Value>| -> String {
        match v {
            Some(serde_json::Value::String(s)) => s.trim().to_string(),
            Some(serde_json::Value::Number(n)) => n.to_string(),
            _ => String::new(),
        }
    };
    let top_uid = id_of(link.get("userid"));
    let userid = if !top_uid.is_empty() {
        top_uid
    } else {
        let u = id_of(link.get("user").and_then(|u| u.get("userid")));
        if !u.is_empty() { u } else { id_of(link.get("user").and_then(|u| u.get("user_id"))) }
    };
    let share_url = link.get("share_url").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let view_num = link.get("view_num").and_then(|v| v.as_i64()).or_else(|| link.get("click").and_then(|v| v.as_i64())).unwrap_or(0);
    let comment_num = link.get("comment_num").and_then(|v| v.as_i64()).unwrap_or(0);
    let like_num = link.get("link_award_num").and_then(|v| v.as_i64()).or_else(|| link.get("like_num").and_then(|v| v.as_i64())).or_else(|| link.get("up").and_then(|v| v.as_i64())).unwrap_or(0);
    PostContent { link_id: link_id.to_string(), title, author, userid, kind, text, images, video, create_at, view_num, comment_num, like_num, share_url }
}

fn video_url_from(v: &serde_json::Value) -> Option<String> {
    for k in ["url", "video_url", "play_url", "src"] {
        if let Some(s) = v.get(k).and_then(|x| x.as_str()) { if !s.is_empty() { return Some(s.to_string()); } }
    }
    None
}
