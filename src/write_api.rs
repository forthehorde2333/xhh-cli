//! Interaction write APIs and pure form builders (phase 1).

use serde::Serialize;
use crate::client::{Client, ClientError};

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

pub async fn comment(client: &Client, form: &[(String, String)]) -> Result<serde_json::Value, ClientError> {
    client.post_form("/bbs/app/comment/create", &[], form).await
}

pub async fn like_or_fav(client: &Client, form: &[(String, String)]) -> Result<serde_json::Value, ClientError> {
    client.post_form("/bbs/app/link/favour", &[], form).await
}

pub async fn like_comment(client: &Client, form: &[(String, String)]) -> Result<serde_json::Value, ClientError> {
    client.post_form("/bbs/app/comment/support", &[], form).await
}
