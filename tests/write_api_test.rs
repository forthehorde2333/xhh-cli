mod common;
use common::spawn_mock;
use std::process::Command;
use xiaoheihe_search::write_api::{comment_form, comment_support_form, favour_form};

fn run_bin(args: &[&str], home: &std::path::Path, base_url: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_xhh-search"))
        .args(args)
        .env("XHH_HOME", home)
        .env("XHH_API_BASE_URL", base_url)
        .output()
        .expect("run xhh-search binary")
}

fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("xhh-write-test-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn comment_form_validates_text_and_joins_images() {
    assert!(comment_form("123", "   ", "-1", "-1", &[]).is_err());
    assert!(comment_form("abc", "hi", "-1", "-1", &[]).is_err());
    let f = comment_form("123", "你好", "456", "789", &["u1".into(), "u2".into()]).unwrap();
    let get = |k: &str| f.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.as_str()).unwrap();
    assert_eq!(get("is_cy"), "0");
    assert_eq!(get("link_id"), "123");
    assert_eq!(get("reply_id"), "456");
    assert_eq!(get("root_id"), "789");
    assert_eq!(get("text"), "你好");
    assert_eq!(get("imgs"), "u1;u2");
}

#[test]
fn favour_and_support_forms_map_flags() {
    let like = favour_form("123", 1, true, None);
    assert!(like.contains(&("favour_type".into(), "1".into())));
    assert!(like.contains(&("favour".into(), "1".into())));
    let undo_fav = favour_form("123", 2, false, Some("55"));
    assert!(undo_fav.contains(&("favour_type".into(), "2".into())));
    assert!(undo_fav.contains(&("favour".into(), "0".into())));
    assert!(undo_fav.contains(&("folder_id".into(), "55".into())));
    let s = comment_support_form("777", None);
    assert_eq!(s, vec![("comment_id".to_string(), "777".to_string())]);
}

#[test]
fn dry_run_never_sends_network_requests_even_with_login_cookie() {
    let srv = spawn_mock(|_, _| (200, vec![], "{\"status\":\"ok\",\"result\":{}}".into()));
    let home = tmp_dir("dry");
    // Even if logged in locally, dry-run must not send
    xiaoheihe_search::cookie::save_store(&home, &xiaoheihe_search::cookie::CookieJar::parse("user_pkey=PK_SECRET"), None).unwrap();

    let cases: Vec<Vec<&str>> = vec![
        vec!["comment", "198769120", "--text", "测试评论", "--img", "https://img/1.png", "--json"],
        vec!["like", "198769120", "--json"],
        vec!["like", "198769120", "--undo"],
        vec!["fav", "198769120", "--folder", "9"],
        vec!["like-comment", "555", "--link", "198769120"],
    ];
    for args in &cases {
        let out = run_bin(args, &home, &srv.base_url);
        assert!(out.status.success(), "args {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("dry_run: true") || stdout.contains("\"dry_run\":true"), "stdout={}", stdout);
    }
    assert_eq!(srv.call_count(), 0, "dry-run must never call network");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn param_errors_exit_2_and_dry_run_works_when_logged_out() {
    let srv = spawn_mock(|_, _| (200, vec![], "{}".into()));
    let home = tmp_dir("param");
    let out1 = run_bin(&["comment", "123", "--text", "   "], &home, &srv.base_url);
    assert_eq!(out1.status.code(), Some(2));
    let out2 = run_bin(&["like", "abc"], &home, &srv.base_url);
    assert_eq!(out2.status.code(), Some(2));
    let out3 = run_bin(&["like-comment", "123", "--undo"], &home, &srv.base_url);
    assert_eq!(out3.status.code(), Some(2));
    // Logged out dry-run still previews and exits 0
    let out4 = run_bin(&["comment", "123", "--text", "hello"], &home, &srv.base_url);
    assert!(out4.status.success());
    assert_eq!(srv.call_count(), 0);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn yes_without_login_exits_1_and_sends_nothing() {
    let srv = spawn_mock(|_, _| (200, vec![], "{\"status\":\"ok\"}".into()));
    let home = tmp_dir("nologin");
    let out = run_bin(&["like", "123", "--yes", "--json"], &home, &srv.base_url);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("未登录") || String::from_utf8_lossy(&out.stderr).contains("未登录"));
    assert_eq!(srv.call_count(), 0);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn yes_with_login_sends_once_and_maps_captcha_to_exit_5() {
    let mode = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let m2 = mode.clone();
    let srv = spawn_mock(move |_, _| {
        if m2.load(std::sync::atomic::Ordering::SeqCst) {
            (200, vec![], "{\"status\":\"show_captcha\"}".into())
        } else {
            (200, vec![], "{\"status\":\"ok\",\"result\":{\"comment_id\":777}}".into())
        }
    });
    let home = tmp_dir("yes");
    xiaoheihe_search::cookie::save_store(&home, &xiaoheihe_search::cookie::CookieJar::parse("user_pkey=test-pkey; heybox_id=42"), None).unwrap();

    let out = run_bin(&["comment", "123", "--text", "你好世界", "--yes", "--json"], &home, &srv.base_url);
    assert!(out.status.success(), "stderr={} out={}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    assert_eq!(srv.call_count(), 1);
    assert!(String::from_utf8_lossy(&out.stdout).contains("777"));

    mode.store(true, std::sync::atomic::Ordering::SeqCst);
    let out2 = run_bin(&["like", "123", "--yes"], &home, &srv.base_url);
    assert_eq!(out2.status.code(), Some(5), "show_captcha should map to exit code 5, stderr={}", String::from_utf8_lossy(&out2.stderr));
    assert_eq!(srv.call_count(), 2, "write request on captcha must not auto-retry");
    std::fs::remove_dir_all(&home).unwrap();
}
