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
    let params = vec![
        ("q", q.to_string()),
        ("search_type", search_type.to_string()),
        ("limit", limit.to_string()),
        ("offset", offset.to_string()),
        ("time_range", time_range.to_string()),
        ("sort_filter", sort_filter.to_string()),
    ];
    let params_owned: Vec<(String, String)> = params.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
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
    let params = vec![
        ("link_id", link_id.to_string()),
        ("page", page.to_string()),
        ("limit", limit.to_string()),
        ("sort_filter", sort.to_string()),
    ];
    let params_owned: Vec<(String, String)> = params.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    let (v, _) = client.request_raw("GET", COMMENTS_ENDPOINT, &params_owned, None).await?;
    parse_comments_value(&v).map_err(crate::client::ClientError::from)
}