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
    if u.contains("://") {
        return ImageUrlKind::Unsupported;
    }
    ImageUrlKind::LocalPath
}

pub fn is_local_image_url(url: &str) -> bool {
    matches!(image_url_kind(url), ImageUrlKind::LocalPath | ImageUrlKind::File)
}

/// 围栏行判定：以三个反引号或三个波浪号开头即视为围栏（开/关翻转）。
fn fence_line(line: &str) -> Option<bool> {
    let t = line.trim_start();
    if t.starts_with("```") || t.starts_with("~~~") {
        Some(true)
    } else {
        None
    }
}

pub fn validate_local_image_for_md(path: &Path) -> Result<(Vec<u8>, String, u32, u32), String> {
    let size = std::fs::metadata(path).ok().map(|m| m.len());
    validate_local_image_bytes(path, size)
}

pub fn validate_local_image_bytes(path: &Path, size_opt: Option<u64>) -> Result<(Vec<u8>, String, u32, u32), String> {
    let ext = path.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return Err(format!("不支持的图片扩展名（仅支持 jpg/jpeg/png/gif/webp）: {}", path.display())),
    };
    let size = size_opt.ok_or_else(|| format!("图片文件不存在或无法读取: {}", path.display()))?;
    if size == 0 { return Err(format!("图片文件为空（0 字节）: {}", path.display())); }
    if size > 20 * 1024 * 1024 { return Err(format!("图片超过 20MB 上限: {}", path.display())); }
    let bytes = std::fs::read(path).map_err(|e| format!("读取图片失败 {}: {}", path.display(), e))?;
    if bytes.is_empty() { return Err(format!("图片文件为空: {}", path.display())); }
    let magic_ok = match mime {
        "image/png" => bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
        "image/jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "image/gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "image/webp" => bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        _ => false,
    };
    if !magic_ok { return Err(format!("文件内容不是有效的 {} 图片: {}", mime, path.display())); }
    let (w, h) = crate::write_api::image_dimensions(&bytes);
    Ok((bytes, mime.to_string(), w, h))
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LocalImageInfo {
    pub index: usize,
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub mime: String,
}

#[derive(Debug, Clone)]
pub struct MarkdownRender {
    pub html: String,
    pub plain_text: String,
    pub local_images: Vec<LocalImageInfo>,
    pub external_images: Vec<String>,
}

struct RenderCtx {
    base_dir: PathBuf,
    local_images: Vec<LocalImageInfo>,
    local_paths: Vec<PathBuf>,
    external_images: Vec<String>,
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
        let is_img = chars[i] == '!' && i + 1 < chars.len() && chars[i + 1] == '[';
        if is_img || chars[i] == '[' {
            let lb = if is_img { i + 1 } else { i };
            let mut close_lb = None;
            let mut j = lb + 1;
            while j < chars.len() {
                if chars[j] == ']' { close_lb = Some(j); break; }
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
                            if matches!(image_url_kind(&url), ImageUrlKind::Unsupported) {
                                // 不支持的协议（如 ftp://）原样保留文本，不生成占位符也不进 local_images
                                let raw_md = format!("![{}]({})", label, url);
                                html.push_str(&html_escape(&raw_md));
                                out_text.push_str(&raw_md);
                            } else if is_local_image_url(&url) {
                                if !allow_imgs { html.push_str(&html_escape(&format!("![{}]({})", label, url))); out_text.push_str(&format!("![{}]({})", label, url)); }
                                else {
                                    let resolved = resolve_local_path(&url, &ctx.base_dir);
                                    let canon = std::fs::canonicalize(&resolved).unwrap_or(resolved.clone());
                                    let idx = if let Some(pos) = ctx.local_paths.iter().position(|p| *p == canon) { pos }
                                    else {
                                        let idx = ctx.local_images.len();
                                        let mut w = 0; let mut h = 0; let mut mime = String::from("image/png");
                                        if let Ok((_, m, iw, ih)) = validate_local_image_for_md(&canon) { mime = m; w = iw; h = ih; }
                                        ctx.local_images.push(LocalImageInfo { index: idx, path: canon.clone(), width: w, height: h, mime });
                                        ctx.local_paths.push(canon);
                                        idx
                                    };
                                    let mut w = 0; let mut h = 0;
                                    for li in &ctx.local_images { if li.index == idx { w = li.width; h = li.height; } }
                                    let ph = format!("{}{}__", LOCAL_IMG_PLACEHOLDER_PREFIX, idx);
                                    html.push_str(&format!("<img src=\"{}\" data-original=\"{}\" data-type=\"image\" data-width=\"{}\" data-height=\"{}\">", ph, ph, w, h));
                                    out_text.push_str(&format!("[图片:{}] ", label));
                                }
                            } else {
                                if allow_imgs { ctx.external_images.push(url.clone()); }
                                let u = html_escape(&url);
                                html.push_str(&format!("<img src=\"{}\" data-original=\"{}\" data-type=\"image\">", u, u));
                                out_text.push_str(&format!("[图片:{}] ", label));
                            }
                        } else if url.starts_with("http://") || url.starts_with("https://") {
                            out_text.push_str(&label);
                            out_text.push_str(&format!("({})", url));
                            let mut dummy = String::new();
                            html.push_str(&format!("<a href=\"{}\">{}</a>", html_escape(&url), render_inline(&label, ctx, &mut dummy, false)));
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
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            let mut j = i + 2;
            while j + 1 < chars.len() && !(chars[j] == '*' && chars[j + 1] == '*') { j += 1; }
            if j + 1 < chars.len() {
                let inner: String = chars[i + 2..j].iter().collect();
                out_text.push_str(&inner);
                let mut d2 = String::new();
                html.push_str(&format!("<b>{}</b>", render_inline(&inner, ctx, &mut d2, false)));
                i = j + 2;
                continue;
            }
        }
        if chars[i] == '*' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '*' { j += 1; }
            if j < chars.len() {
                let inner: String = chars[i + 1..j].iter().collect();
                out_text.push_str(&inner);
                html.push_str(&format!("<i>{}</i>", html_escape(&inner)));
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

pub fn render_markdown(md: &str, base_dir: &Path) -> MarkdownRender {
    let mut ctx = RenderCtx { base_dir: base_dir.to_path_buf(), local_images: Vec::new(), local_paths: Vec::new(), external_images: Vec::new() };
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
        if fence_line(line).is_some() {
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

    MarkdownRender { html: html_blocks.join("\n"), plain_text: strip_html_basic(&plain_blocks.join(" ")), local_images: ctx.local_images, external_images: ctx.external_images }
}

fn hb_push_code(code_lines: &[String], hb: &mut Vec<String>, pb: &mut Vec<String>) {
    hb.push(format!("<pre><code>{}</code></pre>", html_escape(&code_lines.join("\n"))));
    pb.push(code_lines.join("\n"));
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
    let mut html = rendered.html.clone();
    for (idx, local) in rendered.local_images.iter().enumerate() {
        let ph = format!("{}{}__", LOCAL_IMG_PLACEHOLDER_PREFIX, idx);
        let canon_local = std::fs::canonicalize(&local.path).unwrap_or_else(|_| local.path.clone());
        let found = uploaded_local.iter().find(|(p, _)| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()) == canon_local).map(|(_, u)| u.as_str());
        if let Some(real_url) = found { html = html.replace(&ph, real_url); }
    }
    for (orig, new_url) in external_map { html = html.replace(orig, new_url); }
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
        if fence_line(line).is_some() { in_code_block = !in_code_block; continue; }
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
