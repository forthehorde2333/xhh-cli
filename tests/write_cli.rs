mod common;

mod write_api_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
    use std::process::Command;
    use xhh_cli::write_api::{comment_form, comment_support_form, favour_form};

    fn run_bin(args: &[&str], home: &std::path::Path, base_url: &str) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
            .args(args)
            .env("XHH_HOME", home)
            .env("XHH_API_BASE_URL", base_url)
            .output()
            .expect("run xhh-cli binary")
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
        xhh_cli::cookie::save_store(&home, &xhh_cli::cookie::CookieJar::parse("user_pkey=PK_SECRET"), None).unwrap();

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
        xhh_cli::cookie::save_store(&home, &xhh_cli::cookie::CookieJar::parse("user_pkey=test-pkey; heybox_id=42"), None).unwrap();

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

}

mod interact2_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
    use xhh_cli::write_api::{coin_form, vote_form, parse_opt_ids};

    #[test]
    fn vote_and_coin_forms_match_upstream_contract() {
        let ids = parse_opt_ids(" 3, 5 ,3 ").unwrap();
        assert_eq!(ids, vec!["3".to_string(), "5".to_string()]);
        assert!(parse_opt_ids("").is_err());
        assert!(parse_opt_ids("1,abc").is_err());
        let vf = vote_form("123", &ids).unwrap();
        assert_eq!(vf, vec![
            ("link_id".to_string(), "123".to_string()),
            ("opt_ids".to_string(), "3,5".to_string()),
            ("target".to_string(), "auto".to_string()),
        ]);
        let cf = coin_form("123", true).unwrap();
        assert_eq!(cf, vec![
            ("link_id".to_string(), "123".to_string()),
            ("award_type".to_string(), "1".to_string()),
            ("target".to_string(), "heybox_app".to_string()),
        ]);
        let cu = coin_form("123", false).unwrap();
        assert!(cu.contains(&("award_type".to_string(), "0".to_string())));
    }

    #[test]
    fn vote_and_coin_cli_dry_run_and_real_form() {
        let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"voted":true}}"#.to_string()));
        let home = std::env::temp_dir().join(format!("xhh-interact2-{}", std::process::id()));
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("bin").join("cookies.json"), r#"{"cookie":"user_pkey=test-pkey; x_xhh_tokenid=tok","pkey":"test-pkey","heybox_id":"123"}"#).unwrap();
        let bin = env!("CARGO_BIN_EXE_xhh-cli");

        // 参数错误：--options 含非数字
        let o_bad = std::process::Command::new(bin).env("XHH_HOME", &home)
            .args(["vote", "123", "--options", "1,abc"]).output().unwrap();
        assert_eq!(o_bad.status.code(), Some(2));

        // dry-run 零网络
        let o_dry = std::process::Command::new(bin).env("XHH_HOME", &home).env("XHH_API_BASE_URL", &srv.base_url)
            .args(["vote", "123", "--options", "1,2"]).output().unwrap();
        assert_eq!(o_dry.status.code(), Some(0));
        assert_eq!(srv.call_count(), 0);

        // coin --yes 实发
        let o_coin = std::process::Command::new(bin).env("XHH_HOME", &home).env("XHH_API_BASE_URL", &srv.base_url)
            .args(["coin", "123", "--yes", "--json"]).output().unwrap();
        assert_eq!(o_coin.status.code(), Some(0), "{}", String::from_utf8_lossy(&o_coin.stdout));
        {
            let reqs = srv.requests.lock().unwrap();
            assert_eq!(reqs.len(), 1);
            assert_eq!(reqs[0].path, "/bbs/app/profile/award/link");
            assert_eq!(reqs[0].form_param("award_type").as_deref(), Some("1"));
            assert_eq!(reqs[0].form_param("target").as_deref(), Some("heybox_app"));
        }
        let _ = std::fs::remove_dir_all(&home);
    }

}

mod post_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
    use xhh_cli::write_api::post_form_payload;

    #[test]
    fn post_form_payload_builds_blocks_and_desc() {
        assert!(post_form_payload("  ", "body", &[], &[]).is_err());
        assert!(post_form_payload("title", "  ", &[], &[]).is_err());
        let imgs = vec![("https://cdn.example.com/a.png".to_string(), 800u32, 600u32)];
        let form = post_form_payload("标题", "正文第一行\n第二行", &["123".to_string()], &imgs).unwrap();
        let get = |k: &str| form.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str()).unwrap();
        assert_eq!(get("link_tag"), "27");
        assert_eq!(get("title"), "标题");
        assert_eq!(get("topic_ids"), "123");
        assert_eq!(get("hashtags"), "[]");
        assert_eq!(get("words_count"), "9");
        assert_eq!(get("desc"), "正文第一行 第二行");
        let blocks: serde_json::Value = serde_json::from_str(get("text")).unwrap();
        assert_eq!(blocks[0]["type"], "text");
        assert_eq!(blocks[1]["type"], "img");
        assert_eq!(blocks[1]["url"], "https://cdn.example.com/a.png");
        assert_eq!(blocks[1]["width"], 800);

        let long_cn = "啊".repeat(150);
        let f2 = post_form_payload("t", &long_cn, &[], &[]).unwrap();
        let d = f2.iter().find(|(k, _)| k == "desc").unwrap().1.clone();
        assert_eq!(d.chars().count(), 100);
    }

    #[test]
    fn post_cli_dry_run_and_limits_require_auth_correctly() {
        let bin = env!("CARGO_BIN_EXE_xhh-cli");
        // 缺 --text 参数错误
        let o1 = std::process::Command::new(bin).args(["post", "--title", "t"]).output().unwrap();
        assert_eq!(o1.status.code(), Some(2));

        // dry-run 无 --yes：0 网络请求
        let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{}}"#.to_string()));
        let home = std::env::temp_dir().join(format!("xhh-post-home-{}", std::process::id()));
        let o2 = std::process::Command::new(bin)
            .env("XHH_HOME", &home)
            .env("XHH_API_BASE_URL", &srv.base_url)
            .args(["post", "--title", "t", "--text", "b", "--topic", "12", "--topic", "34,56", "--json"])
            .output().unwrap();
        assert_eq!(o2.status.code(), Some(0));
        assert_eq!(srv.call_count(), 0, "dry-run post must make 0 network calls");
        let v: serde_json::Value = serde_json::from_slice(&o2.stdout).unwrap();
        assert_eq!(v["dry_run"], true);

        // limits 无登录态退出 1
        let o3 = std::process::Command::new(bin)
            .env("XHH_HOME", home.join("empty"))
            .env("XHH_API_BASE_URL", &srv.base_url)
            .arg("limits").output().unwrap();
        assert_eq!(o3.status.code(), Some(1));
        assert_eq!(srv.call_count(), 0);

        // 写入登录 cookie 后 limits 发 GET 到不带尾斜杠的路径
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("bin").join("cookies.json"), r#"{"cookie":"user_pkey=test-pkey; x_xhh_tokenid=tok","pkey":"test-pkey","heybox_id":"123"}"#).unwrap();
        let o4 = std::process::Command::new(bin)
            .env("XHH_HOME", &home)
            .env("XHH_API_BASE_URL", &srv.base_url)
            .args(["limits", "--json"]).output().unwrap();
        assert_eq!(o4.status.code(), Some(0), "{}", String::from_utf8_lossy(&o4.stderr));
        {
            let reqs = srv.requests.lock().unwrap();
            assert_eq!(reqs.len(), 1);
            assert_eq!(reqs[0].path, "/bbs/app/profile/post/limits");
            assert!(reqs[0].raw.starts_with("GET "));
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn post_yes_runs_limits_upload_then_post_in_order() {
        let srv = spawn_mock(|_, req| {
            if req.path == "/bbs/app/profile/post/limits" {
                return (200, vec![], r#"{"status":"ok","result":{"max_words":2000}}"#.to_string());
            }
            if req.path.ends_with("/upload/info/v2") {
                return (200, vec![], r#"{"status":"ok","result":{"keys":["/web/bbs/t.png"],"region":"ap-shanghai","bucket":"b-1"}}"#.to_string());
            }
            if req.path.ends_with("/upload/token/v2") {
                return (200, vec![], r#"{"status":"ok","result":{"startTime":"1700000000","expiredTime":"1700003600","credentials":{"tmpSecretId":"AK","tmpSecretKey":"SK","sessionToken":"ST"}}}"#.to_string());
            }
            if req.path == "/web/bbs/t.png" {
                return (200, vec![], "{}".to_string());
            }
            if req.path.ends_with("/upload/callback/v2") {
                return (200, vec![], r#"{"status":"ok","result":{"preview_urls":["https://cdn.example.com/up.png"]}}"#.to_string());
            }
            if req.path == "/bbs/app/api/link/post" {
                assert!(req.query_param("hkey").is_some());
                let text_enc = req.form_param("text").unwrap();
                assert!(text_enc.contains("https%3A%2F%2Fcdn.example.com%2Fup.png"), "{}", text_enc);
                assert!(!text_enc.contains("upload-test"), "local path must not appear in posted text");
                assert_eq!(req.form_param("title").as_deref(), Some("t"), "{}", req.form_param("title").unwrap_or_default());
                return (200, vec![], r#"{"status":"ok","result":{"link_id":20251234}}"#.to_string());
            }
            (404, vec![], "{}".to_string())
        });
        let home = std::env::temp_dir().join(format!("xhh-post-yes-home-{}", std::process::id()));
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("bin").join("cookies.json"), r#"{"cookie":"user_pkey=test-pkey; x_xhh_tokenid=tok","pkey":"test-pkey","heybox_id":"123"}"#).unwrap();

        let img = home.join("local-pic.png");
        let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&10u32.to_be_bytes());
        png.extend_from_slice(&20u32.to_be_bytes());
        png.extend_from_slice(&[0u8; 16]);
        std::fs::write(&img, png).unwrap();

        let bin = env!("CARGO_BIN_EXE_xhh-cli");
        let out = std::process::Command::new(bin)
            .env("XHH_HOME", &home)
            .env("XHH_API_BASE_URL", &srv.base_url)
            .env("XHH_COS_BASE_URL_OVERRIDE", &srv.base_url)
            .args(["post", "--title", "t", "--text", "hello", "--topic", "77", "--img", img.to_str().unwrap(), "--yes", "--json"])
            .output().unwrap();
        assert_eq!(out.status.code(), Some(0), "stdout={} stderr={}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["link_id"], "20251234");
        let reqs = srv.requests.lock().unwrap();
        assert_eq!(reqs.len(), 6);
        assert_eq!(reqs[0].path, "/bbs/app/profile/post/limits");
        assert_eq!(reqs[5].path, "/bbs/app/api/link/post");
        let _ = std::fs::remove_dir_all(&home);
    }

}

mod upload_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use std::path::Path;
    use super::common::spawn_mock;
    use xhh_cli::write_api::{cos_authorization, image_dimensions, image_mime, upload_one};

    fn make_png_bytes(w: u32, h: u32, payload_len: usize) -> Vec<u8> {
        let mut v = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&w.to_be_bytes());
        v.extend_from_slice(&h.to_be_bytes());
        while v.len() < 24 + payload_len { v.push(b'A'); }
        v
    }

    #[test]
    fn cos_authorization_matches_python_golden_vector() {
        let auth = cos_authorization(
            "testSecretKey1234567890",
            "1700000000;1700003600",
            "imgheybox-1251007209.cos.ap-shanghai.myqcloud.com",
            "/web/bbs/2026/10/28/test.png",
            "TESTAK",
        );
        assert!(auth.starts_with("q-sign-algorithm=sha1&q-ak=TESTAK&"), "{}", auth);
        assert!(auth.ends_with("&q-signature=2482fae31d35e8c1a0f2d2f69e28caac1c7409cd"), "{}", auth);
    }

    #[test]
    fn image_dimensions_parses_png_gif_jpeg_and_fallback() {
        let png = make_png_bytes(640, 480, 8);
        assert_eq!(image_dimensions(&png), (640, 480));
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&320u16.to_le_bytes());
        gif.extend_from_slice(&200u16.to_le_bytes());
        gif.extend_from_slice(&[0u8; 10]);
        assert_eq!(image_dimensions(&gif), (320, 200));

        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        jpg.extend_from_slice(&[0u8; 14]);
        jpg.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
        jpg.extend_from_slice(&480u16.to_be_bytes());
        jpg.extend_from_slice(&640u16.to_be_bytes());
        jpg.extend_from_slice(&[0u8; 10]);
        assert_eq!(image_dimensions(&jpg), (640, 480));
        assert_eq!(image_dimensions(b"not an image"), (0, 0));
        assert!(image_mime(Path::new("x.txt")).is_err());
        assert_eq!(image_mime(Path::new("x.JPG")).unwrap(), "image/jpeg");
    }

    #[tokio::test]
    async fn upload_one_full_chain_against_mock_server() {
        let png = make_png_bytes(640, 480, 32);
        let dir = std::env::temp_dir().join(format!("xhh-upload-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("sample.png");
        std::fs::write(&p, &png).unwrap();

        let expected_body = png.clone();
        let srv = spawn_mock(move |_, req| {
            if req.path.ends_with("/upload/info/v2") {
                assert_eq!(req.form_param("scope").as_deref(), Some("bbs"));
                assert_eq!(req.form_param("need_cache").as_deref(), Some("0"));
                assert!(req.form_param("file_infos").is_some());
                return (200, vec![], r#"{"status":"ok","result":{"keys":["/web/bbs/test/a.png"],"region":"ap-shanghai","bucket":"b-123"}}"#.to_string());
            }
            if req.path.ends_with("/upload/token/v2") {
                assert_eq!(req.form_param("bucket").as_deref(), Some("b-123"));
                return (200, vec![], r#"{"status":"ok","result":{"startTime":"1700000000","expiredTime":"1700003600","credentials":{"tmpSecretId":"AK","tmpSecretKey":"SK","sessionToken":"ST"}}}"#.to_string());
            }
            if req.path == "/web/bbs/test/a.png" {
                assert!(req.query.is_empty(), "COS PUT must not carry hkey query: {}", req.query);
                assert_eq!(req.header("Cookie"), None, "COS PUT must not send xhh Cookie");
                assert!(req.header("Authorization").unwrap_or("").starts_with("q-sign-algorithm=sha1"), "{:?}", req.headers);
                assert_eq!(req.header("x-cos-security-token"), Some("ST"));
                assert_eq!(req.header("Content-Type"), Some("image/png"));
                assert_eq!(&req.body_bytes[..], &expected_body[..]);
                return (200, vec![], "{}".to_string());
            }
            if req.path.ends_with("/upload/callback/v2") {
                assert_eq!(req.form_param("is_finished").as_deref(), Some("True"));
                assert_eq!(req.form_param("keys").as_deref(), Some("%5B%22%2Fweb%2Fbbs%2Ftest%2Fa.png%22%5D"));
                return (200, vec![], r#"{"status":"ok","result":{"preview_urls":["https://cdn.example.com/a.png"]}}"#.to_string());
            }
            (404, vec![], "{}".to_string())
        });

        let client = xhh_cli::client::Client::with_cookie_and_base_url(
            Some("user_pkey=test-pkey".to_string()), &srv.base_url,
        );
        let url = upload_one(&client, Path::new(&p), Some(&srv.base_url)).await.unwrap();
        assert_eq!(url, "https://cdn.example.com/a.png");
        let reqs = srv.requests.lock().unwrap();
        assert_eq!(reqs.len(), 4);
        assert!(reqs[0].path.ends_with("upload/info/v2"));
        assert!(reqs[1].path.ends_with("upload/token/v2"));
        assert_eq!(reqs[2].path, "/web/bbs/test/a.png");
        assert!(reqs[3].path.ends_with("upload/callback/v2"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upload_cli_dry_run_and_param_errors_never_hit_network() {
        let dir = std::env::temp_dir().join(format!("xhh-upload-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.png");
        std::fs::write(&p, make_png_bytes(120, 80, 8)).unwrap();
        let bad = dir.join("a.txt");
        std::fs::write(&bad, b"hi").unwrap();

        let bin = env!("CARGO_BIN_EXE_xhh-cli");
        let out = std::process::Command::new(bin)
            .env("XHH_HOME", dir.join("home"))
            .env("XHH_API_BASE_URL", "http://127.0.0.1:1")
            .arg("upload").arg(&p).arg("--json")
            .output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["dry_run"], true);
        assert_eq!(v["images"][0]["width"], 120);

        let o2 = std::process::Command::new(bin).arg("upload").output().unwrap();
        assert_eq!(o2.status.code(), Some(2));

        let o3 = std::process::Command::new(bin).arg("upload").arg(&bad).arg("--yes").output().unwrap();
        assert_eq!(o3.status.code(), Some(2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn upload_info_empty_keys_stops_immediately() {
        let srv = spawn_mock(|_, req| {
            if req.path.ends_with("/upload/info/v2") {
                (200, vec![], r#"{"status":"ok","result":{"keys":[],"bucket":"b","region":"r"}}"#.to_string())
            } else {
                (200, vec![], r#"{"status":"ok","result":{}}"#.to_string())
            }
        });
        let dir = std::env::temp_dir().join(format!("xhh-upload-empty-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.png");
        std::fs::write(&p, make_png_bytes(64, 64, 8)).unwrap();
        let c = xhh_cli::client::Client::with_cookie_and_base_url(Some("user_pkey=PK_TEST".to_string()), &srv.base_url);
        let r = upload_one(&c, &p, None).await;
        assert!(r.is_err(), "empty keys must fail: {:?}", r);
        assert_eq!(srv.call_count(), 1, "must stop before token/callback");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upload_cli_429_returns_exit_6() {
        let srv = spawn_mock(|_, req| {
            if req.path.ends_with("/upload/info/v2") {
                (429, vec![], r#"{"status":"error","msg":"too many"}"#.to_string())
            } else {
                (200, vec![], r#"{"status":"ok","result":{}}"#.to_string())
            }
        });
        let dir = std::env::temp_dir().join(format!("xhh-upload-429-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("bin").join("cookies.json"), r#"{"cookie":"user_pkey=PK_TEST","pkey":"PK_TEST"}"#).unwrap();
        let p = dir.join("a.png");
        std::fs::write(&p, make_png_bytes(64, 64, 8)).unwrap();
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
            .env("XHH_HOME", &home)
            .env("XHH_API_BASE_URL", &srv.base_url)
            .env("XHH_COS_BASE_URL_OVERRIDE", &srv.base_url)
            .args(["upload", p.to_str().unwrap(), "--yes", "--json"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(6), "stdout={} stderr={}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let _ = std::fs::remove_dir_all(&dir);
    }

}

mod audit_write_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
    use std::path::PathBuf;

    fn tmp_home(tag: &str) -> super::common::TempHome {
        let th = super::common::TempHome::new(&format!("audit-wr-{}", tag));
        let p = th.path.clone();
        std::fs::create_dir_all(home_bin(&p)).unwrap();
        std::fs::write(home_bin(&p).join("cookies.json"), serde_json::json!({"cookie":"user_pkey=PK_WRITE_TEST","pkey":"PK_WRITE_TEST"}).to_string()).unwrap();
        th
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

}

mod cr3_fix_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
    use std::path::PathBuf;

    fn tmp_home(tag: &str) -> super::common::TempHome {
        let th = super::common::TempHome::new(&format!("cr3-{}", tag));
        std::fs::create_dir_all(th.path.join("bin")).unwrap();
        th
    }
    fn run_cli(home: &PathBuf, base: &str, args: &[&str]) -> (i32, String, String) {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
            .env("XHH_HOME", home).env("XHH_API_BASE_URL", base)
            .args(args).output().unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    }

    #[test]
    fn read_persists_to_disk_has_all_spec_fields_and_supports_with_comments_json() {
        let srv = spawn_mock(|idx, _req| {
            if idx == 0 {
                (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":777,"title":"测试帖","text":"<p>正文</p>","imgs":["http://img/extra.png"],"create_at":1700000000,"up":12,"comment_num":3,"view_num":99,"userid":555,"share_url":"https://x/777","user":{"username":"作者甲"}}}}"#.to_string())
            } else {
                (200, vec![], r#"{"status":"ok","result":{"title":"测试帖","link":{"linkid":777},"comments":[{"commentid":"c1","text":"好","userid":"9","user":{"username":"评者"},"create_at":1700000000,"up":1,"sub_comments":[],"sub_comment_count":0,"is_favour":0}],"has_more":0}}"#.to_string())
            }
        });
        let h = tmp_home("read_fields");
        let (code, stdout, _) = run_cli(&h, &srv.base_url, &["read", "777", "--with-comments", "--comment-top", "2", "--json"]);
        assert_eq!(code, 0, "stdout={}", stdout);
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        for k in ["ok", "link_id", "title", "author", "userid", "kind", "text", "images", "video", "create_at", "view_num", "comment_num", "like_num", "share_url", "comments"] {
            assert!(v.get(k).is_some(), "missing key {} in {}", k, v);
        }
        assert_eq!(v["author"], "作者甲");
        assert_eq!(v["comments"].as_array().map(|a| a.len()), Some(1));
        assert!(v.get("dir").and_then(|x| x.as_str()).map(|s| s.contains("read-777-")).unwrap_or(false), "json must contain saved dir path: {}", stdout);
        // 落盘验证：XHH_HOME 下出现 read-777-* 目录
        let entries: Vec<_> = std::fs::read_dir(&h).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("read-777-")).collect();
        assert_eq!(entries.len(), 1, "read must save to disk, dirs={:?}", entries);

        // imgs 仅在 images 为空时兜底：text 中已有图片或本例为空时测试兜底
        let pc_empty = xhh_cli::post_content::parse_post_content(&serde_json::json!({"title":"t","text":"<p>纯文字</p>","imgs":["http://a.png"]}), "1");
        assert_eq!(pc_empty.images.len(), 1);
    }

    #[test]
    fn search_with_comments_rejects_non_link_type_with_exit_2() {
        let h = tmp_home("wc_type");
        for st in ["game", "user", "general"] {
            let (code, _, _) = run_cli(&h, "http://127.0.0.1:9", &["search", "黑神话", "--type", st, "--with-comments"]);
            assert_eq!(code, 2, "--with-comments with type={} must exit 2", st);
        }
    }

    #[test]
    fn md_post_dry_run_uses_preview_urls_and_local_images_key_and_f3_warning() {
        let dir = tmp_home("md_dry");
        // 生成最小合法 PNG
        let png: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 0x08, 0x06, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89];
        let img = dir.join("a.png");
        std::fs::write(&img, png).unwrap();
        let md = dir.join("a.md");
        std::fs::write(&md, format!("![]({})", img.display())).unwrap();
        let (code, stdout, _) = run_cli(&dir, "http://127.0.0.1:9", &["post", "--title", "T", "--md-file", md.to_str().unwrap(), "--json"]);
        assert_eq!(code, 0, "stdout={}", stdout);
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert!(v.get("local_images").is_some(), "must have local_images key: {}", v);
        let prev_str = v["preview"].to_string();
        assert!(prev_str.contains("preview://local/0"), "preview form must use preview://local/0: {}", prev_str);
        assert!(!prev_str.contains("__LOCAL_PLACEHOLDER"), "raw placeholder leaked in form: {}", prev_str);

        // ftp:// 非 http(s) 外链协议视为参数错误 2
        let md_ftp = dir.join("ftp.md");
        std::fs::write(&md_ftp, "![](ftp://example.com/a.png)").unwrap();
        let (code_ftp, _, _) = run_cli(&dir, "http://127.0.0.1:9", &["post", "--title", "T", "--md-file", md_ftp.to_str().unwrap()]);
        assert_eq!(code_ftp, 2, "ftp:// image must be rejected with exit 2");

        // F.3 低质重复内容提示（非阻断，退出 0 且含提示）
        let (_, out_c, _) = run_cli(&dir, "http://127.0.0.1:9", &["comment", "123", "--text", "啊啊啊啊啊啊啊啊啊啊啊啊啊啊啊啊啊啊啊啊啊啊啊啊", "--json"]);
        assert!(out_c.contains("重复度"), "F.3 warning missing: {}", out_c);
    }

    #[test]
    fn bmp_and_fake_png_rejected_in_md_local_images() {
        let dir = tmp_home("md_fmt");
        let bmp = dir.join("bad.bmp"); std::fs::write(&bmp, [0x42, 0x4D, 0, 0, 0, 0]).unwrap();
        let fake = dir.join("fake.png"); std::fs::write(&fake, b"this is not a png at all, just plain text > 24 bytes").unwrap();
        let md_b = dir.join("b.md"); std::fs::write(&md_b, format!("![]({})", bmp.display())).unwrap();
        let md_f = dir.join("f.md"); std::fs::write(&md_f, format!("![]({})", fake.display())).unwrap();
        assert_eq!(run_cli(&dir, "http://127.0.0.1:9", &["post", "--title", "T", "--md-file", md_b.to_str().unwrap()]).0, 2, "bmp must be rejected");
        assert_eq!(run_cli(&dir, "http://127.0.0.1:9", &["post", "--title", "T", "--md-file", md_f.to_str().unwrap()]).0, 2, "fake png must be rejected");
    }

    #[test]
    fn two_reads_same_second_get_distinct_dirs() {
        let srv = spawn_mock(|_idx, _req| {
            (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":777,"title":"测试帖","text":"<p>正文</p>","create_at":1700000000,"up":12,"comment_num":3,"view_num":99,"userid":555,"share_url":"https://x/777","user":{"username":"作者甲"}}}}"#.to_string())
        });
        let h = tmp_home("read_twice");
        let (c1, o1, _) = run_cli(&h, &srv.base_url, &["read", "777", "--json"]);
        let (c2, o2, _) = run_cli(&h, &srv.base_url, &["read", "777", "--json"]);
        assert_eq!(c1, 0, "stdout={}", o1);
        assert_eq!(c2, 0, "stdout={}", o2);
        let v1: serde_json::Value = serde_json::from_str(&o1).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&o2).unwrap();
        let d1 = v1["dir"].as_str().unwrap();
        let d2 = v2["dir"].as_str().unwrap();
        assert_ne!(d1, d2, "two reads must get distinct dirs");
        assert!(d1.contains("read-777-") && d2.contains("read-777-"), "d1={} d2={}", d1, d2);
        assert!(std::path::Path::new(d1).join("post.json").is_file());
        assert!(std::path::Path::new(d2).join("post.json").is_file());
        let _ = std::fs::remove_dir_all(&h);
    }

}

mod review_fix_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;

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
        let bin = env!("CARGO_BIN_EXE_xhh-cli");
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
        let bin = env!("CARGO_BIN_EXE_xhh-cli");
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
        let bin = env!("CARGO_BIN_EXE_xhh-cli");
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
        let client = xhh_cli::client::Client::with_cookie_and_base_url(None, &srv.base_url);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = rt.block_on(client.get_json_typed("/test", &[])).unwrap_err();
        assert_eq!(err.exit_code(), 5);
    }

    #[test]
    fn i4_qr_poll_show_captcha_is_err_not_cancelled() {
        let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"show_captcha","msg":"verify"}"#.to_string()));
        let client = xhh_cli::client::Client::with_cookie_and_base_url(None, &srv.base_url);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = rt.block_on(xhh_cli::auth::qr_poll_once(&client, "qid", "web")).unwrap_err();
        assert_eq!(err.exit_code(), 5);
    }

    #[test]
    fn i5_client_keeps_server_accepted_version_999_0_3_and_chrome_141_ua() {
        assert!(xhh_cli::client::build_query("/x", &[], 1700000000, "abc").contains("version=999.0.3"));
        assert!(xhh_cli::client::USER_AGENT.contains("Chrome/141"), "{}", xhh_cli::client::USER_AGENT);
        let q = xhh_cli::client::build_query("/a", &[], 1700000000, "NONCE");
        assert!(q.contains("version=999.0.3"), "{}", q);
    }

    #[test]
    fn m3_redact_covers_cos_tokens_and_xml_tags() {
        let s = xhh_cli::cookie::redact_secrets(r#"{"tmpSecretKey":"SK-SECRET","sessionToken":"TOK-SECRET","Authorization":"AUTH-SECRET"} <Error><Signature>SIG-SECRET</Signature><SecurityToken>SEC-TOK</SecurityToken></Error>"#);
        for secret in ["SK-SECRET", "TOK-SECRET", "AUTH-SECRET", "SIG-SECRET", "SEC-TOK"] {
            assert!(!s.contains(secret), "secret {} leaked in: {}", secret, s);
        }
    }

}

mod review_fix2_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    // Code-review 两轴复查确认项的回归测试（全部离线 mock）
    use super::common::{spawn_mock, TempHome};
    use std::process::{Command, Stdio};

    fn write_login_cookie(home: &std::path::Path, extra: &str) {
        std::fs::create_dir_all(home.join("bin")).unwrap();
        let ck = format!("user_pkey=test_pkey_value_long_enough_1234567890; pkey=test_pkey_value_long_enough_1234567890; user_heybox_id=12345{}", extra);
        std::fs::write(home.join("bin/cookies.json"), serde_json::json!({"cookie": ck, "pkey": "test_pkey_value_long_enough_1234567890"}).to_string()).unwrap();
    }

    fn run_bin(home: &std::path::Path, base: &str, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
            .env("XHH_HOME", home)
            .env("XHH_API_BASE_URL", base)
            .env("XHH_COS_BASE_URL_OVERRIDE", base)
            .args(args)
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
            .output().unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
    }

    #[test]
    fn sms_and_2fa_and_qr_start_captcha_return_exit_5_via_cli_or_type() {
        let th = TempHome::new("cr2_login_cap");
        let home = th.home().to_path_buf();
        let srv = spawn_mock(|_, req| {
            if req.path.starts_with("/account/get_login_code") { return (200, vec![], r#"{"status":"show_captcha","msg":"captcha"}"#.into()); }
            if req.path.starts_with("/account/login_code") { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
            if req.path.starts_with("/account/google_2fa_verify") { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
            if req.path.starts_with("/account/get_qrcode_url") { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
            (200, vec![], r#"{"status":"ok","result":{}}"#.into())
        });
        let base = srv.base_url.clone();
        let (code, out, err) = run_bin(&home, &base, &["login", "send", "13800138000", "--json"]);
        assert_eq!(code, 5, "sms_send captcha exit should be 5: {out} {err}");
        let (code, _, _) = run_bin(&home, &base, &["login", "verify", "13800138000", "123456", "--json"]);
        assert_eq!(code, 5, "sms_verify captcha exit should be 5");
        std::fs::write(home.join(".xhh-pending-login.json"), r#"{"cookies":"pkey=x"}"#).unwrap();
        let (code, _, _) = run_bin(&home, &base, &["login", "2fa", "123456", "--json"]);
        assert_eq!(code, 5, "2fa captcha exit should be 5");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let client = xhh_cli::client::Client::with_cookie_and_base_url(None, &base);
        let err_q = rt.block_on(xhh_cli::auth::qr_start(&client, "web")).unwrap_err();
        assert!(err_q.is_captcha(), "qr_start error must carry is_captcha: {err_q}");
    }

    #[test]
    fn upload_token_and_callback_captcha_return_exit_5() {
        let th = TempHome::new("cr2_up_cap");
        let home = th.home().to_path_buf();
        write_login_cookie(&home, "");
        let img = home.join("a.png");
        write_png_1x1(&img);
        for fail_stage in ["token", "callback"] {
            let stage = fail_stage.to_string();
            let srv = spawn_mock(move |_, req| {
                if req.path.contains("upload/info") { return (200, vec![], r#"{"status":"ok","result":{"files":[{"key":"x/y.png"}],"keys":["x/y.png"],"region":"ap-shanghai","bucket":"test-bucket-123","host":"cos.ap-shanghai.myqcloud.com"}}"#.into()); }
                if req.path.contains("upload/token") && stage == "token" { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
                if req.path.contains("upload/token") { return (200, vec![], r#"{"status":"ok","result":{"credentials":{"tmpSecretId":"AKID","tmpSecretKey":"sk","sessionToken":"tok"}}}"#.into()); }
                if req.path.starts_with("/test-bucket-123/") { return (200, vec![], String::new()); }
                if req.path.contains("upload/callback") { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
                (200, vec![], r#"{"status":"ok","result":{}}"#.into())
            });
            let out = Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
                .env("XHH_HOME", &home).env("XHH_API_BASE_URL", &srv.base_url)
                .env("XHH_COS_BASE_URL_OVERRIDE", &srv.base_url)
                .args(["upload", img.to_str().unwrap(), "--yes", "--json"]).output().unwrap();
            assert_eq!(out.status.code().unwrap(), 5, "upload stage {fail_stage} captcha should exit 5: {}", String::from_utf8_lossy(&out.stdout));
        }
    }

    #[test]
    fn anonymous_search_carries_local_cookies_and_captcha_exit_5() {
        let th = TempHome::new("cr2_anon_ck");
        let home = th.home().to_path_buf();
        write_login_cookie(&home, "; x_xhh_tokenid=risk_token_value_123");
        let srv = spawn_mock(|_, req| {
            if req.path.starts_with("/bbs/app/api/general/search") { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
            (200, vec![], r#"{"status":"ok","result":{}}"#.into())
        });
        let (code, _, _) = run_bin(&home, &srv.base_url, &["search", "艾尔登法环", "--json"]);
        assert_eq!(code, 5, "search show_captcha must exit 5");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let client = xhh_cli::client::Client::with_local_cookie_header(&home);
        assert!(client.cookie_header().unwrap_or_default().as_str().contains("x_xhh_tokenid=risk_token_value_123"));
        let _ = rt.block_on(client.get_json_typed("/bbs/app/api/general/search/v1", &[]));
        assert!(srv.call_count() >= 1);
    }

    #[test]
    fn limits_checks_can_post_and_max_words_before_upload() {
        let th = TempHome::new("cr2_limits_gate");
        let home = th.home().to_path_buf();
        write_login_cookie(&home, "");
        let srv = spawn_mock(|_, req| {
            if req.path.starts_with("/bbs/app/profile/post/limits") { return (200, vec![], r#"{"status":"ok","result":{"can_post_link":false,"max_words":10,"max_title_len":30,"max_image_num":5}}"#.into()); }
            (200, vec![], r#"{"status":"ok","result":{}}"#.into())
        });
        let (code, out, err) = run_bin(&home, &srv.base_url, &["post", "--title", "测试标题", "--text", "正文内容", "--yes", "--json"]);
        assert_ne!(code, 0, "limits must block when can_post_link=false: {out} {err}");
        assert_eq!(srv.call_count(), 1, "must NOT upload or post after limits rejection");
        let srv2 = spawn_mock(|_, req| {
            if req.path.starts_with("/bbs/app/profile/post/limits") { return (200, vec![], r#"{"status":"ok","result":{"can_post_link":true,"max_words":3}}"#.into()); }
            (200, vec![], r#"{"status":"ok","result":{}}"#.into())
        });
        let (code2, _, _) = run_bin(&home, &srv2.base_url, &["post", "--title", "标题字", "--text", "超过三个字的正文", "--yes", "--json"]);
        assert_ne!(code2, 0, "max_words exceeded must block");
        assert_eq!(srv2.call_count(), 1);
    }

    #[test]
    fn link_tag_stays_27_and_post_dry_run_shows_full_form_fields() {
        let th = TempHome::new("cr2_tag_fixed");
        let home = th.home().to_path_buf();
        let (code, out, _) = run_bin(&home, "http://127.0.0.1:1", &["post", "--title", "标题", "--text", "正文 abc", "--topic", "123", "--link-tag", "99", "--json"]);
        assert_eq!(code, 2, "--link-tag override must be rejected (ADR2 fixed 27): {out}");
        let (code2, out2, _) = run_bin(&home, "http://127.0.0.1:1", &["post", "--title", "标题", "--text", "正文 abc", "--topic", "123", "--json"]);
        assert_eq!(code2, 0);
        let v: serde_json::Value = serde_json::from_str(&out2).unwrap();
        assert_eq!(v["preview"]["link_tag"], serde_json::json!("27"));
        assert!(v["preview"].get("hashtags").is_some());
        assert!(v["preview"].get("text").is_some(), "preview must show full text JSON form field: {out2}");
        assert!(v["preview"].get("words_count").is_some());
    }

    fn write_png_1x1(p: &std::path::Path) {
        let v = vec![137,80,78,71,13,10,26,10, 0,0,0,13, 73,72,68,82, 0,0,0,1, 0,0,0,1, 8,6,0,0,0, 0x1f,0x15,0xc4,0x89];
        std::fs::write(p, &v).unwrap();
    }

}

