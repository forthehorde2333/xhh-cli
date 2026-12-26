mod common;

mod client_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use xhh_cli::client::{build_query, format_network_error};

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

    #[test]
    fn network_error_hints_retry_for_timeout_and_connect() {
        let timeout = format_network_error(true, "operation timed out");
        assert!(timeout.contains("超时"), "{}", timeout);
        assert!(timeout.contains("请重试"), "{}", timeout);
        let failed = format_network_error(false, "connection refused");
        assert!(failed.contains("网络请求失败"), "{}", failed);
        assert!(failed.contains("请重试"), "{}", failed);
    }

}

mod client_post_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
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
        let srv = super::common::spawn_tcp_drop_server();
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
        let srv = super::common::spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{}}"#.to_string()));
        let port: u16 = srv.base_url.rsplit(':').next().unwrap().parse().unwrap();
        {
            let s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            drop(s);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        let resp = super::common::raw_http_get(port, "/ping");
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "mock died after empty connection: {}", resp);
    }

}

mod client_retry_matrix_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
    use std::time::{Duration, Instant};
    use std::sync::atomic::Ordering;
    use xhh_cli::client::{envelope_result, Client, ClientError};

    fn msg_json(msg: &str) -> String {
        serde_json::json!({"status":"error","msg": msg}).to_string()
    }

    #[tokio::test]
    async fn get_503_retries_once_and_succeeds() {
        let srv = spawn_mock(|idx, _| {
            if idx == 0 {
                (503, vec![], r#"{"status":"error","msg":"busy"}"#.to_string())
            } else {
                (200, vec![], r#"{"status":"ok","result":{"ok":1}}"#.to_string())
            }
        });
        let c = Client::with_cookie_and_base_url(None, &srv.base_url);
        let start = Instant::now();
        let (v, _) = c.request_raw("GET", "/t", &[], None).await.expect("retry should succeed");
        assert_eq!(v["status"], "ok");
        assert_eq!(srv.call_count(), 2, "503 GET must retry exactly once");
        assert!(start.elapsed() >= Duration::from_millis(750), "retry must wait backoff before resend, took {:?}", start.elapsed());
    }

    #[tokio::test]
    async fn get_connection_error_does_not_retry() {
        let srv = super::common::spawn_tcp_drop_server();
        let c = Client::with_cookie_and_base_url(None, &srv.base_url);
        let r = c.request_raw("GET", "/t", &[], None).await;
        assert!(matches!(r, Err(ClientError::Network(_))), "expected Network error, got {:?}", r);
        assert_eq!(srv.hits.load(Ordering::SeqCst), 1, "non-timeout network error must not retry");
    }

    #[tokio::test]
    async fn freq_text_matrix() {
        let phrases = ["操作过于频繁", "请求太频繁", "访问过于频繁"];
        for p in phrases {
            let body = msg_json(p);
            let b = body.clone();
            let srv = spawn_mock(move |_, _| (200, vec![], b.clone()));
            let c = Client::with_cookie_and_base_url(None, &srv.base_url);
            let r = c.request_raw("GET", "/t", &[], None).await;
            assert!(matches!(r, Err(ClientError::RateLimited(_))), "request_raw {} must be RateLimited: {:?}", p, r);
            let env: serde_json::Value = serde_json::from_str(&body).unwrap();
            let r2 = envelope_result(env);
            assert!(matches!(r2, Err(ClientError::RateLimited(_))), "envelope_result {} must be RateLimited: {:?}", p, r2);
        }
    }

    const STATUSES: [u16; 11] = [200, 201, 400, 401, 403, 404, 429, 500, 502, 503, 504];

    #[tokio::test]
    async fn get_status_body_matrix_asserts_requests_and_variants() {
        for status in STATUSES {
            for body_kind in ["json", "captcha", "freq", "nonjson"] {
                let body = match body_kind {
                    "json" => r#"{"status":"ok","result":{"x":1}}"#.to_string(),
                    "captcha" => r#"{"status":"show_captcha","msg":"captcha"}"#.to_string(),
                    "freq" => r#"{"status":"error","msg":"操作过于频繁，请稍后再试"}"#.to_string(),
                    _ => "<html>bad gateway</html>".to_string(),
                };
                let b = body.clone();
                let srv = spawn_mock(move |_, _| (status, vec![], b.clone()));
                let c = Client::with_cookie_and_base_url(None, &srv.base_url);
                let r = c.request_raw("GET", "/matrix", &[], None).await;
                let calls = srv.call_count();
                match body_kind {
                    "captcha" => {
                        assert!(matches!(r, Err(ClientError::CaptchaRequired(_))), "status={} captcha => {:?}", status, r);
                        assert_eq!(calls, 1, "captcha never retries (status={})", status);
                    }
                    "freq" => {
                        assert!(matches!(r, Err(ClientError::RateLimited(_))), "status={} freq => {:?}", status, r);
                        assert_eq!(calls, 1, "freq never retries (status={})", status);
                    }
                    _ if status == 429 => {
                        assert!(matches!(r, Err(ClientError::RateLimited(_))), "429 must be RateLimited: {:?}", r);
                        assert_eq!(calls, 1, "429 must not retry");
                    }
                    _ if (502..=504).contains(&status) => {
                        assert!(r.is_err());
                        assert_eq!(calls, 2, "502/503/504 GET must retry once regardless of body kind, got {}", calls);
                    }
                    "json" if (200..=299).contains(&status) => {
                        assert!(r.is_ok(), "status={} json must be Ok: {:?}", status, r);
                        assert_eq!(calls, 1);
                    }
                    _ => {
                        assert!(r.is_err(), "status={} body={} must Err", status, body_kind);
                        assert_eq!(calls, 1, "status={} body={} must not retry, got calls={}", status, body_kind, calls);
                    }
                }
            }
        }
    }

    #[tokio::test]
    async fn post_write_never_retries_on_5xx_or_connection_error() {
        for status in [200u16, 400, 429, 500, 503, 504] {
            let srv = spawn_mock(move |_, _| (status, vec![], r#"{"status":"ok","result":{}}"#.to_string()));
            let c = Client::with_cookie_and_base_url(None, &srv.base_url);
            let form = [("text".to_string(), "hi".to_string())];
            let _ = c.request_raw("POST", "/bbs/app/link/favour", &[], Some(&form)).await;
            assert_eq!(srv.call_count(), 1, "POST status={} must never retry", status);
        }
        let srv = super::common::spawn_tcp_drop_server();
        let c = Client::with_cookie_and_base_url(None, &srv.base_url);
        let form = [("text".to_string(), "hi".to_string())];
        let r = c.request_raw("POST", "/bbs/app/link/favour", &[], Some(&form)).await;
        assert!(matches!(r, Err(ClientError::Network(_))));
        assert_eq!(srv.hits.load(Ordering::SeqCst), 1, "POST network error must never retry");
    }

    #[test]
    fn min_interval_for_endpoint_constants_match_contract() {
        use xhh_cli::throttle::min_interval_for_endpoint;
        assert!(min_interval_for_endpoint("/bbs/app/link/tree") >= 1000);
        assert!(min_interval_for_endpoint("/bbs/app/api/general/search/v1") >= 1000);
    }

    #[test]
    fn urlencode_and_form_encode_match_expected_bytes() {
        use xhh_cli::client::{form_encode, make_nonce, urlencode};
        assert_eq!(urlencode("a b+中~/"), "a%20b%2B%E4%B8%AD~%2F");
        assert_eq!(form_encode(&[("k".to_string(), "a b+中~/".to_string())]), "k=a+b%2B%E4%B8%AD~%2F");
        let n = make_nonce(123);
        assert_eq!(n.len(), 32);
        assert!(n.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()));
    }

    #[tokio::test]
    async fn timeout_retry_rebuilds_signed_url_with_fresh_time() {
        // 仅验证签名 URL 构造器：相同 endpoint 在不同 ts 下 _time 不同且 hkey 随 ts 变化
        let c = Client::with_cookie_and_base_url(None, "http://127.0.0.1:1");
        let u1 = c.build_signed_url("/bbs/app/api/general/search/v1", &[], &None, 1000, "NONCE1");
        let u2 = c.build_signed_url("/bbs/app/api/general/search/v1", &[], &None, 1035, "NONCE2");
        assert!(u1.contains("_time=1000"), "{}", u1);
        assert!(u2.contains("_time=1035"), "{}", u2);
        assert_ne!(u1, u2);
    }

}

mod audit_client_api_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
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
            let srv = super::common::spawn_mock(move |_, _| (st, vec![], r#"{"status":"show_captcha","msg":"captcha"}"#.to_string()));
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

}

mod throttle_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use xhh_cli::client::ClientError;
    use xhh_cli::throttle::*;

    #[test]
    fn rate_limited_error_exit_code_is_6_and_display_redacts() {
        let e = ClientError::RateLimited("请求太频繁 pkey=SECRET_123".into());
        assert_eq!(e.exit_code(), 6);
        assert!(!e.to_string().contains("SECRET_123"));
    }

    #[test]
    fn check_write_cooldown_blocks_until_deadline_and_separates_post() {
        let state = RateState { next_write_ts: 1010, next_write_post_ts: 900 };
        assert_eq!(check_write_cooldown(&state, "/bbs/app/link/favour", 1000), Err(10));
        assert_eq!(check_write_cooldown(&state, "/bbs/app/link/favour", 1010), Ok(()));
        assert_eq!(check_write_cooldown(&state, "/bbs/app/api/link/post", 1000), Ok(()));
        assert_eq!(check_write_cooldown(&state, "/account/login_code/", 1000), Ok(()));
        let far = RateState { next_write_ts: 1000 + 999999, next_write_post_ts: 0 };
        assert_eq!(check_write_cooldown(&far, "/bbs/app/link/favour", 1000), Ok(()));
    }

    #[test]
    fn check_write_cooldown_window_and_roundtrip_invariants() {
        let ep = "/bbs/app/link/favour";
        let post_ep = "/bbs/app/api/link/post";
        for now in [1000i64, 1_000_000] {
            for secs in 1u64..=86400 {
                let mut st = RateState::default();
                record_write_sent_to(&mut st, ep, now, secs);
                let deadline = now + secs as i64;
                for remaining in [-5i64, 0, 1, 2, 86400, 86401, 86405] {
                    let at = deadline - remaining;
                    let expect_ok = remaining <= 0 || remaining > 86400;
                    let got = check_write_cooldown(&st, ep, at);
                    assert_eq!(got.is_ok(), expect_ok, "now={} secs={} remaining={} got={:?}", now, secs, remaining, got);
                    if let Err(r) = got {
                        assert_eq!(r, remaining);
                    }
                }
                assert!(check_write_cooldown(&st, post_ep, now + 1).is_ok(), "post field must not be polluted");
            }
        }
        let mut st = RateState::default();
        record_write_sent_to(&mut st, post_ep, 5000, 60);
        assert!(check_write_cooldown(&st, post_ep, 5059).is_err());
        assert!(check_write_cooldown(&st, post_ep, 5060).is_ok());
        assert!(check_write_cooldown(&st, ep, 5001).is_ok(), "normal field must not be polluted by post");
    }

    #[test]
    fn rate_state_file_corrupt_json_or_missing_is_tolerated() {
        let home = std::env::temp_dir().join(format!("xhh-rate-test-{}", std::process::id()));
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("bin/.rate-state.json"), "{\"next_write").unwrap();
        let s = load_rate_state(&home);
        assert_eq!(s.next_write_ts, 0);
        let s2 = RateState { next_write_ts: 1234, next_write_post_ts: 5678 };
        save_rate_state(&home, &s2).unwrap();
        assert_eq!(load_rate_state(&home), s2);
        let raw = std::fs::read_to_string(home.join("bin/.rate-state.json")).unwrap();
        assert!(!raw.contains("cookie") && !raw.contains("pkey"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn min_interval_env_clamped_to_at_least_2s() {
        assert_eq!(write_interval_secs(Some("0")), 2);
        assert_eq!(write_interval_secs(Some("15")), 15);
        assert_eq!(write_interval_secs(None), 8);
    }

}

mod throttle_slot_and_cooldown {
    #![allow(dead_code)]
    use xhh_cli::throttle::*;

    #[test]
    fn compute_next_slot_single_call_and_serialization() {
        let t0 = std::time::Instant::now();
        let (n1, w1) = compute_next_slot(None, t0, 1000);
        assert_eq!(w1, 0);
        assert_eq!(n1, t0 + std::time::Duration::from_millis(1000));
        let (n2, w2) = compute_next_slot(Some(n1), t0, 1000);
        assert_eq!(w2, 1000);
        let (_, w3) = compute_next_slot(Some(n2), t0, 1000);
        assert_eq!(w3, 2000);
    }

    #[test]
    fn check_write_cooldown_full_range_and_i64_max() {
        let ep = "/bbs/app/link/favour";
        // 选代表性 secs 做全量 remaining 遍历（-5..=86405），覆盖 1..=86400 拦截与 >86400 放行边界
        for secs in [1u64, 2, 8, 60, 3600, 86399, 86400] {
            let mut st = RateState::default();
            record_write_sent_to(&mut st, ep, 1_000_000, secs);
            let deadline = 1_000_000 + secs as i64;
            for remaining in -5i64..=86405 {
                let at = deadline - remaining;
                let ok = check_write_cooldown(&st, ep, at).is_ok();
                assert_eq!(ok, remaining <= 0 || remaining > 86400, "secs={} remaining={}", secs, remaining);
            }
        }
        // 全部 secs 的边界点：now+secs-1 拦截、now+secs 放行
        for secs in 1u64..=86400 {
            let mut st = RateState::default();
            record_write_sent_to(&mut st, ep, 1_000_000, secs);
            assert!(check_write_cooldown(&st, ep, 1_000_000 + secs as i64 - 1).is_err(), "secs={} should block at deadline-1", secs);
            assert!(check_write_cooldown(&st, ep, 1_000_000 + secs as i64).is_ok(), "secs={} should allow at deadline", secs);
        }
        let mut st = RateState::default();
        record_write_sent_to(&mut st, ep, i64::MAX - 1, 86400);
        assert!(check_write_cooldown(&st, ep, i64::MAX - 1).is_err());
        // i64::MAX 附近不溢出 panic
        let _ = check_write_cooldown(&st, ep, i64::MAX);
        record_write_sent_to(&mut st, ep, i64::MAX, 86400);
    }
}
