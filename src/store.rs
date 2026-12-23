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
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

pub fn save_search(r: &SearchResult, q: &str) -> Result<PathBuf, String> {
    save_search_in(&xhh_home(), r, q)
}

pub fn save_search_in(home: &Path, r: &SearchResult, q: &str) -> Result<PathBuf, String> {
    let dir = home.join(format!("{}-{}-{}", r.r#type, safe_name(q), stamp()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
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
    save_comments_in(&xhh_home(), r)
}

pub fn save_comments_in(home: &Path, r: &CommentsResult) -> Result<PathBuf, String> {
    let dir = home.join(format!("comments-{}-{}", r.link_id, stamp()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(r).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("comments.json"), json).map_err(|e| e.to_string())?;
    Ok(dir)
}