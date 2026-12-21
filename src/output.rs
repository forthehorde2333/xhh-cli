//! Response parsing and output helpers for xhh-search.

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
pub struct SearchResult {
    pub query: String,
    pub r#type: String,
    pub total: usize,
    pub items: Vec<Item>,
    pub games: Vec<Game>,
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
        hashtags: str_vec(info.get("hashtags").unwrap_or(&Value::Null)),
    }
}

fn parse_game(info: &Value) -> Option<Game> {
    let list = info.get("game_list")?.as_array()?;
    let g = list.first()?;
    Some(Game {
        steam_appid: as_i64(g.get("steam_appid").unwrap_or(&Value::Null)),
        name: as_str(g.get("name").unwrap_or(&Value::Null)),
        image: as_str(g.get("image").unwrap_or(&Value::Null)),
        price: as_str(g.get("price").unwrap_or(&Value::Null)),
        platforms: str_vec(g.get("platforms").unwrap_or(&Value::Null)),
    })
}

pub fn parse_search_response(json: &str, search_type: &str) -> Result<SearchResult, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    check_status(&root)?;
    let result = root.get("result").cloned().unwrap_or(Value::Null);
    let mut items = Vec::new();
    let mut games = Vec::new();
    if let Some(arr) = result.get("items").and_then(|v| v.as_array()) {
        for it in arr {
            let info = it.get("info").unwrap_or(&Value::Null);
            match search_type {
                "link" => items.push(parse_link_item(info)),
                "game" => {
                    if let Some(g) = parse_game(info) {
                        games.push(g);
                    }
                }
                "general" => {
                    if let Some(g) = parse_game(info) {
                        games.push(g);
                    } else if info.get("title").is_some() {
                        items.push(parse_link_item(info));
                    }
                }
                "user" => {}
                _ => {}
            }
        }
    }
    let total = items.len() + games.len();
    Ok(SearchResult {
        query: String::new(),
        r#type: search_type.to_string(),
        total,
        items,
        games,
    })
}

fn parse_comment(v: &Value) -> Comment {
    Comment {
        id: as_i64(v.get("id").unwrap_or(&Value::Null)),
        author: as_str(v.get("user").and_then(|u| u.get("username")).unwrap_or(&Value::Null)),
        content: clean_title(&as_str(v.get("content").unwrap_or(&Value::Null))),
        create_at: as_i64(v.get("create_at").unwrap_or(&Value::Null)),
        sub_comments: v
            .get("sub_comments")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().map(parse_comment).collect())
            .unwrap_or_default(),
    }
}

pub fn parse_comments_response(json: &str) -> Result<CommentsResult, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    check_status(&root)?;
    let result = root.get("result").cloned().unwrap_or(Value::Null);
    let link = result.get("link").cloned().unwrap_or(Value::Null);
    Ok(CommentsResult {
        link_id: as_i64(link.get("linkid").unwrap_or(&Value::Null)),
        title: clean_title(&as_str(link.get("title").unwrap_or(&Value::Null))),
        total_floor_num: as_i64(result.get("total_floor_num").unwrap_or(&Value::Null)),
        total_page: as_i64(result.get("total_page").unwrap_or(&Value::Null)),
        comments: result
            .get("comments")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().map(parse_comment).collect())
            .unwrap_or_default(),
    })
}
