mod common;
use common::spawn_mock;
use base64::Engine;
use xiaoheihe_search::auth::{
    build_login_cookie_base, clear_pending, encrypt_phone, extract_qr_param, load_pending, normalize_phone,
    parse_qr_state_response, pending_path, save_pending, sms_send, sms_verify, verify_2fa_with_client, QrPoll,
};
use xiaoheihe_search::client::Client;
use xiaoheihe_search::cookie::CookieJar;
use xiaoheihe_search::cli::{parse_args, Command, LoginCommand};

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
    assert!(xiaoheihe_search::cookie::load_store(&home).has_user_pkey(), "must persist into given home");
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
    assert!(err.contains("校验失败"), "{}", err);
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
    let saved = xiaoheihe_search::cookie::load_store(&home);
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
    match xiaoheihe_search::auth::parse_qr_state_response_with_cookies(&env, &set_cookies) {
        QrPoll::Ok { pkey, profile } => {
            assert_eq!(pkey, "FROM_SET_COOKIE_123");
            assert_eq!(profile["nickname"], "abc");
        }
        other => panic!("expected Ok from Set-Cookie, got {:?}", other),
    }
}

#[test]
fn extract_query_param_reads_app_from_qr_url() {
    assert_eq!(xiaoheihe_search::auth::extract_query_param("https://api.xiaoheihe.cn/account/qr_login/?qr=abc&app=heybox_chat", "app").as_deref(), Some("heybox_chat"));
    assert_eq!(xiaoheihe_search::auth::extract_query_param("https://api.xiaoheihe.cn/account/qr_login/?qr=abc", "app"), None);
}

