mod common;
use common::spawn_mock;
use std::sync::atomic::{AtomicU64, Ordering};
use xhh_cli::client::Client;
use xhh_cli::cookie::{load_store, save_store, CookieJar};

fn tmp_home(tag: &str) -> std::path::PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let p = std::env::temp_dir().join(format!("xhh-audit-ck-{}-{}-{}", tag, std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[tokio::test]
async fn set_cookie_updates_next_request_header_in_same_client() {
    let srv = spawn_mock(|i, _| {
        if i == 0 {
            (200, vec![("Set-Cookie".to_string(), "x_xhh_tokenid=NEW_TOKEN_123; Path=/".to_string())], r#"{"status":"ok","result":{}}"#.to_string())
        } else {
            (200, vec![], r#"{"status":"ok","result":{"ok":true}}"#.to_string())
        }
    });
    let home = tmp_home("mem");
    let seed = CookieJar::parse("user_pkey=PK_TEST_123456");
    save_store(&home, &seed, None).unwrap();
    let c = Client::with_cookie_and_base_url(Some("user_pkey=PK_TEST_123456".to_string()), &srv.base_url).with_persist(&home);
    let _ = c.get_json_typed("/test1", &[]).await.unwrap();
    let _ = c.get_json_typed("/test2", &[]).await.unwrap();
    let reqs = srv.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    let ck2 = reqs[1].header("Cookie").unwrap_or("");
    assert!(ck2.contains("x_xhh_tokenid=NEW_TOKEN_123"), "2nd request missing new token: {}", ck2);
    assert!(ck2.contains("user_pkey=PK_TEST_123456"), "2nd request lost pkey: {}", ck2);
    drop(reqs);
    assert!(load_store(&home).get("x_xhh_tokenid").unwrap_or("") == "NEW_TOKEN_123");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn absorb_set_cookie_handles_expires_past_and_future() {
    let mut jar = CookieJar::parse("k=old; keepme=orig");
    jar.absorb_set_cookie("k=new; Expires=Thu, 01 Jan 1970 00:00:00 GMT");
    assert_eq!(jar.get("k"), None);
    jar.absorb_set_cookie("keepme=newv; Expires=Wed, 21 Oct 2099 07:28:00 GMT");
    assert_eq!(jar.get("keepme"), Some("newv"));
    jar.absorb_set_cookie("k=; Max-Age=10");
    assert_eq!(jar.get("k"), None);
}

#[test]
fn to_header_is_ascii_and_parse_roundtrip_is_idempotent() {
    let mut s: u64 = 0x9e3779b97f4a7c15;
    let mut next_u64 = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let pool = ['中', '文', '🎉', '%', ' ', '=', ';', 'a', 'B', '9', '_', '-', 'é'];
    for _ in 0..500 {
        let mut jar = CookieJar::default();
        let n = (next_u64() % 6) + 1;
        for idx in 0..n {
            let k = format!("k{}_{}", idx, next_u64() % 10);
            let len = (next_u64() % 12) + 1;
            let mut v = String::new();
            for _ in 0..len {
                v.push(pool[(next_u64() as usize) % pool.len()]);
            }
            jar.set(&k, &v);
        }
        let h = jar.to_header();
        assert!(h.is_ascii(), "header not ascii: {}", h);
        assert_eq!(CookieJar::parse(&h).to_header(), h, "roundtrip not idempotent");
    }
}

#[test]
fn save_store_unchanged_skips_write_and_concurrent_no_tmp_left() {
    let home = tmp_home("conc");
    let j1 = CookieJar::parse("user_pkey=PK_A; heybox_id=123");
    save_store(&home, &j1, None).unwrap();
    let t1 = std::fs::read_to_string(home.join("bin/cookies.json")).unwrap();
    let m1 = std::fs::metadata(home.join("bin/cookies.json")).unwrap().modified().unwrap();
    save_store(&home, &j1, None).unwrap();
    let t2 = std::fs::read_to_string(home.join("bin/cookies.json")).unwrap();
    let m2 = std::fs::metadata(home.join("bin/cookies.json")).unwrap().modified().unwrap();
    assert_eq!(t1, t2, "unchanged jar rewrote cookies.json");
    assert_eq!(m1, m2, "unchanged jar must not rewrite cookies.json (mtime changed)");
    // 确认不同内容会真正写盘（证明 mtime 断言有效）
    let j2 = CookieJar::parse("user_pkey=PK_A; heybox_id=999");
    save_store(&home, &j2, None).unwrap();
    let m3 = std::fs::metadata(home.join("bin/cookies.json")).unwrap().modified().unwrap();
    assert!(m3 > m2 || std::fs::read_to_string(home.join("bin/cookies.json")).unwrap().contains("999"), "changed jar must rewrite");

    std::thread::scope(|scope| {
        for t in 0..8 {
            let home = home.clone();
            scope.spawn(move || {
                for i in 0..50 {
                    let jar = CookieJar::parse(&format!("user_pkey=PK_{}_{}; heybox_id={}", t, i, t * 100 + i));
                    save_store(&home, &jar, None).unwrap();
                }
            });
        }
    });
    let entries: Vec<_> = std::fs::read_dir(home.join("bin")).unwrap().filter_map(|e| e.ok()).collect();
    assert_eq!(entries.len(), 1, "leftover files: {:?}", entries.iter().map(|e| e.file_name()).collect::<Vec<_>>());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn switch_account_login_removes_old_identity_but_keeps_risk_token() {
    let home = tmp_home("switch");
    let a = CookieJar::parse("user_pkey=PK_A; pkey=PK_A; heybox_id=111; user_heybox_id=111; nickname=AliceOld; level=9; x_xhh_tokenid=RISK_KEEP_1");
    save_store(&home, &a, None).unwrap();
    let merged = xhh_cli::auth::merge_login_session_fresh(&home, &CookieJar::parse("user_pkey=PK_B; heybox_id=222"), &["avatar=https://a/2.jpg; Path=/".into()]);
    // 纯合并函数不偷偷落盘：磁盘仍是旧账号 A 直到统一 save_store
    assert_eq!(load_store(&home).get("user_pkey"), Some("PK_A"));
    save_store(&home, &merged, None).unwrap();
    for j in [&merged, &load_store(&home)] {
        assert_eq!(j.get("user_pkey"), Some("PK_B"));
        assert_eq!(j.get("heybox_id"), Some("222"));
        assert_eq!(j.get("nickname"), None);
        assert_eq!(j.get("level"), None);
        assert_eq!(j.get("x_xhh_tokenid"), Some("RISK_KEEP_1"));
        assert_eq!(j.get("avatar"), Some("https://a/2.jpg"));
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn merge_risk_token_never_writes_or_overrides_any_login_key() {
    use xhh_cli::cookie::LOGIN_COOKIE_NAMES;
    use xhh_cli::auth::merge_risk_token_preserving_login;
    let mut tj = CookieJar::default();
    for k in LOGIN_COOKIE_NAMES {
        tj.set(k, "EVIL");
    }
    tj.set("x_xhh_tokenid", "TOK_NEW");
    tj.set("extra_risk", "R");

    let mut local1 = CookieJar::default();
    for k in LOGIN_COOKIE_NAMES.iter().take(4) {
        local1.set(k, "GOOD");
    }
    merge_risk_token_preserving_login(&mut local1, &tj);
    for k in LOGIN_COOKIE_NAMES.iter().take(4) {
        assert_eq!(local1.get(k), Some("GOOD"));
    }
    for k in LOGIN_COOKIE_NAMES.iter().skip(4) {
        assert_eq!(local1.get(k), None);
    }
    assert_eq!(local1.get("x_xhh_tokenid"), Some("TOK_NEW"));
    assert_eq!(local1.get("extra_risk"), Some("R"));

    let mut local2 = CookieJar::default();
    merge_risk_token_preserving_login(&mut local2, &tj);
    for k in LOGIN_COOKIE_NAMES {
        assert_eq!(local2.get(k), None, "leaked {}", k);
    }
}

#[test]
fn qr_cancel_clears_pending_file() {
    let srv = spawn_mock(|_, req| {
        if req.path.contains("get_qrcode_url") {
            (200, vec![], r#"{"status":"ok","result":{"qr_url":"https://api.xiaoheihe.cn/account/qr_login/?qr=testuuid123&app=web","expire":120}}"#.to_string())
        } else {
            (200, vec![], r#"{"status":"ok","result":{"error":"cancel"}}"#.to_string())
        }
    });
    let home = tmp_home("qrcancel");
    std::fs::write(home.join(".xhh-pending-login.json"), "{\"kind\":\"2fa\"}").unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
        .env("XHH_HOME", &home)
        .env("XHH_API_BASE_URL", &srv.base_url)
        .args(["login", "qr", "--timeout", "5", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(4), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert!(!home.join(".xhh-pending-login.json").exists(), "pending file not cleared");
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn persist_cookies_does_not_overwrite_newer_disk_values_from_other_process() {
    let srv = spawn_mock(|_, _| (200, vec![("Set-Cookie".to_string(), "x_xhh_tokenid=TOK_C; Path=/".to_string())], r#"{"status":"ok","result":{}}"#.to_string()));
    let home = tmp_home("mp");
    save_store(&home, &CookieJar::parse("user_pkey=PK_OLD; heybox_id=111"), None).unwrap();
    // 本进程 Client 持有旧内存 cookie
    let c = Client::with_cookie_and_base_url(Some("user_pkey=PK_OLD; heybox_id=111".to_string()), &srv.base_url).with_persist(&home);
    // 模拟另一进程/登录流程把磁盘更新为新账号 PK_NEW
    save_store(&home, &CookieJar::parse("user_pkey=PK_NEW; heybox_id=222"), None).unwrap();
    // 本 Client 收到一个普通风控 Set-Cookie，落盘时不能把磁盘 user_pkey=PK_NEW 盖回旧 PK_OLD
    let _ = c.get_json_typed("/ping", &[]).await.unwrap();
    let disk = load_store(&home);
    assert_eq!(disk.get("user_pkey"), Some("PK_NEW"), "stale memory overwrote newer disk user_pkey");
    assert_eq!(disk.get("heybox_id"), Some("222"));
    assert_eq!(disk.get("x_xhh_tokenid"), Some("TOK_C"));
    let _ = std::fs::remove_dir_all(&home);
}


#[tokio::test]
async fn corrupted_cookie_store_is_not_overwritten_by_set_cookie() {
    let srv = spawn_mock(|_, _| (200, vec![("Set-Cookie".to_string(), "extra_risk=R2; Path=/".to_string())], r#"{"status":"ok","result":{}}"#.to_string()));
    let home = tmp_home("corrupt");
    save_store(&home, &CookieJar::parse("user_pkey=PK_KEEP; x_xhh_tokenid=RISK_OLD"), None).unwrap();
    let store = home.join("bin").join("cookies.json");
    std::fs::write(&store, "{broken json").unwrap();
    let c = Client::with_cookie_and_base_url(Some("user_pkey=PK_KEEP".to_string()), &srv.base_url).with_persist(&home);
    let _ = c.get_json_typed("/ping", &[]).await.unwrap();
    assert_eq!(std::fs::read_to_string(&store).unwrap(), "{broken json", "corrupt file was overwritten");
    assert!(c.cookie_header().unwrap_or_default().contains("PK_KEEP"), "memory cookie lost pkey");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn save_store_prefers_user_pkey_over_stale_pkey_and_refuses_corrupt_overwrite() {
    let home = tmp_home("prefer");
    let jar = CookieJar::parse("user_pkey=NEW_PK; pkey=OLD_PK; heybox_id=123");
    save_store(&home, &jar, None).unwrap();
    let store = home.join("bin").join("cookies.json");
    let val: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&store).unwrap()).unwrap();
    assert_eq!(val["pkey"], "NEW_PK");
    std::fs::write(&store, "{broken json").unwrap();
    let err = save_store(&home, &jar, None).unwrap_err();
    assert!(err.contains("损坏"), "unexpected err: {}", err);
    assert_eq!(std::fs::read_to_string(&store).unwrap(), "{broken json");
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn non_2xx_set_cookie_cannot_delete_user_pkey_but_can_update_risk_token() {
    let srv = spawn_mock(|_, _| (403, vec![
        ("Set-Cookie".to_string(), "user_pkey=; Path=/".to_string()),
        ("Set-Cookie".to_string(), "x_xhh_tokenid=NEW_TOK; Path=/".to_string()),
    ], r#"{"status":"failed","msg":"forbidden"}"#.to_string()));
    let home = tmp_home("non2xx");
    save_store(&home, &CookieJar::parse("user_pkey=PK_KEEP; heybox_id=111"), None).unwrap();
    let c = Client::with_cookie_and_base_url(Some("user_pkey=PK_KEEP; heybox_id=111".to_string()), &srv.base_url).with_persist(&home);
    assert!(c.get_json_typed("/ping", &[]).await.is_err());
    let disk = load_store(&home);
    assert_eq!(disk.get("user_pkey"), Some("PK_KEEP"), "non-2xx deleted user_pkey");
    assert_eq!(disk.get("x_xhh_tokenid"), Some("NEW_TOK"));
    assert!(c.cookie_header().unwrap_or_default().contains("PK_KEEP"));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn save_store_meta_none_preserves_existing_ua() {
    let home = tmp_home("ua");
    let jar = CookieJar::parse("user_pkey=PK_UA");
    save_store(&home, &jar, Some(&serde_json::json!({"ua": "CustomUA/1.0"}))).unwrap();
    save_store(&home, &jar, None).unwrap();
    let val: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(home.join("bin/cookies.json")).unwrap()).unwrap();
    assert_eq!(val["ua"], "CustomUA/1.0");
    let _ = std::fs::remove_dir_all(&home);
}
