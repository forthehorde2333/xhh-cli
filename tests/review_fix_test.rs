mod common;
use common::spawn_mock;
use std::io::{Read, Write};

fn write_test_png(dir: &std::path::Path) -> std::path::PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&10u32.to_be_bytes());
    png.extend_from_slice(&20u32.to_be_bytes());
    png.extend_from_slice(&[0u8; 16]);
    let p = dir.join("t.png");
    std::fs::write(&p, png).unwrap();
    p
}

fn make_home_with_cookie(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("xhh-rev-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::write(dir.join("bin").join("cookies.json"), r#"{"cookie":"user_pkey=test-pkey; x_xhh_tokenid=tok","pkey":"test-pkey","heybox_id":"999888"}"#).unwrap();
    dir
}

#[test]
fn i1_upload_business_error_with_word_fengkong_returns_1_not_5() {
    let srv = spawn_mock(|_, req| {
        if req.path.ends_with("upload/info/v2") {
            return (200, vec![], r#"{"status":"failed","msg":"触发风控策略拒绝"}"#.to_string());
        }
        (200, vec![], r#"{"status":"ok","result":{}}"#.to_string())
    });
    let home = make_home_with_cookie("i1up");
    let png = write_test_png(&home);
    let bin = env!("CARGO_BIN_EXE_xhh-search");
    let out = std::process::Command::new(bin)
        .env("XHH_HOME", &home).env("XHH_API_BASE_URL", &srv.base_url).env("XHH_COS_BASE_URL_OVERRIDE", &srv.base_url)
        .arg("upload").arg(&png).arg("--yes").arg("--json").output().unwrap();
    assert_eq!(out.status.code(), Some(1), "stdout={}", String::from_utf8_lossy(&out.stdout));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["exit_code"], 1);

    // post --yes 图片上传阶段遇 show_captcha 必须退出 5
    let srv2 = spawn_mock(|_, req| {
        if req.path == "/bbs/app/profile/post/limits" {
            return (200, vec![], r#"{"status":"ok","result":{}}"#.to_string());
        }
        (200, vec![], r#"{"status":"show_captcha","msg":"captcha"}"#.to_string())
    });
    let out2 = std::process::Command::new(bin)
        .env("XHH_HOME", &home).env("XHH_API_BASE_URL", &srv2.base_url).env("XHH_COS_BASE_URL_OVERRIDE", &srv2.base_url)
        .args(["post", "--title", "t", "--text", "b", "--img", png.to_str().unwrap(), "--yes", "--json"]).output().unwrap();
    assert_eq!(out2.status.code(), Some(5), "stdout={}", String::from_utf8_lossy(&out2.stdout));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn i1_i6_upload_captcha_and_vote_coin_captcha_exit_5() {
    let bin = env!("CARGO_BIN_EXE_xhh-search");
    // upload 遇 show_captcha 退出 5
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"show_captcha","msg":"captcha"}"#.to_string()));
    let home = make_home_with_cookie("capup");
    let png = write_test_png(&home);
    let o1 = std::process::Command::new(bin)
        .env("XHH_HOME", &home).env("XHH_API_BASE_URL", &srv.base_url).env("XHH_COS_BASE_URL_OVERRIDE", &srv.base_url)
        .arg("upload").arg(&png).arg("--yes").output().unwrap();
    assert_eq!(o1.status.code(), Some(5));

    // vote/coin --yes 遇 show_captcha 退出 5
    let o2 = std::process::Command::new(bin)
        .env("XHH_HOME", &home).env("XHH_API_BASE_URL", &srv.base_url)
        .args(["vote", "123", "--options", "1", "--yes"]).output().unwrap();
    assert_eq!(o2.status.code(), Some(5));
    let o3 = std::process::Command::new(bin)
        .env("XHH_HOME", &home).env("XHH_API_BASE_URL", &srv.base_url)
        .args(["coin", "123", "--yes"]).output().unwrap();
    assert_eq!(o3.status.code(), Some(5));

    // coin dry-run 必须 0 请求
    let before = srv.call_count();
    let o4 = std::process::Command::new(bin)
        .env("XHH_HOME", &home).env("XHH_API_BASE_URL", &srv.base_url)
        .args(["coin", "123"]).output().unwrap();
    assert_eq!(o4.status.code(), Some(0));
    assert_eq!(srv.call_count(), before);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn i2_limits_http403_show_captcha_exits_5() {
    let srv = spawn_mock(|_, _| (403, vec![], r#"{"status":"show_captcha","msg":"verify"}"#.to_string()));
    let home = make_home_with_cookie("lim403");
    let bin = env!("CARGO_BIN_EXE_xhh-search");
    let out = std::process::Command::new(bin)
        .env("XHH_HOME", &home).env("XHH_API_BASE_URL", &srv.base_url)
        .args(["limits", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(5), "stdout={}", String::from_utf8_lossy(&out.stdout));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn i2_client_get_json_preserves_client_error_variant() {
    // 走 get_json_typed 验证类型保留（新接口）
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"show_captcha","msg":"c"}"#.to_string()));
    let client = xiaoheihe_search::client::Client::with_cookie_and_base_url(None, &srv.base_url);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let err = rt.block_on(client.get_json_typed("/test", &[])).unwrap_err();
    assert_eq!(err.exit_code(), 5);
}

#[test]
fn i4_qr_poll_show_captcha_is_err_not_cancelled() {
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"show_captcha","msg":"verify"}"#.to_string()));
    let client = xiaoheihe_search::client::Client::with_cookie_and_base_url(None, &srv.base_url);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let err = rt.block_on(xiaoheihe_search::auth::qr_poll_once(&client, "qid", "web")).unwrap_err();
    assert_eq!(err.exit_code(), 5);
}

#[test]
fn i5_client_keeps_server_accepted_version_999_0_3_and_chrome_141_ua() {
    assert_eq!(xiaoheihe_search::client::UA_VERSION_CHECK.len() > 0, true);
    assert!(xiaoheihe_search::client::USER_AGENT.contains("Chrome/141"), "{}", xiaoheihe_search::client::USER_AGENT);
    let q = xiaoheihe_search::client::build_query("/a", &[], 1700000000, "NONCE");
    assert!(q.contains("version=999.0.3"), "{}", q);
}

#[test]
fn m3_redact_covers_cos_tokens_and_xml_tags() {
    let s = xiaoheihe_search::cookie::redact_secrets(r#"{"tmpSecretKey":"SK-SECRET","sessionToken":"TOK-SECRET","Authorization":"AUTH-SECRET"} <Error><Signature>SIG-SECRET</Signature><SecurityToken>SEC-TOK</SecurityToken></Error>"#);
    for secret in ["SK-SECRET", "TOK-SECRET", "AUTH-SECRET", "SIG-SECRET", "SEC-TOK"] {
        assert!(!s.contains(secret), "secret {} leaked in: {}", secret, s);
    }
}
