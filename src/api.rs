//! High-level xiaoheihe API calls.

use crate::client::Client;
use crate::output::{parse_comments_value, parse_search_value, CommentsResult, SearchResult};

pub const SEARCH_ENDPOINT: &str = "/bbs/app/api/general/search/v1";
pub const COMMENTS_ENDPOINT: &str = "/bbs/app/link/tree";

pub async fn search(
    client: &Client,
    q: &str,
    search_type: &str,
    limit: u32,
    offset: u32,
    sort_filter: &str,
    time_range: &str,
) -> Result<SearchResult, crate::client::ClientError> {
    let params_owned: Vec<(String, String)> = vec![
        ("q".to_string(), q.to_string()),
        ("search_type".to_string(), search_type.to_string()),
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
        ("time_range".to_string(), time_range.to_string()),
        ("sort_filter".to_string(), sort_filter.to_string()),
    ];
    let (v, _) = client.request_raw("GET", SEARCH_ENDPOINT, &params_owned, None).await?;
    let mut r = parse_search_value(&v, search_type).map_err(crate::client::ClientError::from)?;
    r.query = q.to_string();
    Ok(r)
}

pub async fn comments(
    client: &Client,
    link_id: &str,
    page: u32,
    limit: u32,
    sort: &str,
) -> Result<CommentsResult, crate::client::ClientError> {
    let params_owned: Vec<(String, String)> = vec![
        ("link_id".to_string(), link_id.to_string()),
        ("page".to_string(), page.to_string()),
        ("limit".to_string(), limit.to_string()),
        ("sort_filter".to_string(), sort.to_string()),
    ];
    let (v, _) = client.request_raw("GET", COMMENTS_ENDPOINT, &params_owned, None).await?;
    parse_comments_value(&v).map_err(crate::client::ClientError::from)
}
pub async fn fetch_link_tree_value(client: &Client, link_id: &str, limit: u32) -> Result<serde_json::Value, crate::client::ClientError> {
    let params = vec![
        ("link_id".to_string(), link_id.to_string()),
        ("page".to_string(), "1".to_string()),
        ("index".to_string(), "1".to_string()),
        ("limit".to_string(), limit.to_string()),
        ("is_first".to_string(), "1".to_string()),
        ("sort_filter".to_string(), String::new()),
    ];
    let (v, _) = client.request_raw("GET", COMMENTS_ENDPOINT, &params, None).await?;
    crate::client::envelope_result(v)
}
