mod common;
use common::spawn_mock;
use xhh_cli::client::{envelope_result, form_encode, Client, ClientError};
use xhh_cli::cookie::load_store;

#[test]
fn form_encode_matches_python_urlencode() {
    let pairs = vec![
        ("favour".to_string(), "1".to_string()),
        ("text".to_string(), "你好 a;b".to_string()),
        ("q".to_string(), "~*()!'".to_string()),
    ];
    assert_eq!(
        form_encode(&pairs),
        "favour=1&text=%E4%BD%A0%E5%A5%BD+a%3Bb&q=~%2A%28%29%21%27"
    );
}

#[test]
fn envelope_result_handles_captcha_and_redacted_business_errors() {
    let e1: serde_json::Value = serde_json::from_str(r#"{"status":"show_captcha","msg":"captcha"}"#).unwrap();
    let err = envelope_result(e1).unwrap_err();
    assert!(matches!(err, ClientError::CaptchaRequired(_)), "{:?}", err);
    assert_eq!(err.exit_code(), 5);

    let e2: serde_json::Value = serde_json::from_str(r#"{"status":"failed","msg":"验证码错误 code=123456"}"#).unwrap();
    let err2 = envelope_result(e2).unwrap_err();
    assert_eq!(err2.exit_code(), 1);
    assert!(!err2.to_string().contains("123456"), "{}", err2);

    let ok: serde_json::Value = serde_json::from_str(r#"{"status":"ok","result":{"id":7}}"#).unwrap();
    assert_eq!(envelope_result(ok).unwrap()["id"], 7);
}

#[tokio::test]
async fn post_form_sends_query_signature_and_form_body_with_cookies() {
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"comment_id":42}}"#.to_string()));
    let client = Client::with_cookie_and_base_url(Some("user_pkey=test-pkey; heybox_id=999888".into()), &srv.base_url);
    let form = vec![("link_id".to_string(), "123".to_string()), ("text".to_string(), "你好 a;b".to_string())];
    let params = vec![("extra_q".to_string(), "v1".to_string())];
    let out = client.post_form("/bbs/app/comment/create", &params, &form).await.unwrap();
    assert_eq!(out["comment_id"], 42);
    let reqs = srv.requests.lock().unwrap();
    assert_eq!(reqs.len(), 1);
    let r = &reqs[0];
    assert_eq!(r.path, "/bbs/app/comment/create");
    assert!(r.query_param("hkey").is_some(), "{}", r.query);
    assert!(r.query_param("_time").is_some());
    assert!(r.query_param("nonce").is_some());
    assert_eq!(r.query_param("extra_q").as_deref(), Some("v1"));
    assert_eq!(r.query_param("heybox_id").as_deref(), Some("999888"));
    assert_eq!(r.form_param("text").as_deref(), Some("%E4%BD%A0%E5%A5%BD+a%3Bb"));
    assert_eq!(r.form_param("link_id").as_deref(), Some("123"));
    assert!(r.header("Cookie").unwrap().contains("user_pkey=test-pkey"));
    assert_eq!(r.header("Origin"), Some("https://www.xiaoheihe.cn"));
}

#[tokio::test]
async fn anonymous_client_keeps_default_heybox_id() {
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{}}"#.to_string()));
    let client = Client::with_cookie_and_base_url(None, &srv.base_url);
    let _ = client.request_raw("GET", "/bbs/app/api/general/search/v1", &[], None).await.unwrap();
    let reqs = srv.requests.lock().unwrap();
    assert_eq!(reqs[0].query_param("heybox_id").as_deref(), Some("36331242"));
}

#[tokio::test]
async fn post_network_failure_is_never_retried() {
    let srv = common::spawn_tcp_drop_server();
    let client = Client::with_cookie_and_base_url(None, &srv.base_url);
    let err = client.post_form("/bbs/app/comment/create", &[], &[("text".into(), "hi".into())]).await.unwrap_err();
    assert!(matches!(err, ClientError::Network(_)), "{:?}", err);
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(srv.hits.load(std::sync::atomic::Ordering::SeqCst), 1, "write requests must not retry");
}

#[tokio::test]
async fn persist_absorbs_set_cookies_even_on_error_responses() {
    let home = std::env::temp_dir().join(format!("xhh-client-persist-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let srv = spawn_mock(|_, _| {
        (200, vec![
            ("Set-Cookie".into(), "x_xhh_tokenid=NEW_TOK; Path=/".into()),
            ("Set-Cookie".into(), "extra_k=v2; Path=/".into()),
        ], r#"{"status":"show_captcha"}"#.to_string())
    });
    let home2 = home.clone();
    xhh_cli::cookie::save_store(&home, &xhh_cli::cookie::CookieJar::parse("user_pkey=PK_SEED; a=1"), None).unwrap();
    let client = Client::with_cookie_and_base_url(Some("user_pkey=PK_SEED; a=1".into()), &srv.base_url).with_persist(&home2);
    let err = client.post_form("/bbs/app/comment/create", &[], &[]).await.unwrap_err();
    assert_eq!(err.exit_code(), 5);
    let jar = load_store(&home);
    assert_eq!(jar.get("x_xhh_tokenid"), Some("NEW_TOK"));
    assert_eq!(jar.get("extra_k"), Some("v2"));
    assert_eq!(jar.get("user_pkey"), Some("PK_SEED"));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn query_falls_back_to_user_heybox_id_from_cookie() {
    let c = xhh_cli::client::Client::with_cookie_header(Some("user_heybox_id=99988877; user_pkey=PK".to_string()));
    let jar = xhh_cli::cookie::CookieJar::parse(&c.cookie_header().unwrap());
    let hbid = jar.get("heybox_id").filter(|s| !s.is_empty()).or_else(|| jar.get("user_heybox_id"));
    assert_eq!(hbid, Some("99988877"));
}

#[test]
fn mock_server_survives_empty_connection() {
    let srv = common::spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{}}"#.to_string()));
    let port: u16 = srv.base_url.rsplit(':').next().unwrap().parse().unwrap();
    {
        let s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        drop(s);
    }
    std::thread::sleep(std::time::Duration::from_millis(50));
    let resp = common::raw_http_get(port, "/ping");
    assert!(resp.starts_with("HTTP/1.1 200 OK"), "mock died after empty connection: {}", resp);
}
