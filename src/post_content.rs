/// 去 HTML 标签 + 反转义常见 HTML 实体为纯文本（供评测/帖子正文解析共用）。
pub fn strip_html_basic(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    let mut last_was_space = false;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '<' {
            in_tag = true;
            i += 1;
            continue;
        }
        if in_tag {
            if ch == '>' { in_tag = false; }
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
        if ch.is_whitespace() {
            if !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
        } else {
            out.push(ch);
            last_was_space = false;
        }
        i += 1;
    }
    out.trim().to_string()
}

/// 保留段落换行的 HTML 转纯文本版本（供帖子正文使用）
pub fn html_to_plain_text(s: &str) -> String {
    let with_nl = s
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p>", "\n")
        .replace("</div>", "\n")
        .replace("</li>", "\n");
    strip_html_basic(&with_nl.replace('\n', " ")).replace(" \n ", "\n")
}
