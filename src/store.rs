//! Output directory layout under XHH_HOME.

use std::path::{Path, PathBuf};

use crate::output::{CommentsResult, SearchResult};

pub fn resolve_home(env_home: Option<String>, user_home: &Path) -> PathBuf {
    if let Some(h) = env_home {
        if !h.trim().is_empty() {
            return PathBuf::from(h.trim());
        }
    }
    let new_dir = user_home.join(".xhh-cli");
    let legacy_dir = user_home.join(".xiaoheihe-search");
    if !new_dir.exists() && legacy_dir.join("bin/cookies.json").is_file() {
        return legacy_dir;
    }
    new_dir
}

/// 解析搜索结果/评论/正文落盘目录：
/// 1. 环境变量 XHH_OUTPUT_DIR 非空时优先；
/// 2. 用户显式设置了 XHH_HOME 时存于 $XHH_HOME 下（自定义目录与测试隔离）；
/// 3. 普通默认场景存 D:\Atlas\output\xhh-cli（无 D 盘时回退默认数据目录）。
pub fn resolve_output_dir_from(d_exists: bool, env_out: Option<String>, env_home: Option<String>, home: &Path) -> PathBuf {
    if let Some(d) = env_out {
        if !d.trim().is_empty() { return PathBuf::from(d.trim()); }
    }
    let home_explicit = env_home.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
    if !home_explicit && d_exists {
        return PathBuf::from("D:/Atlas/output/xhh-cli");
    }
    home.to_path_buf()
}

pub fn resolve_output_dir(env_out: Option<String>, env_home: Option<String>, home: &Path, d_root: &Path) -> PathBuf {
    resolve_output_dir_from(d_root.exists(), env_out, env_home, home)
}

pub fn xhh_output_dir() -> PathBuf {
    let h = xhh_home();
    resolve_output_dir(
        std::env::var("XHH_OUTPUT_DIR").ok(),
        std::env::var("XHH_HOME").ok(),
        &h,
        Path::new("D:/"),
    )
}

pub fn xhh_home() -> PathBuf {
    let user_home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    resolve_home(std::env::var("XHH_HOME").ok(), &user_home)
}

fn safe_name(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_whitespace() => '-',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim_matches('.').to_string();
    if trimmed.is_empty() { "query".to_string() } else { trimmed.chars().take(40).collect() }
}

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string()
}

/// 在 parent 下原子创建唯一目录：name、name-1、name-2…，避免同秒/同毫秒覆盖已有结果。
pub fn unique_dir(parent: &Path, name: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    for attempt in 0u32.. {
        let dir = parent.join(if attempt == 0 { name.to_string() } else { format!("{}-{}", name, attempt) });
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    unreachable!()
}

pub fn save_search(r: &SearchResult, q: &str) -> Result<PathBuf, String> {
    save_search_in(&xhh_output_dir(), r, q)
}

pub fn save_search_in(home: &Path, r: &SearchResult, q: &str) -> Result<PathBuf, String> {
    let dir = unique_dir(home, &format!("{}-{}-{}", r.r#type, safe_name(q), stamp()))?;
    let json = serde_json::to_string_pretty(r).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("results.json"), json).map_err(|e| e.to_string())?;
    let mut md = String::new();
    md.push_str(&format!("# {} 搜索: {}\n\n", r.r#type, r.query));
    for g in &r.games {
        md.push_str(&format!("- {} | steam_appid={} | {}\n", g.name, g.steam_appid, g.price));
    }
    for u in &r.users {
        md.push_str(&format!("- {} | userid={}\n", u.username, u.userid));
    }
    for it in &r.items {
        md.push_str(&format!("- [{}]({}) | {} | 评{} 赞{} 踩{}\n", it.title, it.share_url, it.author, it.comment_num, it.award_num, it.down));
    }
    std::fs::write(dir.join("list.md"), md).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub fn save_comments(r: &CommentsResult) -> Result<PathBuf, String> {
    save_comments_in(&xhh_output_dir(), r)
}

pub fn save_comments_in(home: &Path, r: &CommentsResult) -> Result<PathBuf, String> {
    let dir = unique_dir(home, &format!("comments-{}-{}", r.link_id, stamp()))?;
    let json = serde_json::to_string_pretty(r).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("comments.json"), json).map_err(|e| e.to_string())?;
    Ok(dir)
}