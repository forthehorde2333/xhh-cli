use xiaoheihe_search::sign::{generate_code, normalize_endpoint};

#[test]
fn golden_vector_search_abc() {
    assert_eq!(generate_code("/bbs/app/api/general/search/v1", 1700000000, "ABC123"), "MPH4F94");
}

#[test]
fn golden_vector_search_long_nonce() {
    assert_eq!(
        generate_code("/bbs/app/api/general/search/v1", 1700000000, "0123456789ABCDEF0123456789ABCDEF"),
        "1GGFA18"
    );
}

#[test]
fn golden_vector_link_tree() {
    assert_eq!(generate_code("/bbs/app/link/tree", 1700000000, "ABC123"), "24TKK82");
}

#[test]
fn normalize_endpoint_adds_leading_and_trailing_slash() {
    assert_eq!(normalize_endpoint("/bbs/app/api/general/search/v1"), "/bbs/app/api/general/search/v1/");
    assert_eq!(normalize_endpoint("bbs/app/link/tree"), "/bbs/app/link/tree/");
}
