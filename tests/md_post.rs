mod common;

mod md_post_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use std::path::Path;
    use super::common::spawn_mock;
    use xhh_cli::md_post::*;

    fn tmp_dir(tag: &str) -> super::common::TempHome {
        let th = super::common::TempHome::new(&format!("md-{}", tag));
        std::fs::create_dir_all(th.path.join("bin")).unwrap();
        th
    }
    fn make_png(path: &Path) -> Vec<u8> {
        // 最小 PNG 头 24 字节（image_dimensions 读取 IHDR 宽高）
        let mut b = vec![137,80,78,71,13,10,26,10, 0,0,0,13, 73,72,68,82];
        b.extend_from_slice(&10u32.to_be_bytes()); b.extend_from_slice(&20u32.to_be_bytes());
        b.extend_from_slice(&[8,6,0,0,0,0,0,0,0]);
        std::fs::write(path, &b).unwrap();
        b
    }
    fn run_cli(home: &Path, base: &str, args: &[&str]) -> (i32, String, String) {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
            .env("XHH_HOME", home).env("XHH_API_BASE_URL", base)
            .env("XHH_COS_BASE_URL_OVERRIDE", base).args(args).output().unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    }

    #[test]
    fn markdown_blocks_and_inline_rules() {
        let dir = tmp_dir("blocks");
        let md = "# 标题\n\n第一行\n第二行\n\n> 引用\n\n- a\n- b\n\n###### h6\n\n```\n**not bold** ![x](missing.png)\n```\n\n**粗** *斜* `code` [链接](https://a.com) [坏链接](javascript:alert(1)) <script>&\"";
        let r = render_markdown(md, &dir);
        assert!(r.html.contains("<h1>标题</h1>"), "{}", r.html);
        assert!(r.html.contains("<h6>h6</h6>"));
        assert!(r.html.contains("<p>第一行<br>第二行</p>"));
        assert!(r.html.contains("<blockquote><p>引用</p></blockquote>"));
        assert!(r.html.contains("<ul><li>a</li><li>b</li></ul>"));
        assert!(r.html.contains("<pre><code>**not bold** ![x](missing.png)</code></pre>"));
        assert!(r.local_images.is_empty(), "code block image must not be collected");
        assert!(r.html.contains("<strong>粗</strong>") && r.html.contains("<i>斜</i>") && r.html.contains("<code>code</code>"));
        assert!(r.html.contains("<a href=\"https://a.com\">链接</a>"));
        assert!(!r.html.contains("javascript:"));
        assert!(!r.html.contains("<script>"));
    }

    #[test]
    fn markdown_local_and_external_images_dedup_and_validate() {
        let dir = tmp_dir("imgs");
        make_png(&dir.join("local.png"));
        std::fs::write(dir.join("bad.txt"), b"hello").unwrap();
        let r = render_markdown("![a](local.png) ![b](./local.png) ![c](https://ext.com/1.png)", &dir);
        assert_eq!(r.local_images.len(), 1, "dedup local");
        assert_eq!(r.local_images[0].width, 10);
        assert_eq!(r.external_images, vec!["https://ext.com/1.png".to_string()]);
        assert!(r.html.contains("data-width=\"10\""));
        assert!(validate_local_image_for_md(&dir.join("bad.txt")).is_err());
        assert!(validate_local_image_for_md(&dir.join("missing.png")).is_err());
        let bytes_25mb = vec![0u8; 21 * 1024 * 1024];
        assert!(validate_local_image_bytes(&dir.join("x.png"), Some(bytes_25mb.len() as u64)).is_err());
    }

    #[test]
    fn build_markdown_post_form_structure() {
        let dir = tmp_dir("form");
        let p = dir.join("a.png"); make_png(&p);
        let r = render_markdown("正文内容 ![x](a.png) ![e](https://e.com/1.png)", &dir);
        let up_local = vec![(std::fs::canonicalize(&p).unwrap(), "https://cos/up_a.png".to_string())];
        let extra = vec![("https://cos/extra.png".to_string(), 100, 200)];
        let form = build_markdown_post_form("我的标题", &r, &up_local, &[], &extra, &["5".to_string()]).unwrap();
        let map: std::collections::HashMap<_, _> = form.into_iter().collect();
        assert_eq!(map["link_tag"], "27");
        assert_eq!(map["title"], "我的标题");
        let blocks: Vec<serde_json::Value> = serde_json::from_str(&map["text"]).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["type"], "html");
        assert!(blocks[0]["text"].as_str().unwrap().contains("src=\"https://cos/up_a.png\""));
        assert_eq!(blocks[1]["type"], "img");
        assert_eq!(map["desc"], r.plain_text.chars().take(100).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "));
        assert_eq!(map["topic_ids"], "5");
    }

    #[test]
    fn cli_md_render_and_post_arg_validation_and_dry_run() {
        let dir = tmp_dir("cli");
        make_png(&dir.join("a.png"));
        std::fs::write(dir.join("a.md"), "你好 ![x](a.png)").unwrap();
        std::fs::write(dir.join("bad.md"), "你好 ![x](missing.png)").unwrap();
        let (code, out, _) = run_cli(&dir, "http://127.0.0.1:9", &["md-render", "--file", dir.join("a.md").to_str().unwrap(), "--json"]);
        assert_eq!(code, 0, "{}", out);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(v["html"].as_str().unwrap().contains("preview://local/0"), "{}", v["html"]);

        // 互斥校验：同时传或都不传 -> 2（含 --yes）
        for args in [
            vec!["post", "--title", "T", "--text", "b", "--md-file", "a.md"],
            vec!["post", "--title", "T"],
            vec!["post", "--title", "T", "--text", "b", "--md-file", "a.md", "--yes"],
        ] {
            assert_eq!(run_cli(&dir, "http://127.0.0.1:9", &args).0, 2, "expected 2 for {:?}", args);
        }
        // 不带 --yes 不登录预览退出 0
        let srv = spawn_mock(|_, _| (200, vec![], r#"{}"#.to_string()));
        let md_path = dir.join("a.md");
        let (c0, o0, _) = run_cli(&dir, &srv.base_url, &["post", "--title", "T", "--md-file", md_path.to_str().unwrap(), "--json"]);
        assert_eq!(c0, 0, "{}", o0);
        assert!(o0.contains("dry_run"));
        assert_eq!(srv.call_count(), 0);
        // 引用不存在本地图 dry-run 报 2
        let bad_path = dir.join("bad.md");
        assert_eq!(run_cli(&dir, &srv.base_url, &["post", "--title", "T", "--md-file", bad_path.to_str().unwrap()]).0, 2);
    }

    #[test]
    fn cli_post_markdown_yes_uploads_and_rehost_external_flag() {
        let srv = spawn_mock(|_, req| {
            let path = req.path.as_str();
            let body = if path.contains("upload/info") { r#"{"status":"ok","result":{"keys":["/k/a.png"],"region":"ap-shanghai","bucket":"imgheybox-1251007209"}}"#.to_string() }
            else if path.contains("upload/token") { r#"{"status":"ok","result":{"credentials":{"tmpSecretId":"sid","tmpSecretKey":"skey","sessionToken":"stok"}}}"#.to_string() }
            else if path.contains("upload/callback") { r#"{"status":"ok","result":{"preview_urls":["https://cos.example/k/a.png"]}}"#.to_string() }
            else if path.contains("copy/image") { r#"{"status":"ok","result":{"url":"https://cos.example/rehosted.png"}}"#.to_string() }
            else if path.contains("/link/post") { r#"{"status":"ok","result":{"link_id":888}}"#.to_string() }
            else { "{}".to_string() };
            (200, vec![], body)
        });
        let base = srv.base_url.clone();
        let dir = tmp_dir("pmyes");
        make_png(&dir.join("local.png"));
        std::fs::write(dir.join("m.md"), "正文 ![l](local.png) ![e](https://external.example/e.png)").unwrap();
        std::fs::write(dir.join("bin/cookies.json"), r#"{"cookie":"user_pkey=PK_M","pkey":"PK_M"}"#).unwrap();
        let (c1, o1, e1) = run_cli(&dir, &base, &["post", "--title", "标题", "--md-file", dir.join("m.md").to_str().unwrap(), "--yes"]);
        assert_eq!(c1, 0, "{} {}", o1, e1);
        {
            let r = srv.requests.lock().unwrap();
            assert!(!r.iter().any(|x| x.path.contains("copy/image")), "should not rehost without flag");
            assert!(r.iter().any(|x| x.path.contains("/bbs/app/api/link/post")));
        }
        srv.requests.lock().unwrap().clear();
        let (c2, o2, e2) = run_cli(&dir, &base, &["post", "--title", "标题", "--text", "![e](https://external.example/e.png)", "--markdown", "--rehost-external", "--yes"]);
        assert_eq!(c2, 0, "{} {}", o2, e2);
        assert!(srv.requests.lock().unwrap().iter().any(|x| x.path.contains("copy/image")), "should rehost with flag");
    }

    #[test]
    fn characterization_strip_html_basic_and_html_to_plain_text() {
        use xhh_cli::post_content::{html_to_plain_text, strip_html_basic};
        assert_eq!(strip_html_basic("a<br>b"), "ab");
        assert_eq!(strip_html_basic("x &amp; y &lt;z&gt;"), "x & y <z>");
        assert_eq!(strip_html_basic("  a   b\t c  "), "a b c");
        assert_eq!(strip_html_basic("a\u{0}b"), "a\u{0}b");
        assert_eq!(html_to_plain_text("<p>a<br>b</p><p>c</p>"), "a\nb\nc");
        assert_eq!(html_to_plain_text("x &amp; y"), "x & y");
        assert_eq!(html_to_plain_text("<p>  a   b  </p><div>c</div>"), "a b\nc");
        assert_eq!(html_to_plain_text("<p>a   b</p>\n<div>c &amp; d</div>"), "a b\nc & d");
    }

    #[test]
    fn tilde_fence_does_not_render_images() {
        let md = "~~~\n![x](foo://bar)\n~~~";
        let r = render_markdown(md, Path::new("."));
        assert!(r.local_images.is_empty(), "tilde fence image must not be rendered as local image: {:?}", r.local_images);
        assert!(r.external_images.is_empty(), "tilde fence image must not be treated as external image");
        assert!(validate_markdown_image_urls(md).is_ok(), "tilde fence content must be skipped by validator");
    }

    #[test]
    fn inline_code_image_not_rejected() {
        let md = "行内 `![x](foo://bar)` 不是图片";
        assert!(validate_markdown_image_urls(md).is_ok(), "inline code must be skipped by validator");
        let r = render_markdown(md, Path::new("."));
        assert!(r.local_images.is_empty() && r.external_images.is_empty(), "inline code must not produce image");
    }

    #[test]
    fn ftp_url_rejected_and_not_placeholder() {
        let md = "![x](ftp://a)";
        assert!(validate_markdown_image_urls(md).is_err(), "ftp:// must be rejected");
        let r = render_markdown(md, Path::new("."));
        assert!(r.local_images.is_empty(), "ftp:// must not become local image placeholder");
    }

    #[test]
    fn build_markdown_post_form_replaces_external_url_containing_ampersand() {
        let dir = tmp_dir("amp");
        let r = render_markdown("![a](https://cdn.example.com/x.png?a=1&b=2)\n\n正文手写 __LOCAL_PLACEHOLDER_0__ 保留", &dir);
        let form = build_markdown_post_form(
            "T",
            &r,
            &[],
            &[("https://cdn.example.com/x.png?a=1&b=2".to_string(), "https://cos/new.png".to_string())],
            &[],
            &[],
        )
        .unwrap();
        let map: std::collections::HashMap<_, _> = form.into_iter().collect();
        let blocks: Vec<serde_json::Value> = serde_json::from_str(&map["text"]).unwrap();
        let html = blocks[0]["text"].as_str().unwrap();
        assert!(html.contains("https://cos/new.png"), "{}", html);
        assert!(!html.contains("cdn.example.com"), "{}", html);
        assert!(html.contains("__LOCAL_PLACEHOLDER_0__"), "body placeholder must remain: {}", html);
    }

    #[test]
    fn image_link_and_bold_wrapped_local_images_are_collected() {
        let dir = tmp_dir("nested");
        make_png(&dir.join("p1.png"));
        make_png(&dir.join("p2.png"));
        let md = "[![alt](p1.png)](https://example.com) and **![b](p2.png)**";
        let r = render_markdown(md, &dir);
        assert_eq!(r.local_images.len(), 2, "html={}", r.html);
        assert!(r.html.contains("<a href=\"https://example.com\"><img"), "{}", r.html);
        assert!(r.html.contains("<strong><img"), "{}", r.html);
        assert!(validate_markdown_image_urls("[![a](ftp://bad/x.png)](https://ok)").is_err());
    }

    #[test]
    fn local_image_validation_rejects_fake_png_magic_and_zero_bytes() {
        let dir = tmp_dir("magic");
        let fake = dir.join("fake.png");
        std::fs::write(&fake, b"not a png but long enough to pass size check").unwrap();
        let zero = dir.join("zero.png");
        std::fs::write(&zero, b"").unwrap();
        assert!(xhh_cli::write_api::read_local_image(&fake).is_err());
        assert!(xhh_cli::write_api::read_local_image(&zero).is_err());
        let r = render_markdown("![x](fake.png)", &dir);
        assert!(!r.local_image_errors.is_empty(), "expected local_image_errors");
    }

}

mod md_fence_property_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use std::path::Path;
    use xhh_cli::md_post::{render_markdown, validate_markdown_image_urls};

    struct XorShift(u64);
    impl XorShift {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
    }

    const FENCE_TICKS: &str = "```";
    const FENCE_TILDES: &str = "~~~";

    #[test]
    fn fenced_images_never_render_and_outside_unsupported_protocol_rejected() {
        // 每个 token 单独一行：围栏标记在行首，模型与实现一致
        let tokens = [FENCE_TICKS, FENCE_TILDES, "```rust", "  ```", "````", "![x](foo://bar)", "![x](a.png)", "`code`", "`x` ![y](foo://bar)", "text", ""];
        let mut rng = XorShift(0x1234_5678_9abc_def1);
        for _ in 0..200 {
            let n = (rng.next() % 8 + 1) as usize;
            let mut lines: Vec<&str> = Vec::new();
            for _ in 0..n {
                lines.push(tokens[(rng.next() as usize) % tokens.len()]);
            }
            let doc = lines.join("\n");
            let mut in_fence = false;
            let mut a_png_outside = false;
            let mut unsupported_outside = false;
            for line in doc.lines() {
                let trimmed = line.trim_start();
                let is_fence = trimmed.starts_with("```") || trimmed.starts_with("~~~");
                if is_fence {
                    in_fence = !in_fence;
                    continue;
                }
                if !in_fence {
                    if line.contains("a.png") { a_png_outside = true; }
                    if line.contains("foo://bar") { unsupported_outside = true; }
                }
            }
            let r = render_markdown(&doc, Path::new("."));
            let has_local = !r.local_images.is_empty();
            if a_png_outside {
                assert!(has_local, "a.png outside fence must render: doc={:?}", doc);
            } else {
                assert!(!has_local, "no local image when a.png only inside fence: {:?} doc={:?}", r.local_images, doc);
            }
            if unsupported_outside {
                assert!(validate_markdown_image_urls(&doc).is_err(), "unsupported outside fence must be rejected: {:?}", doc);
                assert!(!r.local_images.iter().any(|li| li.path.to_string_lossy().contains("foo://bar")), "unsupported must not become placeholder: {:?}", r.local_images);
            } else {
                assert!(validate_markdown_image_urls(&doc).is_ok(), "fenced/inline unsupported should be skipped: {:?}", doc);
            }
        }
    }

}

mod review2_round2_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use xhh_cli::post_content::*;
    use xhh_cli::md_post::*;

    #[test]
    fn video_object_normalized_to_five_contract_keys() {
        let link = serde_json::json!({
            "title": "视频帖",
            "text": "<p>看视频</p>",
            "video": {"play_url": "https://v.example/1.mp4", "pic": "https://i.example/t.jpg"},
            "video_url": "https://v.example/1.mp4",
            "video_thumb": "https://i.example/t.jpg",
            "video_duration": 45,
            "video_width": 1280,
            "video_height": 720
        });
        let p = parse_post_content(&link, "123");
        let v = p.video.unwrap();
        assert_eq!(v.get("url").and_then(|x| x.as_str()), Some("https://v.example/1.mp4"), "video keys: {}", v);
        assert_eq!(v.get("thumb").and_then(|x| x.as_str()), Some("https://i.example/t.jpg"));
        assert!(v.get("duration").is_some() && v.get("width").is_some() && v.get("height").is_some(), "missing keys: {}", v);
        assert!(v.get("raw").is_none() && v.get("play_url").is_none(), "unexpected extra keys: {}", v);
        assert_eq!(p.kind, "video");
    }

    #[test]
    fn markdown_extra_img_dedup_with_inline_images() {
        let rendered = MarkdownRender { html: "<p><img src=\"https://cdn.example/a.jpg\" data-original=\"https://cdn.example/a.jpg\"></p>".into(), plain_text: "图".into(), local_images: vec![], external_images: vec!["https://cdn.example/a.jpg".into()], local_image_errors: vec![] };
        let extra = vec![("https://cdn.example/a.jpg".to_string(), 10, 10), ("https://cdn.example/b.jpg".to_string(), 20, 20)];
        let form = build_markdown_post_form("标题", &rendered, &[], &[], &extra, &[]).unwrap();
        let text = &form.iter().find(|(k, _)| k == "text").unwrap().1;
        let blocks: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(blocks.as_array().unwrap().len(), 2, "duplicate inline image in --img must be skipped: {}", text);
    }
}

