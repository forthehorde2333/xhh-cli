mod common;
use common::spawn_mock;
use xiaoheihe_search::write_api::post_form_payload;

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
    let bin = env!("CARGO_BIN_EXE_xhh-search");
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

    let bin = env!("CARGO_BIN_EXE_xhh-search");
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
