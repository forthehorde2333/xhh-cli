//! Response parsing and output helpers for xhh-cli.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub linkid: i64,
    pub title: String,
    pub description: String,
    pub author: String,
    pub userid: i64,
    pub comment_num: i64,
    pub award_num: i64,
    pub down: i64,
    pub create_at: i64,
    pub share_url: String,
    pub imgs: Vec<String>,
    pub hashtags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub top_comments: Vec<Comment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comments_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub steam_appid: i64,
    pub name: String,
    pub image: String,
    pub price: String,
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub userid: i64,
    pub username: String,
    pub avatar: String,
    #[serde(default)]
    pub follower_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub query: String,
    pub r#type: String,
    pub total: usize,
    pub items: Vec<Item>,
    pub games: Vec<Game>,
    #[serde(default)]
    pub users: Vec<User>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comment {
    pub id: i64,
    pub author: String,
    pub content: String,
    pub create_at: i64,
    pub sub_comments: Vec<Comment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentsResult {
    pub link_id: i64,
    pub title: String,
    pub total_floor_num: i64,
    pub total_page: i64,
    pub comments: Vec<Comment>,
    #[serde(default)]
    pub errors: Vec<String>,
}

pub fn clean_title(s: &str) -> String {
    s.replace("<em>", "").replace("</em>", "")
}

fn as_i64(v: &Value) -> i64 {
    match v {
        Value::Number(n) => n.as_i64().unwrap_or(0),
        Value::String(s) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

fn as_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}


fn str_vec(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().map(as_str).collect())
        .unwrap_or_default()
}

/// Real responses return hashtags either as strings or as objects with a `name` field.
fn hashtag_vec(v: &Value) -> Vec<String> {
    let Some(arr) = v.as_array() else { return Vec::new() };
    arr.iter()
        .filter_map(|x| match x {
            Value::String(s) => Some(s.clone()),
            Value::Object(_) => {
                let n = as_str(x.get("name").unwrap_or(&Value::Null));
                if n.is_empty() { None } else { Some(n) }
            }
            _ => None,
        })
        .collect()
}

fn check_status(root: &Value) -> Result<(), String> {
    let status = root.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status != "ok" {
        let msg = root.get("msg").and_then(|v| v.as_str()).unwrap_or("");
        return Err(if msg.is_empty() { format!("status={}", status) } else { msg.to_string() });
    }
    Ok(())
}

fn parse_link_item(info: &Value) -> Item {
    Item {
        linkid: as_i64(info.get("linkid").unwrap_or(&Value::Null)),
        title: clean_title(&as_str(info.get("title").unwrap_or(&Value::Null))),
        description: clean_title(&as_str(info.get("description").unwrap_or(&Value::Null))),
        author: as_str(info.get("user").and_then(|u| u.get("username")).unwrap_or(&Value::Null)),
        userid: as_i64(info.get("userid").unwrap_or(&Value::Null)),
        comment_num: as_i64(info.get("comment_num").unwrap_or(&Value::Null)),
        award_num: as_i64(info.get("link_award_num").unwrap_or(&Value::Null)),
        down: as_i64(info.get("down").unwrap_or(&Value::Null)),
        create_at: as_i64(info.get("create_at").unwrap_or(&Value::Null)),
        share_url: as_str(info.get("share_url").unwrap_or(&Value::Null)),
        imgs: str_vec(info.get("imgs").unwrap_or(&Value::Null)),
        hashtags: hashtag_vec(info.get("hashtags").unwrap_or(&Value::Null)),
        top_comments: Vec::new(),
        comments_error: None,
    }
}

/// Real game items carry `price` as an object ({current, initial, ...}) and
/// `platform_infos` as an array of {key: "steam"}; older fixtures used strings.
fn parse_game(info: &Value) -> Option<Game> {
    // Some payloads wrap the game in game_list; real ones put fields directly on info.
    let g = if let Some(list) = info.get("game_list").and_then(|v| v.as_array()) {
        list.first()?
    } else {
        info
    };
    let name = as_str(g.get("name").unwrap_or(&Value::Null));
    if name.is_empty() && g.get("steam_appid").is_none() {
        return None;
    }
    let price = match g.get("price") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(o)) => as_str(o.get("current").unwrap_or(&Value::Null)),
        _ => String::new(),
    };
    let mut platforms = str_vec(g.get("platforms").unwrap_or(&Value::Null));
    if platforms.is_empty() {
        if let Some(infos) = g.get("platform_infos").and_then(|v| v.as_array()) {
            platforms = infos
                .iter()
                .filter_map(|x| {
                    let k = as_str(x.get("key").unwrap_or(&Value::Null));
                    if k.is_empty() { None } else { Some(k) }
                })
                .collect();
        }
    }
    let image = {
        let im = as_str(g.get("image").unwrap_or(&Value::Null));
        if im.is_empty() { as_str(g.get("appicon").unwrap_or(&Value::Null)) } else { im }
    };
    Some(Game {
        steam_appid: as_i64(g.get("steam_appid").unwrap_or(&Value::Null)),
        name,
        image,
        price,
        platforms,
    })
}

fn parse_user(info: &Value) -> Option<User> {
    let username = as_str(info.get("username").unwrap_or(&Value::Null));
    let userid = as_i64(info.get("userid").unwrap_or(&Value::Null));
    if username.is_empty() && userid == 0 {
        return None;
    }
    let avatar = {
        let a = as_str(info.get("avatar").unwrap_or(&Value::Null));
        if a.is_empty() { as_str(info.get("avartar").unwrap_or(&Value::Null)) } else { a }
    };
    // 接口没有独立的 follower_count 字段，粉丝数在 rec_tag 里（形如「粉丝28」）。
    let follower_count = info
        .get("rec_tag")
        .and_then(|v| v.as_str())
        .and_then(|s| s.trim_start_matches("粉丝").parse::<i64>().ok())
        .unwrap_or(0);
    Some(User { userid, username, avatar, follower_count })
}

pub fn parse_search_response(json: &str, search_type: &str) -> Result<SearchResult, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    parse_search_value(&root, search_type)
}

pub fn parse_search_value(root: &Value, search_type: &str) -> Result<SearchResult, String> {
    check_status(root)?;
    let result = root.get("result").cloned().unwrap_or(Value::Null);
    let mut items = Vec::new();
    let mut games = Vec::new();
    let mut users = Vec::new();
    if let Some(arr) = result.get("items").and_then(|v| v.as_array()) {
        for it in arr {
            let info = it.get("info").unwrap_or(&Value::Null);
            let item_type = it.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match search_type {
                "link" => {
                    // Real responses interleave non-post entries (type=space) with no linkid.
                    if item_type == "link" || info.get("linkid").is_some() {
                        items.push(parse_link_item(info));
                    }
                }
                "game" => {
                    if let Some(g) = parse_game(info) {
                        games.push(g);
                    }
                }
                "general" => {
                    if let Some(g) = parse_game(info) {
                        games.push(g);
                    } else if info.get("linkid").is_some() || info.get("title").is_some() {
                        items.push(parse_link_item(info));
                    }
                }
                "user" if item_type == "user" || info.get("userid").is_some() => {
                    if let Some(u) = parse_user(info) {
                        users.push(u);
                    }
                }
                _ => {}
            }
        }
    }
    let total = items.len() + games.len() + users.len();
    Ok(SearchResult {
        query: String::new(),
        r#type: search_type.to_string(),
        total,
        items,
        games,
        users,
        partial: None,
    })
}

fn parse_comment(v: &Value) -> Comment {
    Comment {
        id: as_i64(v.get("commentid").or_else(|| v.get("id")).unwrap_or(&Value::Null)),
        author: as_str(v.get("user").and_then(|u| u.get("username")).unwrap_or(&Value::Null)),
        content: clean_title(&as_str(v.get("text").or_else(|| v.get("content")).unwrap_or(&Value::Null))),
        create_at: as_i64(v.get("create_at").unwrap_or(&Value::Null)),
        sub_comments: v
            .get("sub_comments")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().map(parse_comment).collect())
            .unwrap_or_default(),
    }
}

/// Real comments come as groups: each element has `comment: [main, reply1, reply2, ...]`.
/// Older fixtures used a flat {id, content, sub_comments} shape; support both.
fn parse_comment_group(v: &Value) -> Option<Comment> {
    if let Some(arr) = v.get("comment").and_then(|x| x.as_array()) {
        let mut it = arr.iter();
        let mut main = parse_comment(it.next()?);
        for sub in it {
            main.sub_comments.push(parse_comment(sub));
        }
        return Some(main);
    }
    if v.get("commentid").is_some() || v.get("id").is_some() || v.get("content").is_some() {
        return Some(parse_comment(v));
    }
    None
}

pub fn parse_comments_response(json: &str) -> Result<CommentsResult, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    parse_comments_value(&root)
}

pub fn parse_comments_value(root: &Value) -> Result<CommentsResult, String> {
    check_status(root)?;
    let result = root.get("result").cloned().unwrap_or(Value::Null);
    let link = result.get("link").cloned().unwrap_or(Value::Null);
    let mut comments = Vec::new();
    let mut errors = Vec::new();
    match result.get("comments").and_then(|v| v.as_array()) {
        Some(arr) => {
            for (i, v) in arr.iter().enumerate() {
                match parse_comment_group(v) {
                    Some(c) => comments.push(c),
                    None => errors.push(format!("comments[{}]: 无法解析的评论项", i)),
                }
            }
        }
        None => errors.push("result.comments 缺失或不是数组".to_string()),
    }
    Ok(CommentsResult {
        link_id: as_i64(link.get("linkid").unwrap_or(&Value::Null)),
        title: clean_title(&as_str(link.get("title").unwrap_or(&Value::Null))),
        total_floor_num: as_i64(result.get("total_floor_num").unwrap_or(&Value::Null)),
        total_page: as_i64(result.get("total_page").unwrap_or(&Value::Null)),
        comments,
        errors,
    })
}
/// Maximum number of entries printed to the terminal; the full list is always
/// written to the result directory.
pub const HUMAN_PRINT_LIMIT: usize = 20;

/// Cap the number of entries printed in human-readable output.
pub fn human_limit(total: usize) -> usize {
    total.min(HUMAN_PRINT_LIMIT)
}

/// When output was truncated, return the note telling the user where the full
/// list is. `file` is the result file name (e.g. results.json).
pub fn truncate_note(printed: usize, total: usize, file: &str) -> Option<String> {
    if total > printed {
        Some(format!("仅显示前 {} 条，其余 {} 条见 {}", printed, total - printed, file))
    } else {
        None
    }
}

#[cfg(test)]
mod as_value_tests {
    use super::*;

    #[test]
    fn as_i64_and_as_str_on_random_json_never_panic() {
        let mut state: u64 = 0xabcd_ef01_2345_6789;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let samples = ["123", "-45", "abc", "99999999999999999999999999", "", "中🎉", "1.5"];
        for _ in 0..500 {
            let v = match next() % 5 {
                0 => Value::Null,
                1 => Value::Bool(next() % 2 == 0),
                2 => serde_json::json!((next() % 100000) as i64 - 50000),
                3 => serde_json::json!(samples[(next() as usize) % samples.len()]),
                _ => serde_json::json!({ "k": [1, "2", null] }),
            };
            let a = as_i64(&v);
            let b = as_i64(&v);
            assert_eq!(a, b);
            assert_eq!(as_str(&v), as_str(&v));
        }
        assert_eq!(as_i64(&serde_json::json!("42")), 42);
        assert_eq!(as_str(&serde_json::json!(42)), "42");
        assert_eq!(as_str(&Value::Null), "");
    }
}
