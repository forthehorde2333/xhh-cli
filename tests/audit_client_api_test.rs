mod common;
use common::spawn_mock;
use xhh_cli::client::{Client, ClientError};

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
        let r5 = c.get_json_typed("/t", &[]).await;
        assert_eq!(r5.unwrap_err().exit_code(), 5, "get_json_typed status {}", st);
        let r6 = c.request_raw("POST", "/p", &[], Some(&[])).await;
        assert_eq!(r6.unwrap_err().exit_code(), 5, "POST status {}", st);
    }
    // 嵌套 result.status=show_captcha 不拦截
    let srv2 = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"status":"show_captcha"}}"#.to_string()));
    let c2 = Client::with_cookie_and_base_url(None, &srv2.base_url);
    assert!(c2.post_form("/p", &[], &[]).await.is_ok());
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
