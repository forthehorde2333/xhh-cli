use crate::client::{envelope_result, Client, ClientError};
use crate::post_content::strip_html_basic;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OwnedGame {
    pub appid: String,
    pub name: String,
    pub play_time: Option<i64>,
    pub image: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GameReview {
    pub comment_id: Option<String>,
    pub link_id: Option<String>,
    pub author: String,
    pub score: Option<f64>,
    pub text: String,
    pub create_at: i64,
    pub up: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GameDetailSummary {
    pub name: Option<String>,
    pub steam_appid: Option<String>,
    pub price: Option<String>,
    pub lowest_price: Option<String>,
    pub developer: Option<String>,
    pub release_date: Option<String>,
    pub comment_stats: Option<serde_json::Value>,
    pub raw: serde_json::Value,
}

fn scalar_to_string(v: Option<&serde_json::Value>) -> Option<String> {
    match v {
        Some(serde_json::Value::String(s)) if !s.trim().is_empty() => Some(s.clone()),
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn find_items<'a>(result: &'a serde_json::Value, keys: &[&str]) -> Vec<&'a serde_json::Value> {
    if let Some(arr) = result.as_array() { return arr.iter().collect(); }
    for k in keys {
        if let Some(arr) = result.get(k).and_then(|v| v.as_array()) {
            return arr.iter().collect();
        }
    }
    if let Some(obj) = result.get("result").and_then(|v| v.as_object()) {
        for k in keys {
            if let Some(arr) = obj.get(*k).and_then(|v| v.as_array()) { return arr.iter().collect(); }
        }
    }
    Vec::new()
}

pub fn parse_game_list(result: &serde_json::Value) -> Vec<OwnedGame> {
    find_items(result, &["game_list", "list", "items", "data"])
        .into_iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            let appid = scalar_to_string(obj.get("appid"))
                .or_else(|| scalar_to_string(obj.get("steam_appid")))
                .or_else(|| scalar_to_string(obj.get("game_appid")))
                .or_else(|| scalar_to_string(obj.get("game_id")))
                .or_else(|| obj.get("game").and_then(|g| scalar_to_string(g.get("appid")).or_else(|| scalar_to_string(g.get("steam_appid")))))
                .or_else(|| scalar_to_string(obj.get("id")))?;
            let name = obj.get("name").and_then(|v| v.as_str())
                .or_else(|| obj.get("game_name").and_then(|v| v.as_str()))
                .or_else(|| obj.get("title").and_then(|v| v.as_str()))
                .or_else(|| obj.get("game").and_then(|g| g.get("name")).and_then(|v| v.as_str()))
                .unwrap_or("")
                .to_string();
            let play_time = obj.get("play_time").and_then(|v| v.as_i64())
                .or_else(|| obj.get("playtime_forever").and_then(|v| v.as_i64()));
            let image = obj.get("image").and_then(|v| v.as_str())
                .or_else(|| obj.get("icon").and_then(|v| v.as_str()))
                .or_else(|| obj.get("game").and_then(|g| g.get("icon")).and_then(|v| v.as_str()))
                .map(|s| s.to_string());
            Some(OwnedGame { appid, name, play_time, image })
        })
        .collect()
}

pub fn parse_game_reviews(result: &serde_json::Value) -> Vec<GameReview> {
    find_items(result, &["links", "comments", "list", "items", "data"])
        .into_iter()
        .map(|item| {
            let score = item.get("score").and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
            let text_raw = item.get("description").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()).or_else(|| item.get("text").and_then(|v| v.as_str())).unwrap_or("");
            let author = item.get("user").and_then(|u| u.get("username")).and_then(|v| v.as_str())
                .or_else(|| item.get("username").and_then(|v| v.as_str()))
                .unwrap_or("匿名")
                .to_string();
            GameReview {
                comment_id: scalar_to_string(item.get("commentid")).or_else(|| scalar_to_string(item.get("comment_id"))),
                link_id: scalar_to_string(item.get("linkid")).or_else(|| scalar_to_string(item.get("link_id"))),
                author,
                score,
                text: strip_html_basic(text_raw),
                create_at: item.get("create_at").and_then(|v| v.as_i64()).unwrap_or(0),
                up: item.get("up").and_then(|v| v.as_i64()).unwrap_or(0),
            }
        })
        .collect()
}

pub fn parse_game_detail(value: &serde_json::Value) -> GameDetailSummary {
    let inner = value.get("result").filter(|r| r.is_object()).unwrap_or(value);
    let name = inner.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let steam_appid = scalar_to_string(inner.get("steam_appid")).or_else(|| scalar_to_string(inner.get("appid")));
    let find_price = inner.get("price").and_then(|p| p.get("current").or_else(|| p.get("price"))).and_then(|v| v.as_str()).map(|s| s.to_string());
    let low = inner.get("price").and_then(|p| p.get("lowest_price").or_else(|| p.get("lowest_price_str"))).and_then(|v| v.as_str()).map(|s| s.to_string())
        .or_else(|| inner.get("lowest_price").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let mut dev = None;
    let mut rel = None;
    if let Some(arr) = inner.get("menu_v2").and_then(|v| v.as_array()) {
        for it in arr {
            if let Some(o) = it.as_object() {
                let label = o.get("key").or_else(|| o.get("label")).or_else(|| o.get("title")).and_then(|v| v.as_str()).unwrap_or("");
                let val = o.get("value").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_default();
                if label.contains("开发商") || label.contains("开发") { if dev.is_none() { dev = Some(val.clone()); } }
                if label.contains("发行") || label.contains("发售") { if rel.is_none() { rel = Some(val.clone()); } }
            } else if let Some(s) = it.as_str() {
                if dev.is_none() { dev = Some(s.to_string()); }
            }
        }
    }
    let comment_stats = inner.get("comment_stats").cloned().or_else(|| inner.get("score").and_then(|s| s.get("comment_stats")).cloned());
    GameDetailSummary { name, steam_appid, price: find_price.or_else(|| inner.get("price_str").and_then(|v| v.as_str()).map(|s| s.to_string())), lowest_price: low, developer: dev, release_date: rel, comment_stats, raw: inner.clone() }
}

pub async fn owned_games(client: &Client, offset: u32, limit: u32) -> Result<Vec<OwnedGame>, ClientError> {
    let params = vec![
        ("game_type".to_string(), "steam".to_string()),
        ("offset".to_string(), offset.to_string()),
        ("limit".to_string(), limit.to_string()),
    ];
    let (v, _) = client.request_raw("GET", "/game/owned_game/game_list", &params, None).await?;
    let result = envelope_result(v)?;
    Ok(parse_game_list(&result))
}

pub async fn game_reviews(client: &Client, appid: &str, offset: u32, limit: u32) -> Result<Vec<GameReview>, ClientError> {
    let params = vec![
        ("appid".to_string(), appid.to_string()),
        ("offset".to_string(), offset.to_string()),
        ("limit".to_string(), limit.to_string()),
    ];
    let (v, _) = client.request_raw("GET", "/bbs/app/link/game/comments", &params, None).await?;
    let result = envelope_result(v)?;
    Ok(parse_game_reviews(&result))
}

pub async fn game_detail(client: &Client, appid: &str) -> Result<GameDetailSummary, ClientError> {
    let params = vec![("appid".to_string(), appid.to_string())];
    let (v, _) = client.request_raw("GET", "/game/get_game_detail/", &params, None).await?;
    let result = envelope_result(v)?;
    Ok(parse_game_detail(&result))
}
