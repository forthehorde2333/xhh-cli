// Code-review 两轴复查确认项的回归测试（全部离线 mock）
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

struct Recorded {
    path: String,
    method: String,
    body: String,
}


fn start_server<F>(handler: F) -> (String, Arc<Mutex<Vec<Recorded>>>)
where
    F: Fn(&Recorded) -> (u16, Vec<String>, String) + Send + Sync + 'static
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let reqs = Arc::new(Mutex::new(Vec::new()));
    let reqs_bg = Arc::clone(&reqs);
    let handler = Arc::new(handler);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { break };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 2048];
            let header_end;
            loop {
                match s.read(&mut chunk) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => { buf.extend_from_slice(&chunk[..n]); if let Some(p) = find_subslice(&buf, b"\r\n\r\n") { header_end = p + 4; break; } }
                }
            }
            let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
            let mut content_len = 0usize;
            for line in head.lines().skip(1) {
                if let Some((k, v)) = line.split_once(':') { if k.eq_ignore_ascii_case("content-length") { content_len = v.trim().parse().unwrap_or(0); } }
            }
            while buf.len() < header_end + content_len {
                match s.read(&mut chunk) { Ok(0) | Err(_) => break, Ok(n) => buf.extend_from_slice(&chunk[..n]) }
            }
            let line0 = head.lines().next().unwrap_or("").to_string();
            let method = line0.split_whitespace().next().unwrap_or("").to_string();
            let target = line0.split_whitespace().nth(1).unwrap_or("").to_string();
            let body = String::from_utf8_lossy(&buf[header_end..]).into_owned();
            let req = Recorded { path: target, method, body };
            reqs_bg.lock().unwrap().push(Recorded { path: req.path.clone(), method: req.method.clone(), body: req.body.clone() });
            let (code, extra, resp_body) = handler(&req);
            let mut out = format!("HTTP/1.1 {} OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n", code, resp_body.len());
            for h in extra { out.push_str(&format!("{}\r\n", h)); }
            out.push_str(&format!("\r\n{}", resp_body));
            let _ = s.write_all(out.as_bytes());
        }
    });
    (format!("http://{}", addr), reqs)
}

fn find_subslice(h: &[u8], n: &[u8]) -> Option<usize> { h.windows(n.len()).position(|w| w == n) }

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
    let home = temp_dir("login_cap");
    let (base, _reqs) = start_server(|req| {
        if req.path.starts_with("/account/get_login_code") { return (200, vec![], r#"{"status":"show_captcha","msg":"captcha"}"#.into()); }
        if req.path.starts_with("/account/login_code") { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
        if req.path.starts_with("/account/google_2fa_verify") { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
        if req.path.starts_with("/account/get_qrcode_url") { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
        (200, vec![], r#"{"status":"ok","result":{}}"#.into())
    });
    let (code, out, err) = run_bin(&home, &base, &["login", "send", "13800138000", "--json"]);
    assert_eq!(code, 5, "sms_send captcha exit should be 5: {out} {err}");
    let (code, _, _) = run_bin(&home, &base, &["login", "verify", "13800138000", "123456", "--json"]);
    assert_eq!(code, 5, "sms_verify captcha exit should be 5");
    std::fs::write(home.join(".xhh-pending-login.json"), r#"{"cookies":"pkey=x"}"#).unwrap();
    let (code, _, _) = run_bin(&home, &base, &["login", "2fa", "123456", "--json"]);
    assert_eq!(code, 5, "2fa captcha exit should be 5");
    // qr_start 类型层面验证 show_captcha 不被抹平
    let rt = tokio::runtime::Runtime::new().unwrap();
    let client = xhh_cli::client::Client::with_cookie_and_base_url(None, &base);
    let err_q = rt.block_on(xhh_cli::auth::qr_start(&client, "web")).unwrap_err();
    assert!(err_q.is_captcha(), "qr_start error must carry is_captcha: {err_q}");
    cleanup(&home);
}

#[test]
fn upload_token_and_callback_captcha_return_exit_5() {
    let home = temp_dir("up_cap");
    write_login_cookie(&home, "");
    let img = home.join("a.png");
    write_png_1x1(&img);
    for fail_stage in ["token", "callback"] {
        let stage = fail_stage.to_string();
        let (base, _reqs) = start_server(move |req| {
            if req.path.contains("upload/info") { return (200, vec![], r#"{"status":"ok","result":{"files":[{"key":"x/y.png"}],"keys":["x/y.png"],"region":"ap-shanghai","bucket":"test-bucket-123","host":"cos.ap-shanghai.myqcloud.com"}}"#.into()); }
            if req.path.contains("upload/token") && stage == "token" { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
            if req.path.contains("upload/token") { return (200, vec![], r#"{"status":"ok","result":{"credentials":{"tmpSecretId":"AKID","tmpSecretKey":"sk","sessionToken":"tok"}}}"#.into()); }
            if req.path.starts_with("/test-bucket-123/") { return (200, vec![], String::new()); }
            if req.path.contains("upload/callback") { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
            (200, vec![], r#"{"status":"ok","result":{}}"#.into())
        });
        // COS PUT 也指到本地 mock（避免外网），token/callback 已足够覆盖阶段
        std::env::set_var("XHH_COS_BASE_URL_OVERRIDE", format!("http://{}", &base[7..]));
        let out = Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
            .env("XHH_HOME", &home).env("XHH_API_BASE_URL", &base)
            .env("XHH_COS_BASE_URL_OVERRIDE", &base)
            .args(["upload", img.to_str().unwrap(), "--yes", "--json"]).output().unwrap();
        std::env::remove_var("XHH_COS_BASE_URL_OVERRIDE");
        assert_eq!(out.status.code().unwrap(), 5, "upload stage {fail_stage} captcha should exit 5: {}", String::from_utf8_lossy(&out.stdout));
    }
    cleanup(&home);
}

#[test]
fn anonymous_search_carries_local_cookies_and_captcha_exit_5() {
    let home = temp_dir("anon_ck");
    write_login_cookie(&home, "; x_xhh_tokenid=risk_token_value_123");
    let (base, reqs) = start_server(|req| {
        if req.path.starts_with("/bbs/app/api/general/search") { return (200, vec![], r#"{"status":"show_captcha"}"#.into()); }
        (200, vec![], r#"{"status":"ok","result":{}}"#.into())
    });
    let (code, _, _) = run_bin(&home, &base, &["search", "艾尔登法环", "--json"]);
    assert_eq!(code, 5, "search show_captcha must exit 5");
    // 匿名请求需带上本地 x_xhh_tokenid 降低风控（spec L38）
    let rt = tokio::runtime::Runtime::new().unwrap();
    let client = xhh_cli::client::Client::with_local_cookie_header(&home);
    assert!(client.cookie_header().unwrap_or_default().as_str().contains("x_xhh_tokenid=risk_token_value_123"));
    let _ = rt.block_on(client.get_json_typed("/bbs/app/api/general/search/v1", &[]));
    assert!(!reqs.lock().unwrap().is_empty());
    cleanup(&home);
}

#[test]
fn limits_checks_can_post_and_max_words_before_upload() {
    let home = temp_dir("limits_gate");
    write_login_cookie(&home, "");
    // can_post_link=false 时不能继续上传或发帖
    let (base, reqs) = start_server(|req| {
        if req.path.starts_with("/bbs/app/profile/post/limits") { return (200, vec![], r#"{"status":"ok","result":{"can_post_link":false,"max_words":10,"max_title_len":30,"max_image_num":5}}"#.into()); }
        (200, vec![], r#"{"status":"ok","result":{}}"#.into())
    });
    let (code, out, err) = run_bin(&home, &base, &["post", "--title", "测试标题", "--text", "正文内容", "--yes", "--json"]);
    assert_ne!(code, 0, "limits must block when can_post_link=false: {out} {err}");
    assert_eq!(reqs.lock().unwrap().len(), 1, "must NOT upload or post after limits rejection");
    // 正文字数超 max_words 同样拦截
    let (base2, reqs2) = start_server(|req| {
        if req.path.starts_with("/bbs/app/profile/post/limits") { return (200, vec![], r#"{"status":"ok","result":{"can_post_link":true,"max_words":3}}"#.into()); }
        (200, vec![], r#"{"status":"ok","result":{}}"#.into())
    });
    let (code2, _, _) = run_bin(&home, &base2, &["post", "--title", "标题字", "--text", "超过三个字的正文", "--yes", "--json"]);
    assert_ne!(code2, 0, "max_words exceeded must block");
    assert_eq!(reqs2.lock().unwrap().len(), 1);
    cleanup(&home);
}

#[test]
fn link_tag_stays_27_and_post_dry_run_shows_full_form_fields() {
    let home = temp_dir("tag_fixed");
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

fn temp_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("xhh-cr2-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}
fn cleanup(p: &std::path::Path) { let _ = std::fs::remove_dir_all(p); }
fn write_png_1x1(p: &std::path::Path) {
    // 1x1 PNG 文件头 + IHDR（足够尺寸解析）
    let v = vec![137,80,78,71,13,10,26,10, 0,0,0,13, 73,72,68,82, 0,0,0,1, 0,0,0,1, 8,6,0,0,0, 0x1f,0x15,0xc4,0x89];
    std::fs::write(p, &v).unwrap();
}
