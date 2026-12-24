mod common;
use common::spawn_mock;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn tmp_home(tag: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let p = std::env::temp_dir().join(format!("xhh-cr3-{}-{}-{}", tag, std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(p.join("bin")).unwrap();
    p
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
