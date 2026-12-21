use xiaoheihe_search::client::build_query;

#[test]
fn build_query_contains_public_params_and_signature() {
    let params = vec![("q", "艾尔登法环".to_string()), ("search_type", "link".to_string())];
    let qs = build_query("/bbs/app/api/general/search/v1", &params, 1699999999, "ABC123");
    assert!(qs.contains("hkey=MPH4F94"), "{}", qs);
    assert!(qs.contains("_time=1699999999"), "{}", qs);
    assert!(qs.contains("nonce=ABC123"), "{}", qs);
    assert!(qs.contains("client_type=heybox_chat"), "{}", qs);
    assert!(qs.contains("version=999.0.3"), "{}", qs);
    assert!(qs.contains("build=783"), "{}", qs);
    assert!(qs.contains("x_app=heybox_chat"), "{}", qs);
    assert!(qs.contains("imei=58dcf9f48bba35a0"), "{}", qs);
}

#[test]
fn build_query_encodes_chinese_and_spaces() {
    let params = vec![("q", "艾尔登 法环".to_string())];
    let qs = build_query("/bbs/app/api/general/search/v1", &params, 1699999999, "ABC123");
    assert!(qs.contains("q=%E8%89%BE%E5%B0%94%E7%99%BB%20%E6%B3%95%E7%8E%AF"), "{}", qs);
}

#[test]
fn build_query_signs_the_endpoint_passed() {
    let params: Vec<(&str, String)> = vec![];
    let qs = build_query("/bbs/app/link/tree", &params, 1699999999, "ABC123");
    assert!(qs.contains("hkey=24TKK82"), "{}", qs);
}
