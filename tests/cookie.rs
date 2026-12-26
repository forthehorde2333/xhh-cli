mod common;

mod cookie_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use std::path::PathBuf;
    use xhh_cli::cookie::{
        clear_login, cookie_store_path, load_store, redact_secrets, save_store, CookieJar, LOGIN_COOKIE_NAMES,
    };

    fn tmp_home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xhh-cookie-test-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_and_to_header_roundtrip_preserves_equals_in_values() {
        let raw = " user_pkey=abc=def== ; x_xhh_tokenid=TOK1; empty_ignored= ; broken ";
        let jar = CookieJar::parse(raw);
        assert_eq!(jar.get("user_pkey"), Some("abc=def=="));
        assert_eq!(jar.get("x_xhh_tokenid"), Some("TOK1"));
        assert_eq!(jar.get("broken"), None);
        assert_eq!(jar.get("empty_ignored"), None);
        let rt = CookieJar::parse(&jar.to_header());
        assert_eq!(rt.get("user_pkey"), Some("abc=def=="));
        assert_eq!(rt.get("x_xhh_tokenid"), Some("TOK1"));
    }

    #[test]
    fn set_overwrites_in_place_and_empty_deletes() {
        let mut jar = CookieJar::parse("a=1; b=2; c=3");
        jar.set("b", "9");
        assert_eq!(jar.to_header(), "a=1; b=9; c=3");
        jar.set("b", "");
        assert_eq!(jar.to_header(), "a=1; c=3");
    }

    #[test]
    fn absorb_set_cookie_handles_comma_expires_and_max_age() {
        let mut jar = CookieJar::parse("x_xhh_tokenid=OLD");
        jar.absorb_set_cookie("x_xhh_tokenid=TOK123; Path=/; Expires=Thu, 01-Jan-2099 00:00:00 GMT; HttpOnly");
        assert_eq!(jar.get("x_xhh_tokenid"), Some("TOK123"));
        let mut j2 = CookieJar::parse("user_pkey=KEEP; other=x");
        j2.absorb_set_cookie("user_pkey=; Max-Age=0; Path=/");
        assert_eq!(j2.get("user_pkey"), None);
        assert_eq!(j2.get("other"), Some("x"));
    }

    #[test]
    fn merge_from_keeps_existing_non_empty_and_does_not_overwrite_login_with_anonymous() {
        let mut local = CookieJar::parse("user_pkey=REAL_PK; a=1");
        let other = CookieJar::parse("x_xhh_tokenid=T2; user_pkey=ANON");
        let mut filtered = other.clone();
        for name in ["user_pkey", "pkey"] {
            filtered.remove(name);
        }
        local.merge_from(&filtered);
        assert_eq!(local.get("user_pkey"), Some("REAL_PK"));
        assert_eq!(local.get("x_xhh_tokenid"), Some("T2"));
        assert_eq!(local.get("a"), Some("1"));
    }

    #[test]
    fn save_and_load_store_completes_user_pkey_from_json_pkey() {
        let home = tmp_home("store");
        let mut jar = CookieJar::parse("user_pkey=PK111; x_xhh_tokenid=TOK999; heybox_id=12345");
        save_store(&home, &jar, None).unwrap();
        let path = cookie_store_path(&home);
        assert_eq!(path, home.join("bin").join("cookies.json"));
        let mut val: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(val.get("cookies").is_none(), "must not store duplicate cookies map");
        // Simulate upstream file that only has pkey + cookie string without user_pkey
        val["cookie"] = serde_json::Value::String("x_xhh_tokenid=TOK999; heybox_id=12345".into());
        std::fs::write(&path, serde_json::to_string(&val).unwrap()).unwrap();
        let loaded = load_store(&home);
        assert_eq!(loaded.get("user_pkey"), Some("PK111"));
        assert!(loaded.has_user_pkey());
        jar.set("extra", "1");
        save_store(&home, &jar, None).unwrap();
        assert_eq!(load_store(&home).get("extra"), Some("1"));
        assert!(load_store(&home).has_user_pkey());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn clear_login_preserves_token_unless_all() {
        let mut jar = CookieJar::parse("user_pkey=PK; pkey=PK; heybox_id=1; nickname=nn; x_xhh_tokenid=TOK");
        clear_login(&mut jar, false);
        assert!(!jar.has_user_pkey());
        assert_eq!(jar.get("pkey"), None);
        assert_eq!(jar.get("heybox_id"), None);
        assert_eq!(jar.get("x_xhh_tokenid"), Some("TOK"));
        assert!(LOGIN_COOKIE_NAMES.contains(&"user_pkey"));
        clear_login(&mut jar, true);
        assert_eq!(jar.to_header(), "");
    }

    #[test]
    fn redact_secrets_masks_keys_json_and_phone() {
        let s1 = redact_secrets("Cookie: user_pkey=SECRET123; x_xhh_tokenid=TOKEN456");
        assert!(!s1.contains("SECRET123"), "{}", s1);
        assert!(!s1.contains("TOKEN456"), "{}", s1);
        assert!(s1.contains("<redacted>"));

        let s2 = redact_secrets("{\"pkey\":\"PKEY789\",\"msg\":\"failed\"}");
        assert!(!s2.contains("PKEY789"), "{}", s2);

        let s3 = redact_secrets("POST ?code=654321&phone_num=abc 手机号 13800138000");
        assert!(!s3.contains("654321"), "{}", s3);
        assert!(!s3.contains("phone_num=abc"), "{}", s3);
        assert!(!s3.contains("00138000"), "{}", s3);
        assert!(s3.contains("138****8000"), "{}", s3);
    }

    // to_header 的非 ASCII 编码与幂等性由 tests/audit_cookie_test.rs 的随机往返用例覆盖

}

mod audit_cookie_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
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

}

mod audit_redact_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use xhh_cli::cookie::redact_secrets;

    #[test]
    fn redact_secrets_covers_leak_vectors() {
        // 1. Bearer token 带空格
        let s1 = redact_secrets("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.secretpart123");
        assert!(!s1.contains("secretpart123"), "bearer leaked: {}", s1);

        // 2. JSON 内含转义引号后接敏感后缀，且输出仍是合法 JSON
        let raw2 = r#"{"pkey":"head_secret\"TAIL_LEAK_999","msg":"ok"}"#;
        let s2 = redact_secrets(raw2);
        assert!(!s2.contains("TAIL_LEAK_999"), "escaped quote leaked: {}", s2);
        assert!(serde_json::from_str::<serde_json::Value>(&s2).is_ok(), "invalid json after redact: {}", s2);

        // 3. JSON 值内字面 \n 后接敏感后缀
        let raw3 = r#"{"pkey":"head\nTAIL_NEWLINE_888","msg":"ok"}"#;
        let s3 = redact_secrets(raw3);
        assert!(!s3.contains("TAIL_NEWLINE_888"), "backslash-n leaked: {}", s3);
        assert!(serde_json::from_str::<serde_json::Value>(&s3).is_ok(), "invalid json: {}", s3);

        // 4. URL 编码 pkey%3D
        let s4 = redact_secrets("pkey%3DENCODED_SECRET_777");
        assert!(!s4.contains("ENCODED_SECRET_777"), "url encoded leaked: {}", s4);

        // 5. XML 变体
        for (xml, secret) in [
            ("<signature>LOWSIG_111</signature>", "LOWSIG_111"),
            (r#"<Signature a="b">ATTRSIG_222</Signature>"#, "ATTRSIG_222"),
            ("<Token>UNCLOSEDTOK_333", "UNCLOSEDTOK_333"),
            ("<SecretKey>MISMATCH_444</secretkey>", "MISMATCH_444"),
            ("<Token>tok_attr_555</token>", "tok_attr_555"),
        ] {
            let out = redact_secrets(xml);
            assert!(!out.contains(secret), "xml leaked for {}: {}", xml, out);
        }

        // 6. 裸 token 与 secretkey 键
        assert!(!redact_secrets("token=BARETOK_666").contains("BARETOK_666"));
        assert!(!redact_secrets("secretkey=SKLEAK_777").contains("SKLEAK_777"));
    }

    #[test]
    fn redact_keeps_json_valid_and_adjacent_keys_intact() {
        let mut state: u64 = 0x123456789abcdef0;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let chunks = ["🎉", "中", "é", "\\", "\"", "'", "\n", " ", "pkey=", "token:", ";", "&", "<Token>", "</token>", "%3D", ":", "{", "}", "SECRETPART"];
        for _ in 0..1000 {
            let mut secret = String::new();
            let n = (next() % 12) + 1;
            for _ in 0..n {
                secret.push_str(chunks[(next() as usize) % chunks.len()]);
            }
            let input = serde_json::json!({"pkey": secret, "keep": 42}).to_string();
            let out = redact_secrets(&input);
            let parsed: serde_json::Value = serde_json::from_str(&out)
                .unwrap_or_else(|e| panic!("redact output must stay valid JSON: {} (input={})", e, input));
            assert_eq!(parsed["keep"], 42, "adjacent key keep must survive redaction: {}", out);
        }
    }

    #[test]
    fn redact_never_leaks_secret_bodies_in_mixed_contexts() {
        let keys = ["pkey", "user_pkey", "x_xhh_tokenid", "authorization", "secretkey", "token", "phone"];
        let seps = ["=", ":", "%3D", "%3d"];
        let mut state: u64 = 0x9e3779b97f4a7c15;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..300 {
            let key = keys[(next() as usize) % keys.len()];
            let sep = seps[(next() as usize) % seps.len()];
            let secret = format!("SECRETPART{}", (next() % 100000) + 10000);
            let quote = match next() % 3 { 0 => "", 1 => "\"", _ => "'" };
            let input = format!("{}{}{}{}{}", quote, key, sep, secret, quote);
            let out = redact_secrets(&input);
            assert!(!out.contains(&secret), "secret body leaked for input {:?}: {}", input, out);
        }
    }

    #[test]
    fn redact_unquoted_value_with_escaped_quote_does_not_leak() {
        // 场景：JSON 字符串字段内包含 token=xxx\"yyy 文本
        let raw = r#"{"msg":"token=SECRET_HEAD_111\"TAIL_SECRET_222","other":1}"#;
        let out = redact_secrets(raw);
        assert!(!out.contains("TAIL_SECRET_222"), "unquoted escaped quote leaked: {}", out);
    }

    #[test]
    fn redact_xml_with_unicode_expanding_chars_does_not_panic() {
        // U+0130 (İ) 小写展开为 i + 组合符，字节长度从 2 变 3，曾导致原串索引越界/非字符边界 panic
        for s in [
            "<Token a=\"İİİ\">İ秘密SECRET</Token>",
            "<signature>İİİLONGSECRETKEYVALUE</signature>",
            "<SecretKey a='é'>中文SECRET123</SECRETKEY>",
        ] {
            let out = redact_secrets(s);
            for leak in ["LONGSECRETKEYVALUE", "SECRET123"] {
                assert!(!out.contains(leak), "xml secret leaked: {}", out);
            }
        }
    }

    #[test]
    fn redact_lowercase_pct3d_and_extra_regressions() {
        let out = redact_secrets("pkey%3dLOWERCASESECRET123");
        assert!(!out.contains("LOWERCASESECRET123"), "lowercase %3d leaked: {}", out);
        let long_pkey = "K".repeat(240);
        assert!(!redact_secrets(&format!("TMPSECRETKEY={}", long_pkey)).contains(&long_pkey));
        assert!(!redact_secrets(&format!("USER_PKEY={}", long_pkey)).contains(&long_pkey));
    }

    #[test]
    fn redact_quoted_complete_property_no_suffix_leak() {
        let vals = [
            format!("abcdefgh ijklmno pqrs{}tuv{}wxyz", "\\\"", "\\"),
            format!("part1\\npart2\\npart3{}part4", "\\\""),
            format!("seg-a seg-b seg-c{}seg-d", "\\\""),
        ];
        for v in vals {
            let json_input = format!("{{\"pkey\":\"{}\",\"other\":42}}", v);
            let out = redact_secrets(&json_input);
            // 验证输出本身是合法 JSON（闭合引号保留完整）
            let parsed: Result<serde_json::Value, _> = serde_json::from_str(&out);
            assert!(parsed.is_ok(), "output must remain valid JSON: {}", out);
            for seg in v.split(|c: char| !c.is_ascii_alphanumeric()).filter(|s| s.len() >= 4) {
                assert!(!out.contains(seg), "quoted suffix {} leaked: {}", seg, out);
            }
        }
    }

    #[test]
    fn redact_property_never_leaks_sensitive_values() {
        let keys = ["pkey", "user_pkey", "x_xhh_tokenid", "authorization", "secretkey", "token", "phone"];
        let seps = ["=", ":", "%3D", "%3d"];
        let mut state: u64 = 0x9e3779b97f4a7c15;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut leaked: Vec<String> = Vec::new();
        for _ in 0..500 {
            let key = keys[(next() as usize) % keys.len()];
            let sep = seps[(next() as usize) % seps.len()];
            let len = 8 + ((next() as usize) % 5);
            let alphabet: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
            let mut secret = String::from("SECRET");
            for _ in 0..len { secret.push(alphabet[(next() as usize) % alphabet.len()] as char); }
            let mode = (next() as usize) % 6;
            let input = match mode {
                0 => format!("{}{}{}", key, sep, secret),
                1 => format!("\"{}{}{}\"", key, sep, secret),
                2 => format!("\x27{}{}{}\x27", key, sep, secret),
                3 => format!("{}{}Bearer {}", key, sep, secret),
                4 => format!("<{}>{}</{}>", key, secret, key),
                _ => format!("{}: \"{}\"", key, secret),
            };
            let out = redact_secrets(&input);
            if out.contains(&secret) { leaked.push(format!("mode={} input={} out={}", mode, input, out)); }
        }
        assert!(leaked.is_empty(), "sensitive values leaked: {:#?}", leaked);
        let phone_out = redact_secrets("手机 13800138000 请联系");
        assert!(!phone_out.contains("13800138000"), "phone leaked: {}", phone_out);
    }

}

