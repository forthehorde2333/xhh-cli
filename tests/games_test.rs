mod common;
use common::spawn_mock;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use xhh_cli::games::{parse_game_detail, parse_game_list, parse_game_reviews};

fn tmp_home(tag: &str, with_login: bool) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let p = std::env::temp_dir().join(format!("xhh-games-{}-{}-{}", tag, std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(p.join("bin")).unwrap();
    if with_login {
        std::fs::write(p.join("bin/cookies.json"), serde_json::json!({"cookie":"user_pkey=PK_G","pkey":"PK_G","heybox_id":"12345"}).to_string()).unwrap();
    }
    p
}

fn run_cli(home: &PathBuf, base: &str, args: &[&str]) -> (i32, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
        .env("XHH_HOME", home).env("XHH_API_BASE_URL", base)
        .args(args).output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
}

#[test]
fn parse_game_list_handles_variants() {
    let v1 = serde_json::json!({"game_list":[{"appid":1091500,"name":"赛博朋克2077","play_time":3600,"image":"u"}]});
    let l1 = parse_game_list(&v1);
    assert_eq!(l1.len(), 1); assert_eq!(l1[0].appid, "1091500"); assert_eq!(l1[0].name, "赛博朋克2077");
    assert_eq!(l1[0].play_time, Some(3600)); assert_eq!(l1[0].image.as_deref(), Some("u"));
    let v2 = serde_json::json!({"list":[{"steam_appid":730,"game":{"name":"CS2","icon":"ic"}}]});
    let l2 = parse_game_list(&v2);
    assert_eq!(l2.len(), 1); assert_eq!(l2[0].appid, "730"); assert_eq!(l2[0].name, "CS2");
    let v3 = serde_json::json!({"items":[{"game_appid":"440","name":"TF2"}]});
    assert_eq!(parse_game_list(&v3)[0].appid, "440");
    assert!(parse_game_list(&serde_json::json!({})).is_empty());
}

#[test]
fn parse_game_reviews_handles_fields() {
    for key in ["comments", "list"] {
        let v = serde_json::json!({ key: [{"commentid":501,"userid":10001,"user":{"username":"测试玩家A"},"score":5,"text":"<p>很好玩 &amp; 值回票价</p>","create_at":1704067200,"up":12,"link_id":987}] });
        let r = parse_game_reviews(&v);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].score, Some(5.0));
        assert_eq!(r[0].text, "很好玩 & 值回票价");
        assert_eq!(r[0].author, "测试玩家A");
        assert_eq!(r[0].comment_id.as_deref(), Some("501"));
        assert_eq!(r[0].link_id.as_deref(), Some("987"));
    }
}

#[test]
fn parse_game_detail_summary_ok() {
    let v = serde_json::json!({"name":"赛博朋克2077","steam_appid":1091500,"price_info":{"current_price":"298"},"comment_stats":{"total_comment_num":5000},"menu_v2":[{"desc":"发行日期","val":"2020-12-10"}]});
    let d = parse_game_detail(&v);
    assert_eq!(d.name.as_deref(), Some("赛博朋克2077"));
    let empty = parse_game_detail(&serde_json::json!({}));
    assert!(empty.name.is_none());
}

#[test]
fn cli_games_requires_login_and_no_network_when_anonymous() {
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"game_list":[]}}"#.to_string()));
    let h = tmp_home("anon", false);
    let (code, out, _) = run_cli(&h, &srv.base_url, &["games", "--json"]);
    assert_eq!(code, 1, "{}", out);
    assert!(out.contains("login qr"));
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["exit_code"], 1);
    assert_eq!(srv.call_count(), 0);
}

#[test]
fn cli_games_queries_and_limit_cap() {
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"game_list":[{"appid":730,"name":"CS2"}]}}"#.to_string()));
    let h = tmp_home("ok", true);
    let (code, out, _) = run_cli(&h, &srv.base_url, &["games", "--limit", "999", "--json"]);
    assert_eq!(code, 0, "{}", out);
    assert!(out.contains("\"appid\":\"730\""));
    let reqs = srv.requests.lock().unwrap();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].raw.starts_with("GET "));
    assert!(reqs[0].path == "/game/owned_game/game_list");
    assert_eq!(reqs[0].query_param("game_type").as_deref(), Some("steam"));
    assert_eq!(reqs[0].query_param("limit").as_deref(), Some("50"));
    assert_eq!(reqs[0].query_param("offset").as_deref(), Some("0"));
}

#[test]
fn cli_review_and_game_detail_and_param_errors() {
    let srv = spawn_mock(|_, req| {
        if req.path == "/bbs/app/link/game/comments" {
            (200, vec![], r#"{"status":"ok","result":{"comments":[{"commentid":9,"user":{"username":"A"},"score":4.5,"text":"<b>不错</b>"}]}}"#.to_string())
        } else {
            (200, vec![], r#"{"status":"ok","result":{"name":"CS2"}}"#.to_string())
        }
    });
    let h = tmp_home("rd", false);
    let (c1, o1, _) = run_cli(&h, &srv.base_url, &["review", "1091500", "--limit", "3", "--json"]);
    assert_eq!(c1, 0, "{}", o1);
    let (c2, o2, _) = run_cli(&h, &srv.base_url, &["review", "--game", "1091500", "--json"]);
    assert_eq!(c2, 0, "{}", o2);
    let (c3, o3, _) = run_cli(&h, &srv.base_url, &["game-detail", "1091500", "--json"]);
    assert_eq!(c3, 0, "{}", o3);
    assert!(o3.contains("CS2"));

    let reqs = srv.requests.lock().unwrap();
    for r in &reqs[0..2] {
        assert_eq!(r.path, "/bbs/app/link/game/comments");
        assert_eq!(r.query_param("appid").as_deref(), Some("1091500"));
        assert!(r.query_param("limit").is_some());
    }
    assert!(reqs[0].query_param("sort").is_none());
    assert_eq!(reqs[0].query_param("limit").as_deref(), Some("3"));
    assert_eq!(reqs[2].path, "/game/get_game_detail/");
    assert_eq!(reqs[2].query_param("appid").as_deref(), Some("1091500"));

    for bad in [vec!["review"], vec!["review", "abc"], vec!["review", "123", "--game", "456"], vec!["review", "--game"]] {
        let (code, _, _) = run_cli(&h, &srv.base_url, &bad);
        assert_eq!(code, 2, "expected exit 2 for {:?}", bad);
    }
}

#[test]
fn cli_games_review_captcha_exit_5_json() {
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"show_captcha","msg":"captcha"}"#.to_string()));
    let h = tmp_home("cap", true);
    for args in [vec!["games", "--json"], vec!["review", "123", "--json"], vec!["game-detail", "123", "--json"]] {
        let (code, out, _) = run_cli(&h, &srv.base_url, &args);
        assert_eq!(code, 5, "{}", out);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["exit_code"], 5);
    }
}

#[test]
fn parse_reviews_real_links_structure_with_description_and_linkid() {
    let v = serde_json::json!({
        "game_comment_num": 5000,
        "total_page": 100,
        "links": [
            {"linkid": 998877, "appid": 1245620, "title": "很好玩", "description": "老头环<b>神作</b>", "score": 4.5, "up": 12, "down": 1, "create_at": 1700000000, "user": {"username": "测试玩家"}}
        ]
    });
    let r = xhh_cli::games::parse_game_reviews(&v);
    assert_eq!(r.len(), 1, "must parse result.links: {:?}", r);
    assert_eq!(r[0].link_id.as_deref(), Some("998877"));
    assert_eq!(r[0].score, Some(4.5));
    assert_eq!(r[0].author, "测试玩家");
    assert_eq!(r[0].text, "老头环神作");
    assert_eq!(r[0].up, 12);
}
