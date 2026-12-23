mod common;
use common::spawn_mock;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn tmp_home(tag: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let p = std::env::temp_dir().join(format!("xhh-audit-wr-{}-{}-{}", tag, std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(home_bin(&p)).unwrap();
    std::fs::write(home_bin(&p).join("cookies.json"), serde_json::json!({"cookie":"user_pkey=PK_WRITE_TEST","pkey":"PK_WRITE_TEST"}).to_string()).unwrap();
    p
}
fn home_bin(p: &std::path::Path) -> PathBuf { p.join("bin") }

fn run_cli(home: &PathBuf, base: &str, args: &[&str]) -> (i32, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
        .env("XHH_HOME", home)
        .env("XHH_API_BASE_URL", base)
        .env("XHH_COS_BASE_URL_OVERRIDE", base)
        .args(args)
        .output()
        .unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
}

#[test]
fn write_result_json_shape_snapshot() {
    let home = tmp_home("snap");
    // dry-run
    let (code, stdout, _) = run_cli(&home, "http://127.0.0.1:1", &["comment", "123", "--text", "hi", "--json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["action"], "comment");
    assert_eq!(v["dry_run"], true);
    assert_eq!(v["ok"], true);
    assert_eq!(v["link_id"], "123");
    assert_eq!(v["preview"][0][0], "is_cy");

    let (code, stdout, _) = run_cli(&home, "http://127.0.0.1:1", &["like", "123", "--json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["action"], "like");
    assert_eq!(v["preview"][0][0], "favour_type");

    // --yes 实发到本地 mock
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"comment_id":"C_999","msg":"ok"}}"#.to_string()));
    for (args, _expected_path, action) in [
        (vec!["comment", "123", "--text", "hi", "--yes", "--json"], "/bbs/app/comment/create", "comment"),
        (vec!["like", "123", "--yes", "--json"], "/bbs/app/link/favour", "like"),
        (vec!["fav", "123", "--yes", "--json"], "/bbs/app/link/favour", "fav"),
        (vec!["like-comment", "77", "--link", "123", "--yes", "--json"], "/bbs/app/comment/support", "like-comment"),
    ] {
        let (code, stdout, _) = run_cli(&home, &srv.base_url, &args);
        assert_eq!(code, 0, "args={:?}", args);
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(v["action"], action);
        assert_eq!(v["dry_run"], false);
        assert_eq!(v["ok"], true);
        assert_eq!(v["preview"], serde_json::Value::Null);
        assert!(v.get("comment_id").is_some() && v.get("msg").is_some(), "missing WriteResult keys: {}", v);
        assert!(v["msg"].is_string());
        if action == "comment" {
            assert_eq!(v["comment_id"], "C_999");
        }
    }
    let reqs = srv.requests.lock().unwrap();
    assert_eq!(reqs.len(), 4);
    assert_eq!(reqs[0].path, "/bbs/app/comment/create");
    assert_eq!(reqs[1].path, "/bbs/app/link/favour");
    assert_eq!(reqs[2].path, "/bbs/app/link/favour");
    assert_eq!(reqs[3].path, "/bbs/app/comment/support");
    drop(reqs);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn all_write_json_failures_print_valid_json_matching_exit_code() {
    let empty_home = tmp_home("empty");
    let _ = std::fs::remove_file(empty_home.join("bin/cookies.json"));
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"max_words":1}}"#.to_string()));
    let home = tmp_home("jsonfail");
    for args in [
        &["vote", "123", "--options", "", "--yes", "--json"][..],
        &["coin", "abc", "--yes", "--json"][..],
        &["post", "--title", "T", "--text", "B", "--img", "nonexistent_xhh_audit.png", "--yes", "--json"][..],
        &["upload", "nonexistent_xhh_audit.png", "--yes", "--json"][..],
        &["post", "--title", "T", "--text", "too long text", "--yes", "--json"][..],
    ] {
        let (code, stdout, stderr) = run_cli(&home, &srv.base_url, args);
        assert_ne!(code, 0);
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("args={:?} code={} not json: {} stderr={} err={}", args, code, stdout, stderr, e));
        assert_eq!(v["ok"], false, "args={:?}", args);
        assert_eq!(v["exit_code"], code, "args={:?}", args);
    }
    let (code, stdout, _) = run_cli(&empty_home, &srv.base_url, &["limits", "--json"]);
    assert_eq!(code, 1);
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("limits --json failure must print JSON");
    assert_eq!(v["exit_code"], 1);
    let _ = std::fs::remove_dir_all(&empty_home);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn post_empty_title_or_text_exits_2_before_reading_images_or_network() {
    for (args, tag) in [
        (vec!["post", "--title", "  ", "--text", "正文"], "blank_title"),
        (vec!["post", "--title", "标题", "--text", ""], "empty_text"),
        (vec!["post", "--title", "标题", "--text", "   "], "blank_text"),
    ] {
        let mut a = args.clone();
        a.extend(["--yes", "--json"]);
        let (code, stdout, _) = run_cli(&tmp_home("dt"), "http://127.0.0.1:9", &a);
        assert_eq!(code, 2, "{}: {}", tag, stdout);
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(v["exit_code"], 2);
        // 不带 --yes 也应退出 2
        let (code2, _, _) = run_cli(&tmp_home("dt"), "http://127.0.0.1:9", &args);
        assert_eq!(code2, 2);
    }
}

#[test]
fn post_and_vote_dry_run_preserve_main_contract_shapes() {
    let (code, stdout, _) = run_cli(&tmp_home("dt"), "http://127.0.0.1:9", &["post", "--title", "标题", "--text", "正文"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("正文预览:"), "non-json post dry-run lost original lines: {}", stdout);

    let (code, stdout, _) = run_cli(&tmp_home("dt"), "http://127.0.0.1:9", &["post", "--title", "标题", "--text", "正文", "--json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(v.get("local_images").is_some() && v.get("preview").is_some(), "post --json dry-run contract drift: {}", v);
    assert!(v["preview"].is_object(), "post preview must stay object: {}", v["preview"]);
    assert_eq!(v["preview"]["link_tag"], "27");

    let (code, stdout, _) = run_cli(&tmp_home("dt"), "http://127.0.0.1:9", &["vote", "123", "--options", "1,2", "--json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(v["preview"].is_object(), "vote preview must stay object as on main: {}", v["preview"]);
    assert_eq!(v["preview"]["link_id"], "123");
}
