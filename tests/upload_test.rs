mod common;
use std::path::Path;
use common::spawn_mock;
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
