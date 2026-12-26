use crate::post_content::strip_html_basic;
use std::path::{Path, PathBuf};

pub const LOCAL_IMG_PLACEHOLDER_PREFIX: &str = "__LOCAL_PLACEHOLDER_";

pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn resolve_local_path(url: &str, base_dir: &Path) -> PathBuf {
    let stripped = url.strip_prefix("file://").unwrap_or(url);
    let p = Path::new(stripped);
    if p.is_absolute() { p.to_path_buf() } else { base_dir.join(p) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageUrlKind {
    Http,
    File,
    LocalPath,
    Unsupported,
}

/// 图片 URL 四态分类：http(s) 外链、file://、无协议头本地路径、其他不支持协议（ftp:// 等）。
pub fn image_url_kind(url: &str) -> ImageUrlKind {
    let u = url.trim();
    if u.starts_with("http://") || u.starts_with("https://") {
        return ImageUrlKind::Http;
    }
    if u.starts_with("file://") {
        return ImageUrlKind::File;
    }
    if let Some(pos) = u.find("://") {
        let scheme = &u[..pos];
        if scheme.is_empty() {
            return ImageUrlKind::LocalPath;
        }
        if scheme.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.') {
            return ImageUrlKind::Unsupported;
        }
        return ImageUrlKind::LocalPath;
    }
    // Windows 盘符路径（C:\...）不是协议
    let bytes = u.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return ImageUrlKind::LocalPath;
    }
    ImageUrlKind::LocalPath
}

/// 是否本地路径图片（不含 file://；渲染器对本地图另判 LocalPath | File）。
pub fn is_local_image_url(url: &str) -> bool {
    matches!(image_url_kind(url), ImageUrlKind::LocalPath)
}

/// 围栏行判定：以三个反引号或三个波浪号开头即视为围栏行（开/关翻转）。
pub fn fence_line(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

pub fn validate_local_image_for_md(path: &Path) -> Result<(Vec<u8>, String, u32, u32), String> {
    let (bytes, mime, w, h) = crate::write_api::read_local_image(path)?;
    Ok((bytes, mime.to_string(), w, h))
}

pub fn validate_local_image_bytes(path: &Path, size_opt: Option<u64>) -> Result<(Vec<u8>, String, u32, u32), String> {
    if let Some(size) = size_opt {
        if size == 0 { return Err(format!("图片文件为空（0 字节）: {}", path.display())); }
        if size > 20 * 1024 * 1024 { return Err(format!("图片超过 20MB 上限: {}", path.display())); }
    }
    validate_local_image_for_md(path)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LocalImageInfo {
    pub index: usize,
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub mime: String,
    #[serde(skip)]
    pub bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct MarkdownRender {
    pub html: String,
    pub plain_text: String,
    pub local_images: Vec<LocalImageInfo>,
    pub external_images: Vec<String>,
    pub local_image_errors: Vec<String>,
}

struct RenderCtx {
    base_dir: PathBuf,
    local_images: Vec<LocalImageInfo>,
    local_paths: Vec<PathBuf>,
    external_images: Vec<String>,
    local_image_errors: Vec<String>,
}

fn render_inline(s: &str, ctx: &mut RenderCtx, out_text: &mut String, allow_imgs: bool) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut html = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == char::from(96) {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != char::from(96) { j += 1; }
            if j < chars.len() {
                let inner: String = chars[i + 1..j].iter().collect();
                out_text.push_str(&inner);
                html.push_str(&format!("<code>{}</code>", html_escape(&inner)));
                i = j + 1;
                continue;
            }
        }
        // bold: **...** (may contain image syntax)
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            let mut j = i + 2;
            while j + 1 < chars.len() && !(chars[j] == '*' && chars[j + 1] == '*') { j += 1; }
            if j + 1 < chars.len() {
                let inner: String = chars[i + 2..j].iter().collect();
                let mut d2 = String::new();
                let inner_html = render_inline(&inner, ctx, &mut d2, allow_imgs);
                out_text.push_str(&d2);
                html.push_str(&format!("<strong>{}</strong>", inner_html));
                i = j + 2;
                continue;
            }
        }
        let is_img = chars[i] == '!' && i + 1 < chars.len() && chars[i + 1] == '[';
        if is_img || chars[i] == '[' {
            let lb = if is_img { i + 1 } else { i };
            let mut close_lb = None;
            let mut j = lb + 1;
            let mut depth = 1usize;
            while j < chars.len() {
                if chars[j] == '[' { depth += 1; }
                else if chars[j] == ']' {
                    depth -= 1;
                    if depth == 0 { close_lb = Some(j); break; }
                }
                j += 1;
            }
            if let Some(cb) = close_lb {
                if cb + 1 < chars.len() && chars[cb + 1] == '(' {
                    let mut close_paren = None;
                    let mut k = cb + 2;
                    while k < chars.len() {
                        if chars[k] == ')' { close_paren = Some(k); break; }
                        k += 1;
                    }
                    if let Some(cp) = close_paren {
                        let label: String = chars[lb + 1..cb].iter().collect();
                        let url: String = chars[cb + 2..cp].iter().collect::<String>().trim().to_string();
                        if is_img {
                            html.push_str(&render_image(&label, &url, ctx, out_text, allow_imgs));
                        } else if url.starts_with("http://") || url.starts_with("https://") {
                            out_text.push_str(&label);
                            out_text.push_str(&format!("({})", url));
                            let mut dummy = String::new();
                            let inner_html = if label.starts_with("![") {
                                // nested image inside link: [![alt](img)](link)
                                render_inline(&label, ctx, &mut dummy, allow_imgs)
                            } else {
                                render_inline(&label, ctx, &mut dummy, false)
                            };
                            html.push_str(&format!("<a href=\"{}\">{}</a>", html_escape(&url), inner_html));
                        } else if label.starts_with("![") {
                            // nested image with non-http link: render image, keep label text
                            let inner_html = render_inline(&label, ctx, out_text, allow_imgs);
                            html.push_str(&inner_html);
                        } else {
                            html.push_str(&html_escape(&label));
                            out_text.push_str(&label);
                        }
                        i = cp + 1;
                        continue;
                    }
                }
            }
        }
        if chars[i] == '*' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '*' { j += 1; }
            if j < chars.len() {
                let inner: String = chars[i + 1..j].iter().collect();
                let mut d2 = String::new();
                let inner_html = render_inline(&inner, ctx, &mut d2, allow_imgs);
                out_text.push_str(&d2);
                html.push_str(&format!("<i>{}</i>", inner_html));
                i = j + 1;
                continue;
            }
        }
        let c = chars[i];
        html.push_str(&html_escape(&c.to_string()));
        out_text.push(c);
        i += 1;
    }
    html
}

fn render_image(label: &str, url: &str, ctx: &mut RenderCtx, out_text: &mut String, allow_imgs: bool) -> String {
    if matches!(image_url_kind(url), ImageUrlKind::Unsupported) {
        let raw_md = format!("![{}]({})", label, url);
        out_text.push_str(&raw_md);
        return html_escape(&raw_md);
    }
    if matches!(image_url_kind(url), ImageUrlKind::LocalPath | ImageUrlKind::File) {
        if !allow_imgs {
            let raw_md = format!("![{}]({})", label, url);
            out_text.push_str(&raw_md);
            return html_escape(&raw_md);
        }
        let resolved = resolve_local_path(url, &ctx.base_dir);
        let canon = std::fs::canonicalize(&resolved).unwrap_or(resolved.clone());
        let idx = if let Some(pos) = ctx.local_paths.iter().position(|p| *p == canon) { pos }
        else {
            let idx = ctx.local_images.len();
            let mut w = 0; let mut h = 0; let mut mime = String::from("image/png");
            let mut bytes: Option<Vec<u8>> = None;
            match crate::write_api::read_local_image(&canon) {
                Ok((b, m, iw, ih)) => { mime = m.to_string(); w = iw; h = ih; bytes = Some(b); }
                Err(e) => { ctx.local_image_errors.push(e); }
            }
            ctx.local_images.push(LocalImageInfo { index: idx, path: canon.clone(), width: w, height: h, mime, bytes });
            ctx.local_paths.push(canon);
            idx
        };
        let mut w = 0; let mut h = 0;
        for li in &ctx.local_images { if li.index == idx { w = li.width; h = li.height; } }
        let ph = format!("{}{}__", LOCAL_IMG_PLACEHOLDER_PREFIX, idx);
        out_text.push_str(&format!("[图片:{}] ", label));
        return format!("<img src=\"{}\" data-original=\"{}\" data-type=\"image\" data-width=\"{}\" data-height=\"{}\">", ph, ph, w, h);
    }
    if allow_imgs { ctx.external_images.push(url.to_string()); }
    let u = html_escape(url);
    out_text.push_str(&format!("[图片:{}] ", label));
    format!("<img src=\"{}\" data-original=\"{}\" data-type=\"image\">", u, u)
}

pub fn render_markdown(md: &str, base_dir: &Path) -> MarkdownRender {
    let mut ctx = RenderCtx { base_dir: base_dir.to_path_buf(), local_images: Vec::new(), local_paths: Vec::new(), external_images: Vec::new(), local_image_errors: Vec::new() };
    let mut html_blocks: Vec<String> = Vec::new();
    let mut plain_blocks: Vec<String> = Vec::new();
    let mut para_lines: Vec<String> = Vec::new();
    let mut list_items: Vec<String> = Vec::new();
    let mut quote_lines: Vec<String> = Vec::new();
    let mut code_lines: Vec<String> = Vec::new();
    let mut in_code = false;

    fn flush(kind: &str, lines: &mut Vec<String>, ctx: &mut RenderCtx, hb: &mut Vec<String>, pb: &mut Vec<String>) {
        if lines.is_empty() { return; }
        let mut plains: Vec<String> = Vec::new();
        match kind {
            "p" => {
                let rendered: Vec<String> = lines.iter().map(|l| { let mut sp = String::new(); let h = render_inline(l, ctx, &mut sp, true); plains.push(sp); h }).collect();
                hb.push(format!("<p>{}</p>", rendered.join("<br>")));
            }
            "li" => {
                let items: Vec<String> = lines.iter().map(|l| { let mut sp = String::new(); format!("<li>{}</li>", render_inline(l, ctx, &mut sp, true)) }).collect();
                for l in lines.iter() { let mut sp = String::new(); render_inline(l, ctx, &mut sp, true); plains.push(sp); }
                hb.push(format!("<ul>{}</ul>", items.join("")));
            }
            "q" => {
                let rendered: Vec<String> = lines.iter().map(|l| { let mut sp = String::new(); let h = render_inline(l, ctx, &mut sp, true); plains.push(sp); h }).collect();
                hb.push(format!("<blockquote><p>{}</p></blockquote>", rendered.join("<br>")));
            }
            _ => {}
        }
        pb.push(plains.join(" "));
        lines.clear();
    }

    for raw_line in md.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();
        if fence_line(line) {
            if in_code {
                hb_push_code(&code_lines, &mut html_blocks, &mut plain_blocks);
                code_lines.clear();
                in_code = false;
            } else {
                flush("p", &mut para_lines, &mut ctx, &mut html_blocks, &mut plain_blocks);
                flush("li", &mut list_items, &mut ctx, &mut html_blocks, &mut plain_blocks);
                flush("q", &mut quote_lines, &mut ctx, &mut html_blocks, &mut plain_blocks);
                in_code = true;
            }
            continue;
        }
        if in_code { code_lines.push(line.to_string()); continue; }
        if trimmed.is_empty() {
            flush("p", &mut para_lines, &mut ctx, &mut html_blocks, &mut plain_blocks);
            flush("li", &mut list_items, &mut ctx, &mut html_blocks, &mut plain_blocks);
            flush("q", &mut quote_lines, &mut ctx, &mut html_blocks, &mut plain_blocks);
            continue;
        }
        if trimmed.starts_with('#') {
            let hashes = trimmed.chars().take_while(|&c| c == '#').count();
            if (1..=6).contains(&hashes) && trimmed.chars().nth(hashes) == Some(' ') {
                flush("p", &mut para_lines, &mut ctx, &mut html_blocks, &mut plain_blocks);
                flush("li", &mut list_items, &mut ctx, &mut html_blocks, &mut plain_blocks);
                flush("q", &mut quote_lines, &mut ctx, &mut html_blocks, &mut plain_blocks);
                let content = trimmed[hashes + 1..].to_string();
                let mut p = String::new();
                html_blocks.push(format!("<h{}>{}</h{}>", hashes, render_inline(&content, &mut ctx, &mut p, true), hashes));
                plain_blocks.push(p);
                continue;
            }
        }
        if let Some(q) = trimmed.strip_prefix('>') {
            flush("p", &mut para_lines, &mut ctx, &mut html_blocks, &mut plain_blocks);
            flush("li", &mut list_items, &mut ctx, &mut html_blocks, &mut plain_blocks);
            quote_lines.push(q.trim_start().to_string());
            continue;
        } else { flush("q", &mut quote_lines, &mut ctx, &mut html_blocks, &mut plain_blocks); }
        if let Some(li) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            flush("p", &mut para_lines, &mut ctx, &mut html_blocks, &mut plain_blocks);
            list_items.push(li.to_string());
            continue;
        } else { flush("li", &mut list_items, &mut ctx, &mut html_blocks, &mut plain_blocks); }
        para_lines.push(trimmed.to_string());
    }
    if in_code { hb_push_code(&code_lines, &mut html_blocks, &mut plain_blocks); }
    flush("p", &mut para_lines, &mut ctx, &mut html_blocks, &mut plain_blocks);
    flush("li", &mut list_items, &mut ctx, &mut html_blocks, &mut plain_blocks);
    flush("q", &mut quote_lines, &mut ctx, &mut html_blocks, &mut plain_blocks);

    MarkdownRender { html: html_blocks.join("\n"), plain_text: strip_html_basic(&plain_blocks.join(" ")), local_images: ctx.local_images, external_images: ctx.external_images, local_image_errors: ctx.local_image_errors }
}

fn hb_push_code(code_lines: &[String], hb: &mut Vec<String>, pb: &mut Vec<String>) {
    hb.push(format!("<pre><code>{}</code></pre>", html_escape(&code_lines.join("\n"))));
    pb.push(code_lines.join("\n"));
}

fn html_unescape_attr(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(rest) = s.get(i..) {
                let matched: Option<(&str, &str)> = [
                    ("&amp;", "&"),
                    ("&quot;", "\""),
                    ("&#39;", "'"),
                    ("&lt;", "<"),
                    ("&gt;", ">"),
                ]
                .iter()
                .find(|(pat, _)| rest.starts_with(pat))
                .map(|(p, r)| (*p, *r));
                if let Some((pat, rep)) = matched {
                    out.push_str(rep);
                    i += pat.len();
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Replace only the values of src/data-original attributes inside <img> tags,
/// matching the decoded attribute value exactly against mapping.orig.
pub fn replace_img_attr_values(html: &str, mapping: &[(String, String)]) -> String {
    if mapping.is_empty() { return html.to_string(); }
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' && html.get(i..i + 4).map(|t| t.eq_ignore_ascii_case("<img")).unwrap_or(false) {
            let after = i + 4;
            let boundary = bytes.get(after).map(|b| b.is_ascii_whitespace() || *b == b'/').unwrap_or(false);
            if boundary {
                // find closing '>'
                let mut end = after;
                while end < bytes.len() && bytes[end] != b'>' { end += 1; }
                let tag_end = if end < bytes.len() { end + 1 } else { bytes.len() };
                let tag = &html[i..tag_end];
                out.push_str(&replace_attrs_in_tag(tag, mapping));
                i = tag_end;
                continue;
            }
        }
        let ch = html[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn replace_attrs_in_tag(tag: &str, mapping: &[(String, String)]) -> String {
    let bytes = tag.as_bytes();
    let mut out = String::with_capacity(tag.len());
    let mut cursor = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let name_start = i;
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_') { i += 1; }
            let name = tag[name_start..i].to_ascii_lowercase();
            if i < bytes.len() && bytes[i] == b'=' && (name == "src" || name == "data-original") {
                let eq = i;
                i += 1;
                if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                    let quote = bytes[i];
                    let val_start = i + 1;
                    let mut val_end = val_start;
                    while val_end < bytes.len() && bytes[val_end] != quote { val_end += 1; }
                    if val_end < bytes.len() {
                        let decoded = html_unescape_attr(&tag[val_start..val_end]);
                        if let Some((_, new_url)) = mapping.iter().find(|(orig, _)| *orig == decoded) {
                            out.push_str(&tag[cursor..eq + 1]);
                            out.push(quote as char);
                            out.push_str(&html_escape(new_url));
                            out.push(quote as char);
                            cursor = val_end + 1;
                        }
                        i = val_end + 1;
                        continue;
                    }
                }
                // unquoted value
                let val_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' { i += 1; }
                let decoded = html_unescape_attr(&tag[val_start..i]);
                if let Some((_, new_url)) = mapping.iter().find(|(orig, _)| *orig == decoded) {
                    out.push_str(&tag[cursor..val_start]);
                    out.push_str(&html_escape(new_url));
                    cursor = i;
                }
                continue;
            }
            continue;
        }
        if i < bytes.len() && bytes[i] >= 0x80 {
            let ch = tag[i..].chars().next().unwrap_or(' ');
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }
    out.push_str(&tag[cursor..]);
    out
}

pub fn build_markdown_post_form(
    title: &str,
    rendered: &MarkdownRender,
    uploaded_local: &[(PathBuf, String)],
    external_map: &[(String, String)],
    extra_uploaded: &[(String, u32, u32)],
    topic_ids: &[String],
) -> Result<Vec<(String, String)>, String> {
    if title.trim().is_empty() { return Err("帖子标题不能为空".to_string()); }
    let mut mapping: Vec<(String, String)> = Vec::new();
    for (idx, local) in rendered.local_images.iter().enumerate() {
        let ph = format!("{}{}__", LOCAL_IMG_PLACEHOLDER_PREFIX, idx);
        let canon_local = std::fs::canonicalize(&local.path).unwrap_or_else(|_| local.path.clone());
        let found = uploaded_local.iter().find(|(p, _)| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()) == canon_local).map(|(_, u)| u.as_str());
        if let Some(real_url) = found { mapping.push((ph, real_url.to_string())); }
    }
    for (orig, new_url) in external_map { mapping.push((orig.clone(), new_url.clone())); }
    let html = replace_img_attr_values(&rendered.html, &mapping);
    let mut blocks = vec![serde_json::json!({"type": "html", "text": html})];
    for (u, w, h) in extra_uploaded {
        // 正文 HTML 已内嵌同一 URL 的图片不重复追加
        if html.contains(&format!("src=\"{}\"", u)) || html.contains(&format!("data-original=\"{}\"", u)) { continue; }
        blocks.push(serde_json::json!({"type": "img", "url": u, "width": w, "height": h}));
    }
    let topic_str = crate::write_api::parse_topic_ids(topic_ids)?;
    let plain: String = rendered.plain_text.split_whitespace().collect::<Vec<_>>().join(" ");
    let desc: String = if plain.is_empty() { title.trim().chars().take(100).collect() } else { plain.chars().take(100).collect() };
    let words_count = plain.chars().count().to_string();
    Ok(vec![
        ("link_tag".to_string(), crate::write_api::LINK_TAG.to_string()),
        ("text".to_string(), serde_json::to_string(&blocks).map_err(|e| e.to_string())?),
        ("title".to_string(), title.trim().to_string()),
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
/// 校验 Markdown 图片目标协议：仅允许 http(s):// 外链、file:// 或无协议头的本地路径（拒绝 ftp:// 等未知协议）
pub fn validate_markdown_image_urls(md: &str) -> Result<(), String> {
    let mut in_code_block = false;
    for line in md.lines() {
        if fence_line(line) { in_code_block = !in_code_block; continue; }
        if in_code_block { continue; }
        // 标记行内代码覆盖的字节区间（保持原字节偏移不变）
        let bytes = line.as_bytes();
        let mut in_inline_code = vec![false; bytes.len()];
        let mut inside = false;
        for (i, &b) in bytes.iter().enumerate() {
            if b == b'`' { inside = !inside; in_inline_code[i] = true; continue; }
            in_inline_code[i] = inside;
        }
        for (i, &b) in bytes.iter().enumerate() {
            if in_inline_code[i] { continue; }
            if b == b']' && i + 1 < bytes.len() && bytes[i + 1] == b'(' && !in_inline_code[i + 1] {
                let mut j = i;
                let mut found_open = false;
                while j > 0 {
                    j -= 1;
                    if bytes[j] == b'[' { found_open = true; break; }
                }
                if !found_open || j == 0 || bytes[j - 1] != b'!' { continue; }
                let rest = &line[i + 2..];
                let target: String = rest.chars().take_while(|&c| c != ')').collect();
                let target = target.trim().to_string();
                if matches!(image_url_kind(&target), ImageUrlKind::Unsupported) {
                    let scheme = target.find("://").map(|p| &target[..p]).unwrap_or("");
                    return Err(format!("不支持的图片链接协议 {}://（仅支持 http/https 外链或本地文件路径）: {}", scheme, target));
                }
            }
        }
    }
    Ok(())
}
