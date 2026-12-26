mod common;

mod auth_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
    use base64::Engine;
    use xhh_cli::auth::{
        build_login_cookie_base, clear_pending, encrypt_phone, extract_qr_param, load_pending, normalize_phone,
        parse_qr_state_response, pending_path, save_pending, sms_send, sms_verify, verify_2fa_with_client, QrPoll,
    };
    use xhh_cli::client::Client;
    use xhh_cli::cookie::CookieJar;
    use xhh_cli::cli::{parse_args, Command, LoginCommand};

    #[test]
    fn normalize_phone_validates_cn_and_international() {
        assert_eq!(normalize_phone("13800138000").unwrap(), "+8613800138000");
        assert_eq!(normalize_phone(" 13800138000 ").unwrap(), "+8613800138000");
        assert_eq!(normalize_phone("+8613800138000").unwrap(), "+8613800138000");
        for bad in ["123", "23800138000", "1380013800", "19999999999999999999"] {
            assert!(normalize_phone(bad).is_err(), "{}", bad);
        }
    }

    #[test]
    fn encrypt_phone_outputs_128_byte_pkcs1_block() {
        let p = normalize_phone("13800138000").unwrap();
        let a = encrypt_phone(&p).unwrap();
        let b = encrypt_phone(&p).unwrap();
        let raw_a = base64::engine::general_purpose::STANDARD.decode(&a).unwrap();
        assert_eq!(raw_a.len(), 128);
        assert_ne!(a, b, "PKCS#1 v1.5 encryption must use random padding");
    }

    #[test]
    fn parse_qr_state_handles_wait_ready_ok_cancel_and_need2fa() {
        let w: serde_json::Value = serde_json::from_str(r#"{"status":"ok","result":{"error":"wait"}}"#).unwrap();
        assert_eq!(parse_qr_state_response(&w), QrPoll::Wait);
        let r: serde_json::Value = serde_json::from_str(r#"{"status":"ok","result":{"error":"ready"}}"#).unwrap();
        assert_eq!(parse_qr_state_response(&r), QrPoll::Ready);
        let c: serde_json::Value = serde_json::from_str(r#"{"status":"ok","result":{"error":"cancel","error_msg":"取消"}}"#).unwrap();
        assert!(matches!(parse_qr_state_response(&c), QrPoll::Cancelled(_)));
        let ok: serde_json::Value = serde_json::from_str(r#"{"status":"ok","result":{"error":"ok","pkey":"PK","profile":{"nickname":"abc"}}}"#).unwrap();
        match parse_qr_state_response(&ok) {
            QrPoll::Ok { pkey, profile } => {
                assert_eq!(pkey, "PK");
                assert_eq!(profile["nickname"], "abc");
            }
            other => panic!("expected Ok, got {:?}", other),
        }
        let g: serde_json::Value = serde_json::from_str(r#"{"status":"need_google_check","result":{}}"#).unwrap();
        assert_eq!(parse_qr_state_response(&g), QrPoll::Need2fa);
    }

    #[test]
    fn extract_qr_param_finds_qr_and_rejects_missing() {
        assert_eq!(extract_qr_param("https://api.xiaoheihe.cn/account/qr_login/?qr=abc-123&app=web").unwrap(), "abc-123");
        assert_eq!(extract_qr_param("https://api.xiaoheihe.cn/account/qr_login/?app=web&qr=xyz%2F9").unwrap(), "xyz/9");
        assert!(extract_qr_param("https://api.xiaoheihe.cn/account/qr_login/?app=web").is_err());
    }

    #[test]
    fn pending_roundtrip_and_login_cookie_base() {
        let home = std::env::temp_dir().join(format!("xhh-auth-pending-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        assert!(pending_path(&home).ends_with(".xhh-pending-login.json"));
        assert!(load_pending(&home).is_none());
        save_pending(&home, &serde_json::json!({"kind":"2fa","cookies":"a=1"})).unwrap();
        assert_eq!(load_pending(&home).unwrap()["kind"], "2fa");
        clear_pending(&home);
        assert!(load_pending(&home).is_none());

        let jar = CookieJar::parse("x_xhh_tokenid=T1");
        let base = build_login_cookie_base(&jar, "PK9", "7788");
        assert_eq!(base.get("pkey"), Some("PK9"));
        assert_eq!(base.get("user_pkey"), Some("PK9"));
        assert_eq!(base.get("heybox_id"), Some("7788"));
        assert_eq!(base.get("x_xhh_tokenid"), Some("T1"));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[tokio::test]
    async fn sms_send_and_verify_use_rsa_phone_and_save_login() {
        let srv = spawn_mock(|_, req| {
            let val = if req.path == "/account/login_code/" {
                serde_json::json!({"status":"ok","result":{"pkey":"PK123","profile":{"heybox_id":12345,"nickname":"测试用户"},"account_detail":{"userid":12345}}})
            } else {
                serde_json::json!({"status":"ok","result":{"nickname":"测试用户"}})
            };
            (200, vec![], val.to_string())
        });
        let home = std::env::temp_dir().join(format!("xhh-sms-verify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let client = Client::with_cookie_and_base_url(None, &srv.base_url);
        sms_send(&client, "13800138000").await.unwrap();
        let (jar, profile) = sms_verify(&client, &home, "13800138000", "246810").await.unwrap();
        assert!(xhh_cli::cookie::load_store(&home).has_user_pkey(), "must persist into given home");
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(profile["nickname"], "测试用户");
        assert!(jar.has_user_pkey());
        assert_eq!(jar.get("user_pkey"), Some("PK123"));
        assert_eq!(jar.get("pkey"), Some("PK123"));
        assert_eq!(jar.get("heybox_id"), Some("12345"));

        let reqs = srv.requests.lock().unwrap();
        assert_eq!(reqs.len(), 3, "send + verify + restore_login");
        let send_req = &reqs[0];
        assert_eq!(send_req.path, "/account/get_login_code/");
        let enc1 = send_req.form_param("phone_num").expect("phone_num in form body");
        assert!(!send_req.body.contains("13800138000"), "plaintext phone must not appear");
        assert!(!enc1.is_empty());

        let verify_req = &reqs[1];
        assert_eq!(verify_req.path, "/account/login_code/");
        assert_eq!(verify_req.query_param("code").as_deref(), Some("246810"));
        assert_eq!(verify_req.query_param("is_new_device").as_deref(), Some("1"));
        assert!(verify_req.form_param("phone_num").is_some());
        assert!(!verify_req.body.contains("13800138000"));
    }

    #[tokio::test]
    async fn sms_verify_rejects_mismatched_userid() {
        let srv = spawn_mock(|_, _| (200, vec![], serde_json::json!({"status":"ok","result":{"pkey":"PK1","profile":{"heybox_id":111},"account_detail":{"userid":222}}}).to_string()));
        let client = Client::with_cookie_and_base_url(None, &srv.base_url);
        let err = sms_verify(&client, std::env::temp_dir().join("xhh-unused").as_path(), "13800138000", "123456").await.unwrap_err();
        assert!(err.to_string().contains("校验失败"), "{}", err);
    }

    #[tokio::test]
    async fn verify_2fa_uses_pending_cookies_and_clears_pending() {
        let home = std::env::temp_dir().join(format!("xhh-2fa-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        save_pending(&home, &serde_json::json!({"kind":"2fa","cookies":"user_pkey=PK_HALF; a=1"})).unwrap();
        let srv = spawn_mock(|_, req| {
            assert!(req.header("Cookie").unwrap_or("").contains("user_pkey=PK_HALF"));
            (200, vec![], serde_json::json!({"status":"ok","result":{"pkey":"PK_FULL"}}).to_string())
        });
        let client = Client::with_cookie_and_base_url(Some("user_pkey=PK_HALF; a=1".into()), &srv.base_url);
        let jar = verify_2fa_with_client(&client, &home, "654321").await.unwrap();
        assert!(jar.has_user_pkey());
        assert!(load_pending(&home).is_none(), "pending must be cleared after 2fa");
        let saved = xhh_cli::cookie::load_store(&home);
        assert!(saved.has_user_pkey());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn cli_login_and_logout_parsing() {
        let c = parse_args(&["login".into(), "qr".into(), "--timeout".into(), "60".into(), "--json".into()]).unwrap();
        match c {
            Command::Login(LoginCommand::Qr { timeout, json }) => { assert_eq!(timeout, 60); assert!(json); }
            _ => panic!("wrong command"),
        }
        assert!(parse_args(&["login".into(), "verify".into(), "13800138000".into()]).is_err());
        let v = parse_args(&["login".into(), "verify".into(), "13800138000".into(), "123456".into()]).unwrap();
        assert!(matches!(v, Command::Login(LoginCommand::Verify { .. })));
        let out = parse_args(&["logout".into(), "--all".into(), "--json".into()]).unwrap();
        assert!(matches!(out, Command::Logout { all: true, json: true }));
        let imp = parse_args(&["login".into(), "import-cookie".into(), "--stdin".into(), "--json".into()]).unwrap();
        assert!(matches!(imp, Command::Login(LoginCommand::ImportCookie { stdin: true, .. })));
        assert!(parse_args(&["login".into(), "unknown-sub".into()]).unwrap_err().code == 2);
        assert!(matches!(parse_args(&["login".into(), "token".into(), "--json".into()]).unwrap(), Command::Login(LoginCommand::Token { json: true })));
        assert!(matches!(parse_args(&["login".into(), "token".into(), "--json".into()]).unwrap(), Command::Login(LoginCommand::Token { json: true })));
    }

    #[test]
    fn parse_qr_state_reads_pkey_from_set_cookie_when_body_lacks_it() {
        let env: serde_json::Value = serde_json::from_str(r#"{"status":"ok","result":{"error":"ok","profile":{"nickname":"abc","heybox_id":"123"}}}"#).unwrap();
        let set_cookies = vec!["pkey=FROM_SET_COOKIE_123; Path=/; HttpOnly".to_string()];
        match xhh_cli::auth::parse_qr_state_response_with_cookies(&env, &set_cookies) {
            QrPoll::Ok { pkey, profile } => {
                assert_eq!(pkey, "FROM_SET_COOKIE_123");
                assert_eq!(profile["nickname"], "abc");
            }
            other => panic!("expected Ok from Set-Cookie, got {:?}", other),
        }
    }

    #[test]
    fn extract_query_param_reads_app_from_qr_url() {
        assert_eq!(xhh_cli::auth::extract_query_param("https://api.xiaoheihe.cn/account/qr_login/?qr=abc&app=heybox_chat", "app").as_deref(), Some("heybox_chat"));
        assert_eq!(xhh_cli::auth::extract_query_param("https://api.xiaoheihe.cn/account/qr_login/?qr=abc", "app"), None);
    }

    #[tokio::test]
    async fn finalize_login_session_returns_err_when_save_store_fails() {
        let srv = super::common::spawn_mock(|_, _| (200, vec![("Set-Cookie".to_string(), "user_pkey=PK_NEW_FROM_SRV; Path=/".to_string())], r#"{"status":"ok","result":{"nickname":"NewNick","heybox_id":"555"}}"#.to_string()));
        let home = std::env::temp_dir().join(format!("xhh-fin-fail-{}-{}", std::process::id(), chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        std::fs::create_dir_all(home.join("bin/cookies.json")).unwrap();
        xhh_cli::auth::save_pending(&home, &serde_json::json!({"kind":"qr"})).unwrap();
        let client = xhh_cli::client::Client::with_cookie_and_base_url(None, &srv.base_url);
        let base = CookieJar::parse("user_pkey=PK_BASE");
        let r = xhh_cli::auth::finalize_login_session(&client, &home, &base, &serde_json::json!({})).await;
        assert!(r.is_err(), "expected save_store failure to return Err");
        assert!(xhh_cli::auth::load_pending(&home).is_some(), "pending must be kept on failure");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn save_pending_is_atomic_and_never_leaves_tmp_files() {
        let home = std::env::temp_dir().join(format!("xhh-pend-atomic-{}-{}", std::process::id(), chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        std::fs::create_dir_all(&home).unwrap();
        for i in 0..50 {
            save_pending(&home, &serde_json::json!({"kind":"2fa","i":i,"cookies":"user_pkey=PK_SECRET"})).unwrap();
            let loaded = xhh_cli::auth::load_pending(&home).unwrap();
            assert_eq!(loaded["i"], i);
        }
        let leftovers: Vec<_> = std::fs::read_dir(&home).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.contains(".tmp")).collect();
        assert!(leftovers.is_empty(), "leftover tmp files: {:?}", leftovers);
        let _ = std::fs::remove_dir_all(&home);
    }

}

mod cdp_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use xhh_cli::auth::{filter_xhh_cookies, http_get_json_loopback, run_cdp_collect};

    #[test]
    fn http_get_json_loopback_parses_keepalive_response() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let body = b"{\"webSocketDebuggerUrl\":\"ws://127.0.0.1/devtools/browser/abc\"}";
            let hdr = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n", body.len());
            s.write_all(hdr.as_bytes()).unwrap();
            s.write_all(body).unwrap();
            s.flush().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1500)); // hold connection open like keep-alive
        });
        std::thread::sleep(std::time::Duration::from_millis(30));
        let v = http_get_json_loopback(port, "/json/version").unwrap();
        assert_eq!(v["webSocketDebuggerUrl"], "ws://127.0.0.1/devtools/browser/abc");
    }

    #[test]
    fn filter_xhh_cookies_filters_domain_and_empty_values() {
        let v = serde_json::json!({
            "cookies": [
                {"name":"a","value":"1","domain":".xiaoheihe.cn"},
                {"name":"b","value":"2","domain":"api.xiaoheihe.cn"},
                {"name":"c","value":"","domain":".xiaoheihe.cn"},
                {"name":"d","value":"3","domain":".evilxiaoheihe.cn"},
                {"name":"e","value":"4","domain":"example.com"}
            ]
        });
        let jar = filter_xhh_cookies(&v);
        assert_eq!(jar.get("a"), Some("1"));
        assert_eq!(jar.get("b"), Some("2"));
        assert_eq!(jar.get("c"), None);
        assert_eq!(jar.get("d"), None);
        assert_eq!(jar.get("e"), None);
    }

    #[test]
    fn run_cdp_collect_talks_to_mock_cdp_server() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            let mut cookie_calls = 0;
            loop {
                let msg = match ws.read() {
                    Ok(m) => m,
                    Err(_) => break,
                };
                let Ok(text) = msg.into_text() else { break };
                let v: serde_json::Value = serde_json::from_str(&text).unwrap();
                let id = v["id"].as_u64().unwrap();
                let method = v["method"].as_str().unwrap_or("").to_string();
                let result = match method.as_str() {
                    "Target.createTarget" => serde_json::json!({"targetId":"t1"}),
                    "Target.attachToTarget" => serde_json::json!({"sessionId":"s1"}),
                    "Network.getAllCookies" => {
                        cookie_calls += 1;
                        if cookie_calls >= 2 {
                            serde_json::json!({"cookies":[{"name":"x_xhh_tokenid","value":"TOK_CDP","domain":".xiaoheihe.cn"}]})
                        } else {
                            serde_json::json!({"cookies":[]})
                        }
                    }
                    _ => serde_json::json!({}),
                };
                let reply = serde_json::json!({"id": id, "result": result}).to_string();
                ws.send(tungstenite::Message::Text(reply.into())).unwrap();
                let _ = ws.flush();
            }
        });
        let ws_url = format!("ws://{}/devtools/browser/test", addr);
        let jar = run_cdp_collect(&ws_url, "https://www.xiaoheihe.cn/app/bbs/home", 5, std::time::Duration::from_millis(1)).unwrap();
        assert_eq!(jar.get("x_xhh_tokenid"), Some("TOK_CDP"));
        drop(jar);
        handle.join().unwrap();
    }

}

mod audit_cdp_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    #[test]
    fn cdp_collect_survives_slow_partial_frame_and_checks_cookies_immediately() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let ws_url = format!("ws://{}/devtools/browser/test", addr);

        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            loop {
                let msg = match ws.read() {
                    Ok(m) => m,
                    Err(_) => break,
                };
                let txt = match msg.into_text() { Ok(t) => t.to_string(), Err(_) => continue };
                let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
                let id = v["id"].as_u64().unwrap_or(0);
                let method = v["method"].as_str().unwrap_or("");
                match method {
                    "Target.createTarget" => {
                        let r = format!(r#"{{"id":{},"result":{{"targetId":"T1"}}}}"#, id);
                        ws.send(tungstenite::Message::Text(r.into())).unwrap();
                    }
                    "Target.attachToTarget" => {
                        let r = format!(r#"{{"id":{},"result":{{"sessionId":"S1"}}}}"#, id);
                        ws.send(tungstenite::Message::Text(r.into())).unwrap();
                    }
                    "Page.navigate" => {
                        // 把原始响应字节分两段发送，中间间隔 350ms（超过旧的 300ms socket 超时）
                        let payload = format!(r#"{{"id":{},"result":{{"frameId":"F1"}}}}"#, id);
                        let mut full = Vec::new();
                        let b = payload.as_bytes();
                        full.push(0x81);
                        if b.len() < 126 { full.push(b.len() as u8); } else { full.push(126); full.extend_from_slice(&(b.len() as u16).to_be_bytes()); }
                        full.extend_from_slice(b);
                        let tcp: &mut TcpStream = ws.get_mut();
                        tcp.write_all(&full[..3]).unwrap();
                        tcp.flush().unwrap();
                        std::thread::sleep(Duration::from_millis(350));
                        tcp.write_all(&full[3..]).unwrap();
                        tcp.flush().unwrap();
                    }
                    "Network.getAllCookies" => {
                        let r = format!(r#"{{"id":{},"result":{{"cookies":[{{"name":"x_xhh_tokenid","value":"TOK_CDP_TEST","domain":".xiaoheihe.cn"}}]}}}}"#, id);
                        ws.send(tungstenite::Message::Text(r.into())).unwrap();
                        // 第 1 次拿到 cookie 后直接关闭本测试服务端
                        break;
                    }
                    _ => {
                        let r = format!(r#"{{"id":{},"result":{{}}}}"#, id);
                        ws.send(tungstenite::Message::Text(r.into())).unwrap();
                    }
                }
            }
        });

        let start = Instant::now();
        let jar = xhh_cli::auth::run_cdp_collect(&ws_url, "https://www.xiaoheihe.cn/app/bbs/home", 5, Duration::from_millis(800));
        let elapsed = start.elapsed();
        let _ = handle.join();
        let jar = jar.expect("run_cdp_collect should succeed on 350ms split frame");
        assert_eq!(jar.get("x_xhh_tokenid"), Some("TOK_CDP_TEST"));
        assert!(elapsed < Duration::from_millis(800), "did not check cookies before sleeping: {:?}", elapsed);
    }


}

