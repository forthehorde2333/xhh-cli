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
    std::thread::sleep(std::time::Duration::from_millis(1100));
    save_store(&home, &j1, None).unwrap();
    let t2 = std::fs::read_to_string(home.join("bin/cookies.json")).unwrap();
    assert_eq!(t1, t2, "unchanged jar rewrote cookies.json");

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
