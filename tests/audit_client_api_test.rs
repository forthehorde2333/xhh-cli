mod common;
use common::spawn_mock;
use xhh_cli::client::{Client, ClientError};

#[tokio::test]
async fn p_captcha_always_maps_to_exit_5_and_no_retry() {
    for code in [200u16, 400, 403, 429, 500, 502] {
        let srv = spawn_mock(move |_, _| (code, vec![], r#"{"status":"show_captcha","msg":"captcha"}"#.to_string()));
        let c = Client::with_cookie_and_base_url(None, &srv.base_url);
        let c0 = srv.call_count();
        let e1 = c.request_raw("GET", "/g", &[], None).await.unwrap_err();
        assert_eq!(e1.exit_code(), 5);
        assert_eq!(srv.call_count() - c0, 1, "GET captcha should not retry (http {})", code);

        let c1 = srv.call_count();
        let e2 = c.request_raw("POST", "/p", &[], Some(&[])).await.unwrap_err();
        assert_eq!(e2.exit_code(), 5);
        assert_eq!(srv.call_count() - c1, 1, "POST captcha must never retry");

        let e3 = c.get_json_typed("/g", &[]).await.unwrap_err();
        assert_eq!(e3.exit_code(), 5);
        let e4 = c.post_form("/p", &[], &[]).await.unwrap_err();
        assert_eq!(e4.exit_code(), 5);
        let e6 = xhh_cli::api::comments(&c, "123", 1, 10, "hot").await.unwrap_err();
        assert_eq!(e6.exit_code(), 5);
        // 每个 GET 单次尝试无 800ms 重试：7 个调用（GET/POST/get_json_typed/post_form/get_json/comments）中 5 个是 GET
    }
    // 嵌套 result.status=show_captcha 不拦截
    let srv2 = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"status":"show_captcha"}}"#.to_string()));
    let c2 = Client::with_cookie_and_base_url(None, &srv2.base_url);
    assert!(c2.post_form("/p", &[], &[]).await.is_ok());
}

#[tokio::test]
async fn html_4xx_is_not_retried_but_503_is() {
    let srv403 = spawn_mock(|_, _| (403, vec![("Content-Type".to_string(), "text/html".to_string())], "<html>Forbidden</html>".to_string()));
    let c1 = Client::with_cookie_and_base_url(None, &srv403.base_url);
    assert!(c1.request_raw("GET", "/a", &[], None).await.is_err());
    assert_eq!(srv403.call_count(), 1, "HTML 403 must not retry");

    let srv500 = spawn_mock(|_, _| (503, vec![], "Service Unavailable".to_string()));
    let c2 = Client::with_cookie_and_base_url(None, &srv500.base_url);
    assert!(c2.request_raw("GET", "/a", &[], None).await.is_err());
    assert_eq!(srv500.call_count(), 2, "HTTP 503 GET should retry once");
    let before_post = srv500.call_count();
    assert!(c2.request_raw("POST", "/p", &[], Some(&[])).await.is_err());
    assert_eq!(srv500.call_count() - before_post, 1, "POST must not retry on 500");
}

#[test]
fn comments_cli_show_captcha_exits_5_with_json() {
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"show_captcha","msg":"captcha"}"#.to_string()));
    let home = std::env::temp_dir().join(format!("xhh-comments-captcha-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&home);
    for extra in [&["--json"][..], &[][..]] {
        let mut args = vec!["comments", "123"];
        args.extend_from_slice(extra);
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
            .env("XHH_HOME", &home)
            .env("XHH_API_BASE_URL", &srv.base_url)
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(5), "stderr={}", String::from_utf8_lossy(&out.stderr));
        if extra.contains(&"--json") {
            let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("stdout must be json");
            assert_eq!(v["ok"], false);
            assert_eq!(v["exit_code"], 5);
        }
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn p_captcha_matrix_all_methods_and_no_get_retry() {
    let statuses = [200, 201, 400, 401, 403, 429, 500, 502];
    for st in statuses {
        let srv = common::spawn_mock(move |_, _| (st, vec![], r#"{"status":"show_captcha","msg":"captcha"}"#.to_string()));
        let c = Client::with_cookie_and_base_url(Some("heybox_id=36331242".to_string()), &srv.base_url);
        let r1 = c.request_raw("GET", "/t", &[], None).await;
        assert!(matches!(r1, Err(ClientError::CaptchaRequired(_))), "GET status {} not captcha", st);
        assert_eq!(srv.call_count(), 1, "GET show_captcha must NOT retry: status {}", st);
        assert!(matches!(c.post_form("/t", &[], &[]).await, Err(ClientError::CaptchaRequired(_))), "POST status {}", st);
        let r3 = xhh_cli::api::search(&c, "q", "link", 5, 0, "", "").await;
        assert_eq!(r3.unwrap_err().exit_code(), 5, "search status {}", st);
        let r4 = xhh_cli::api::comments(&c, "123", 1, 20, "hot").await;
        assert_eq!(r4.unwrap_err().exit_code(), 5, "comments status {}", st);
    }
}

#[test]
fn search_and_comments_json_error_does_not_duplicate_stderr() {
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"show_captcha"}"#.to_string()));
    for args in [vec!["search", "q", "--json"], vec!["comments", "123", "--json"]] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
            .env("XHH_HOME", std::env::temp_dir().join(format!("xhh-errjson-{}", std::process::id())))
            .env("XHH_API_BASE_URL", &srv.base_url)
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(5), "args={:?}", args);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let v: serde_json::Value = serde_json::from_str(stdout.trim()).expect("stdout must be single JSON");
        assert_eq!(v["ok"], false);
        assert_eq!(v["exit_code"], 5);
        assert!(out.stderr.is_empty(), "stderr must be empty in --json mode, got: {}", String::from_utf8_lossy(&out.stderr));
    }
}
