//! High-level xiaoheihe API calls.

use crate::client::Client;
use crate::output::{parse_comments_response, parse_search_response, CommentsResult, SearchResult};

pub const SEARCH_ENDPOINT: &str = "/bbs/app/api/general/search/v1";
pub const COMMENTS_ENDPOINT: &str = "/bbs/app/link/tree";

pub async fn search(
    client: &Client,
    q: &str,
    search_type: &str,
    limit: u32,
    offset: u32,
    sort_filter: &str,
) -> Result<SearchResult, String> {
    let params = vec![
        ("q", q.to_string()),
        ("search_type", search_type.to_string()),
        ("limit", limit.to_string()),
        ("offset", offset.to_string()),
        ("time_range", String::new()),
        ("sort_filter", sort_filter.to_string()),
    ];
    let v = client.get_json(SEARCH_ENDPOINT, &params).await?;
    let text = serde_json::to_string(&v).map_err(|e| e.to_string())?;
    let mut r = parse_search_response(&text, search_type)?;
    r.query = q.to_string();
    Ok(r)
}

pub async fn comments(
    client: &Client,
    link_id: &str,
    page: u32,
    limit: u32,
    sort: &str,
) -> Result<CommentsResult, String> {
    let params = vec![
        ("link_id", link_id.to_string()),
        ("page", page.to_string()),
        ("limit", limit.to_string()),
        ("sort_filter", sort.to_string()),
    ];
    let v = client.get_json(COMMENTS_ENDPOINT, &params).await?;
    let text = serde_json::to_string(&v).map_err(|e| e.to_string())?;
    parse_comments_response(&text)
}
