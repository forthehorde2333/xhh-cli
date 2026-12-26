mod common;

mod read_search_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use super::common::spawn_mock;
    use std::path::PathBuf;
    use xhh_cli::post_content::{extract_link_id, parse_post_content};

    fn tmp_home(tag: &str, with_login: bool) -> super::common::TempHome {
        let th = super::common::TempHome::new(&format!("read-{}", tag));
        std::fs::create_dir_all(th.path.join("bin")).unwrap();
        if with_login {
            std::fs::write(th.path.join("bin/cookies.json"), serde_json::json!({"cookie":"user_pkey=PK_R","pkey":"PK_R"}).to_string()).unwrap();
        }
        th
    }
    fn run_cli(home: &PathBuf, base: &str, args: &[&str]) -> (i32, String, String) {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
            .env("XHH_HOME", home).env("XHH_API_BASE_URL", base)
            .args(args).output().unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    }

    #[test]
    fn parse_link_id_input_variants() {
        assert_eq!(extract_link_id("12345").unwrap(), "12345");
        assert_eq!(extract_link_id("https://www.xiaoheihe.cn/app/bbs/link/12345").unwrap(), "12345");
        assert_eq!(extract_link_id("https://www.xiaoheihe.cn/app/bbs/link/12345?from=share").unwrap(), "12345");
        assert!(extract_link_id("abc").is_err());
        assert!(extract_link_id("").is_err());
        assert!(extract_link_id("-1").is_err());
    }

    #[test]
    fn parse_post_content_html_and_blocks_and_video() {
        let l1 = serde_json::json!({"linkid":123,"text":"<p>第一段<br>第二行<img src='https://img/a.jpg' data-original='https://img/a_orig.jpg'></p>","create_at":1704067200});
        let p1 = parse_post_content(&l1, "123");
        assert_eq!(p1.kind, "image");
        assert!(p1.text.contains("第一段") && p1.text.contains("第二行") && !p1.text.contains("<p>"));
        assert_eq!(p1.images[0].url, "https://img/a_orig.jpg");

        let l2 = serde_json::json!({"linkid":124,"text":r#"[{"type":"text","text":"开头"},{"type":"html","text":"<p>中段</p>"},{"type":"img","url":"https://img/b.png","width":800,"height":600},{"type":"img","url":"https://img/b.png","width":800,"height":600}]"#});
        let p2 = parse_post_content(&l2, "124");
        assert!(p2.text.contains("开头") && p2.text.contains("中段"));
        assert_eq!(p2.images.len(), 1);
        assert_eq!(p2.images[0].width, Some(800));
        assert_eq!(p2.images[0].height, Some(600));

        let l3 = serde_json::json!({"text":"hello"});
        assert_eq!(parse_post_content(&l3, "1").kind, "text");
        let l4 = serde_json::json!({"text":"v","has_video":1,"video_url":"https://v/x.mp4"});
        let p4 = parse_post_content(&l4, "1");
        assert_eq!(p4.kind, "video");
        assert!(p4.video.is_some());

        let l5 = serde_json::json!({"text":"","imgs":["u1","u2"]});
        let p5 = parse_post_content(&l5, "1");
        assert_eq!(p5.kind, "image");
        assert_eq!(p5.images.len(), 2);
    }

    #[test]
    fn cli_read_json_human_and_errors() {
        let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":987654,"title":"标题","text":"<p>正文A</p><p>正文B</p><img src='https://img/x.jpg'>","create_at":1704067200},"comments":[],"total_floor_num":0}}"#.to_string()));
        let h = tmp_home("r1", false);
        let (code, out, _) = run_cli(&h, &srv.base_url, &["read", "987654", "--json"]);
        assert_eq!(code, 0, "{}", out);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["link_id"], "987654");
        assert_eq!(v["kind"], "image");
        assert!(v.get("create_at").is_some());

        let (c2, o2, _) = run_cli(&h, &srv.base_url, &["read", "https://www.xiaoheihe.cn/app/bbs/link/987654"]);
        assert_eq!(c2, 0, "{}", o2);
        assert!(o2.contains("正文A") && o2.contains("https://img/x.jpg"));
        assert!(!o2.contains("└"));

        assert_eq!(run_cli(&h, &srv.base_url, &["read", "abc"]).0, 2);

        let cap = spawn_mock(|_, _| (200, vec![], r#"{"status":"show_captcha"}"#.to_string()));
        assert_eq!(run_cli(&h, &cap.base_url, &["read", "987654"]).0, 5);
    }

    #[test]
    fn cli_search_with_comments_anon_limit_error_skip_and_captcha_partial() {
        let search_body = r#"{"status":"ok","result":{"items":[{"type":"link","info":{"linkid":101,"title":"T1"}},{"type":"link","info":{"linkid":102,"title":"T2"}},{"type":"link","info":{"linkid":103,"title":"T3"}},{"type":"link","info":{"linkid":104,"title":"T4"}},{"type":"link","info":{"linkid":105,"title":"T5"}},{"type":"link","info":{"linkid":106,"title":"T6"}}],"total":6,"link_ids":[101,102,103,104,105,106],"game_ids":[],"user_ids":[]}}"#;
        // 构造真实 search 能解析的结构
        let srv = spawn_mock(move |_, req| {
            if req.path == "/bbs/app/api/general/search/v1" {
                (200, vec![], r#"{"status":"ok","result":{"items":[{"type":"link","info":{"linkid":101,"title":"T1","description":"d"}},{"type":"link","info":{"linkid":102,"title":"T2","description":"d"}},{"type":"link","info":{"linkid":103,"title":"T3","description":"d"}},{"type":"link","info":{"linkid":104,"title":"T4","description":"d"}},{"type":"link","info":{"linkid":105,"title":"T5","description":"d"}},{"type":"link","info":{"linkid":106,"title":"T6","description":"d"}}],"total":6}}"#.to_string())
            } else {
                let lid = req.query_param("link_id").unwrap_or_default();
                if lid == "102" { return (200, vec![], r#"{"status":"error","msg":"帖子已删"}"#.to_string()); }
                (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":1},"comments":[{"commentid":1,"content":"楼中楼评论","comment_ids":[],"sub_comments":[]}],"total_floor_num":1,"total_page":1}}"#.to_string())
            }
        });
        let _ = search_body;
        let h = tmp_home("swc_anon", false);
        let (code, out, _) = run_cli(&h, &srv.base_url, &["search", "游戏", "--type", "link", "--with-comments", "--comment-top", "2", "--json"]);
        assert_eq!(code, 0, "{}", out);
        assert_eq!(srv.call_count(), 1 + 3, "anon should fetch at most 3 comment trees");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(v["items"][0].get("top_comments").is_some() && v["items"][0]["top_comments"].as_array().unwrap().len() <= 2);
        assert!(v["items"][1].get("comments_error").is_some(), "item 102 should carry comments_error: {}", v["items"][1]);
        // 不带 --with-comments 不含 top_comments 键
        let (_, out_plain, _) = run_cli(&h, &srv.base_url, &["search", "游戏", "--type", "link", "--json"]);
        assert!(!out_plain.contains("top_comments"));

        // 登录态最多 5 帖
        let srv2 = spawn_mock(move |_, req| {
            if req.path == "/bbs/app/api/general/search/v1" {
                (200, vec![], r#"{"status":"ok","result":{"items":[{"type":"link","info":{"linkid":101,"title":"T1"}},{"type":"link","info":{"linkid":102,"title":"T2"}},{"type":"link","info":{"linkid":103,"title":"T3"}},{"type":"link","info":{"linkid":104,"title":"T4"}},{"type":"link","info":{"linkid":105,"title":"T5"}},{"type":"link","info":{"linkid":106,"title":"T6"}}],"total":6}}"#.to_string())
            } else {
                (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":1},"comments":[],"total_floor_num":0,"total_page":1}}"#.to_string())
            }
        });
        let h2 = tmp_home("swc_login", true);
        let (c2, _, _) = run_cli(&h2, &srv2.base_url, &["search", "游戏", "--with-comments", "--json"]);
        assert_eq!(c2, 0);
        assert_eq!(srv2.call_count(), 1 + 5, "logged in should fetch at most 5 trees");

        // 第 2 帖 show_captcha 立即停止
        let srv3 = spawn_mock(move |_, req| {
            if req.path == "/bbs/app/api/general/search/v1" {
                (200, vec![], r#"{"status":"ok","result":{"items":[{"type":"link","info":{"linkid":101,"title":"T1"}},{"type":"link","info":{"linkid":102,"title":"T2"}},{"type":"link","info":{"linkid":103,"title":"T3"}}],"total":3}}"#.to_string())
            } else {
                let lid = req.query_param("link_id").unwrap_or_default();
                if lid == "102" { (200, vec![], r#"{"status":"show_captcha"}"#.to_string()) }
                else { (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":1},"comments":[],"total_floor_num":0,"total_page":1}}"#.to_string()) }
            }
        });
        let h3 = tmp_home("swc_cap", true);
        let (c3, o3, e3) = run_cli(&h3, &srv3.base_url, &["search", "游戏", "--with-comments", "--json"]);
        assert_eq!(c3, 5, "{} {}", o3, e3);
        assert_eq!(srv3.call_count(), 1 + 2, "must stop after 2nd link tree hit captcha");
        let pv: serde_json::Value = serde_json::from_str(&o3).unwrap();
        assert_eq!(pv["partial"], true);
    }

    fn run_cli_out(home: &PathBuf, out_dir: &PathBuf, base: &str, args: &[&str]) -> (i32, String, String) {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
            .env("XHH_HOME", home).env("XHH_OUTPUT_DIR", out_dir).env("XHH_API_BASE_URL", base)
            .args(args).output().unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    }

    #[test]
    fn read_with_comments_reuses_grouped_comments_from_tree_without_second_request() {
        let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":123,"title":"T","text":"正文内容"},"total_floor_num":5,"total_page":1,"comments":[{"comment":[{"commentid":9001,"userid":42,"text":"主楼内容","up":5,"user":{"username":"盒友甲"}}]}]}}"#.to_string()));
        let h = tmp_home("rc_reuse", false);
        let out = tmp_home("rc_reuse_out", false);
        let (code, stdout, stderr) = run_cli_out(&h, &out, &srv.base_url, &["read", "123", "--with-comments", "--json"]);
        assert_eq!(code, 0, "stdout={} stderr={}", stdout, stderr);
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(v["comments"][0]["author"], "盒友甲", "{}", v);
        assert_eq!(v["comments"][0]["id"], 9001, "{}", v);
        assert!(v["comments"][0]["content"].as_str().unwrap().contains("主楼内容"));
        assert_eq!(srv.call_count(), 1, "should not issue a second comments request");
        let dir = v["dir"].as_str().unwrap();
        let disk: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(dir).join("post.json")).unwrap()).unwrap();
        assert_eq!(disk["comments"], v["comments"]);
        let _ = std::fs::remove_dir_all(&h);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn read_with_comments_on_captcha_during_fallback_keeps_post_and_returns_5() {
        let srv = spawn_mock(|i, _| {
            if i == 0 {
                (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":456,"title":"T","text":"正文内容"},"comments":[],"total_floor_num":47}}"#.to_string())
            } else {
                (200, vec![], r#"{"status":"show_captcha"}"#.to_string())
            }
        });
        let h = tmp_home("rc_cap", false);
        let out = tmp_home("rc_cap_out", false);
        let (code, stdout, stderr) = run_cli_out(&h, &out, &srv.base_url, &["read", "456", "--with-comments", "--json"]);
        assert_eq!(code, 5, "stdout={} stderr={}", stdout, stderr);
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(v["partial"], true, "{}", v);
        assert!(v["text"].as_str().unwrap().contains("正文内容"));
        let dir = v["dir"].as_str().unwrap();
        let disk: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(dir).join("post.json")).unwrap()).unwrap();
        assert!(disk["text"].as_str().unwrap().contains("正文内容"));
        let _ = std::fs::remove_dir_all(&h);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn read_without_comments_json_matches_post_json_and_prints_share_url() {
        let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":789,"title":"标题","text":"正文","share_url":"https://www.xiaoheihe.cn/app/bbs/link/789","user":{"username":"作者"},"userid":9},"comments":[],"total_floor_num":0}}"#.to_string()));
        let h = tmp_home("rc_same", false);
        let out = tmp_home("rc_same_out", false);
        let (code, stdout, _) = run_cli_out(&h, &out, &srv.base_url, &["read", "789", "--json"]);
        assert_eq!(code, 0);
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        let dir = v["dir"].as_str().unwrap();
        let disk: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(dir).join("post.json")).unwrap()).unwrap();
        assert_eq!(disk["link_id"], v["link_id"]);
        assert_eq!(disk["title"], v["title"]);
        assert_eq!(disk["text"], v["text"]);
        let (c2, human, _) = run_cli_out(&h, &out, &srv.base_url, &["read", "789"]);
        assert_eq!(c2, 0);
        assert!(human.contains("链接: https://www.xiaoheihe.cn/app/bbs/link/789"), "{}", human);
        let _ = std::fs::remove_dir_all(&h);
        let _ = std::fs::remove_dir_all(&out);
    }

}

mod post_content_counts_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use xhh_cli::post_content::*;

    #[test]
    fn read_counts_and_description_fallback_from_real_payload_shape() {
        let link = serde_json::json!({
            "title": "DSH更新",
            "description": "经过几个版本的小修小补，终于来到了新的alpha版本",
            "link_award_num": 30,
            "up": 0,
            "click": 512,
            "comment_num": 17
        });
        let p = parse_post_content(&link, "200783719");
        assert_eq!(p.like_num, 30, "like_num must come from link_award_num, not 0-valued up");
        assert_eq!(p.view_num, 512, "view_num must come from click");
        assert!(p.text.contains("alpha"), "fallback to description summary when text missing: {}", p.text);
    }

    #[test]
    fn strip_html_keeps_literal_less_than_and_uppercase_br_newlines() {
        let basic = strip_html_basic("公式 3 < 5 且 2 < 3 结尾");
        assert!(basic.contains("3 < 5"), "literal '<' swallowed: {}", basic);
        assert!(basic.contains("结尾"), "tail swallowed: {}", basic);
        let plain = html_to_plain_text("a<br class=\"x\">b<BR>c</P>d");
        let lines: Vec<&str> = plain.lines().filter(|l| !l.trim().is_empty()).collect();
        assert!(lines.len() >= 3, "expected >=3 lines, got {:?}", lines);
    }

    #[test]
    fn extract_html_images_ignores_data_src_and_reads_width() {
        let html = r#"<img data-src="https://cdn/t.jpg" data-original="https://cdn/orig.jpg" src="https://cdn/full.jpg" width="640" height="360">"#;
        let imgs = extract_html_images(html);
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].0, "https://cdn/orig.jpg");
        assert_eq!(imgs[0].1, Some(640));
        assert_eq!(imgs[0].2, Some(360));

        let html2 = r#"<img data-src="https://cdn/t.jpg" src="https://cdn/full.jpg">"#;
        let imgs2 = extract_html_images(html2);
        assert_eq!(imgs2.len(), 1);
        assert_eq!(imgs2[0].0, "https://cdn/full.jpg", "must read src not data-src");
    }

    #[test]
    fn percent_decode_urlencode_roundtrip_and_cookie_header_idempotent() {
        use xhh_cli::auth::percent_decode;
        use xhh_cli::client::urlencode;
        use xhh_cli::cookie::CookieJar;
        let pool = ['中', '文', 'a', 'B', '9', '+', '%', '=', '~', ' ', ';', '/'];
        let mut seed: u64 = 0x9e3779b97f4a7c15;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..200 {
            let len = (next() % 10) as usize;
            let mut s = String::new();
            for _ in 0..len {
                s.push(pool[(next() as usize) % pool.len()]);
            }
            assert_eq!(percent_decode(&urlencode(&s)), s, "roundtrip failed for {:?}", s);
        }
        let mut jar = CookieJar::default();
        jar.set("nickname", "中文昵称");
        jar.set("user_pkey", "PK_X");
        let h = jar.to_header();
        assert_eq!(CookieJar::parse(&h).to_header(), h, "cookie header not idempotent: {}", h);
    }

}

