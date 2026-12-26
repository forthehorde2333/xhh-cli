mod common;

mod store_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use std::path::PathBuf;

    use xhh_cli::cli::search_exit_code;
    use xhh_cli::output::{parse_comments_response, parse_search_response, CommentsResult, SearchResult};
    use xhh_cli::store::{save_comments_in, save_search_in};

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!("{}/tests/fixtures/{}", env!("CARGO_MANIFEST_DIR"), name)).unwrap()
    }

    fn tmp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("xhh-store-test-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn save_search_writes_results_and_list() {
        let home = tmp_home("search");
        let r = parse_search_response(&fixture("search_link.json"), "link").unwrap();
        let dir = save_search_in(&home, &r, "艾尔登法环").unwrap();
        assert!(dir.exists());
        let results = std::fs::read_to_string(dir.join("results.json")).unwrap();
        let list = std::fs::read_to_string(dir.join("list.md")).unwrap();
        assert!(results.contains("72块钱的法环"));
        assert!(list.contains("72块钱的法环"));
        assert!(dir.file_name().unwrap().to_string_lossy().starts_with("link-艾尔登法环-"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn save_comments_writes_comments_json() {
        let home = tmp_home("comments");
        let r = parse_comments_response(&fixture("comments.json")).unwrap();
        let dir = save_comments_in(&home, &r).unwrap();
        assert!(dir.exists());
        let json = std::fs::read_to_string(dir.join("comments.json")).unwrap();
        assert!(json.contains("楼中楼"));
        assert!(dir.file_name().unwrap().to_string_lossy().starts_with("comments-198769120-"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn search_exit_code_is_4_only_on_zero_results() {
        assert_eq!(search_exit_code(0), 4);
        assert_eq!(search_exit_code(1), 0);
    }

    #[test]
    fn parse_user_search() {
        let r = parse_search_response(&fixture("real_search_user.json"), "user").unwrap();
        assert_eq!(r.total, 2);
        assert_eq!(r.users[0].username, "艾登");
        assert_eq!(r.users[0].userid, 12672017);
        assert_eq!(r.users[0].avatar, "https://example.com/a1.jpg");
        assert_eq!(r.users[0].follower_count, 28);
        assert_eq!(r.users[1].username, "老头环怎么你了");
        assert_eq!(r.users[1].follower_count, 0);
    }

    #[test]
    fn comments_errors_collect_bad_entries() {
        let bad = r#"{"status":"ok","msg":"","result":{"link":{"linkid":1,"title":"t"},"total_floor_num":0,"total_page":1,"comments":[{"comment":[{"commentid":1,"text":"ok","user":{"username":"a"}}]},{"bogus":true}]}}"#;
        let r = parse_comments_response(bad).unwrap();
        assert_eq!(r.comments.len(), 1);
        assert_eq!(r.comments[0].content, "ok");
        assert_eq!(r.errors.len(), 1);
        assert!(r.errors[0].contains("comments[1]"));
    }

    #[test]
    fn search_result_serializes_users_and_comments_errors() {
        let r = parse_search_response(&fixture("real_search_user.json"), "user").unwrap();
        let s = serde_json::to_string(&r).unwrap();
        assert!(s.contains("\"users\""));
        let c: CommentsResult = CommentsResult { link_id: 1, title: "t".into(), total_floor_num: 0, total_page: 1, comments: vec![], errors: vec!["e".into()] };
        let cs = serde_json::to_string(&c).unwrap();
        assert!(cs.contains("\"errors\""));
        let _: SearchResult = r;
    }

    #[test]
    fn resolve_home_explicit_env_wins() {
        use std::path::Path;
        let dir = tmp_home("env");
        let user_home = dir.join("user");
        std::fs::create_dir_all(user_home.join(".xiaoheihe-search/bin")).unwrap();
        std::fs::write(user_home.join(".xiaoheihe-search/bin/cookies.json"), "{}").unwrap();
        let got = xhh_cli::store::resolve_home(Some("  C:\\custom_xhh  ".to_string()), &user_home);
        assert_eq!(got, Path::new("C:\\custom_xhh"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_home_uses_new_default_when_no_legacy_cookie() {
        let dir = tmp_home("newonly");
        let user_home = dir.join("user");
        std::fs::create_dir_all(&user_home).unwrap();
        let got = xhh_cli::store::resolve_home(None, &user_home);
        assert_eq!(got, user_home.join(".xhh-cli"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_home_falls_back_to_legacy_cookie_dir() {
        let dir = tmp_home("legacy");
        let user_home = dir.join("user");
        std::fs::create_dir_all(user_home.join(".xiaoheihe-search/bin")).unwrap();
        std::fs::write(user_home.join(".xiaoheihe-search/bin/cookies.json"), "{}").unwrap();
        let got = xhh_cli::store::resolve_home(None, &user_home);
        assert_eq!(got, user_home.join(".xiaoheihe-search"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_home_prefers_existing_new_dir_over_legacy_cookie() {
        let dir = tmp_home("both");
        let user_home = dir.join("user");
        std::fs::create_dir_all(user_home.join(".xiaoheihe-search/bin")).unwrap();
        std::fs::write(user_home.join(".xiaoheihe-search/bin/cookies.json"), "{}").unwrap();
        std::fs::create_dir_all(user_home.join(".xhh-cli")).unwrap();
        let got = xhh_cli::store::resolve_home(Some("".to_string()), &user_home);
        assert_eq!(got, user_home.join(".xhh-cli"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_millisecond_saves_get_distinct_dirs() {
        let home = tmp_home("same_ms");
        let r = parse_search_response(&fixture("search_link.json"), "link").unwrap();
        let d1 = save_search_in(&home, &r, "艾尔登法环").unwrap();
        let d2 = save_search_in(&home, &r, "艾尔登法环").unwrap();
        assert_ne!(d1, d2, "two saves in the same second must get distinct dirs");
        assert!(d1.join("results.json").is_file());
        assert!(d2.join("results.json").is_file());
        let c = parse_comments_response(&fixture("comments.json")).unwrap();
        let c1 = save_comments_in(&home, &c).unwrap();
        let c2 = save_comments_in(&home, &c).unwrap();
        assert_ne!(c1, c2, "two comment saves in the same second must get distinct dirs");
        assert!(c1.join("comments.json").is_file());
        assert!(c2.join("comments.json").is_file());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn unique_dir_creates_missing_parent_and_saves_succeed() {
        let base = tmp_home("missing_parent");
        let _ = std::fs::remove_dir_all(&base);
        let nested = base.join("a").join("b");
        let d = xhh_cli::store::unique_dir(&nested, "item-1").unwrap();
        assert!(d.is_dir());
        assert_eq!(d, nested.join("item-1"));
        // 父目录存在但 save_*_in 的目标父目录首次不存在时也应成功
        let home2 = base.join("fresh_home");
        let r = parse_search_response(&fixture("search_link.json"), "link").unwrap();
        let sd = save_search_in(&home2, &r, "艾尔登法环").unwrap();
        assert!(sd.join("results.json").is_file());
        let c = parse_comments_response(&fixture("comments.json")).unwrap();
        let cd = save_comments_in(&home2.join("nested_comments"), &c).unwrap();
        assert!(cd.join("comments.json").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

}

mod output_dir_test {
        #[allow(dead_code)]
        #[allow(unused_imports)]
    use xhh_cli::store::resolve_output_dir_from;
    use std::path::Path;

    #[test]
    fn output_dir_env_override_wins_and_trims() {
        let d = resolve_output_dir_from(true, Some("E:/my-xhh-out".into()), Some("C:/custom-home".into()), Path::new("C:/custom-home"));
        assert_eq!(d, std::path::PathBuf::from("E:/my-xhh-out"));
    }

    #[test]
    fn explicit_xhh_home_keeps_output_inside_home() {
        let d = resolve_output_dir_from(true, None, Some("C:/custom-home".into()), Path::new("C:/custom-home"));
        assert_eq!(d, std::path::PathBuf::from("C:/custom-home"));
    }

    #[test]
    fn default_normal_run_uses_d_drive_if_exists() {
        let d = resolve_output_dir_from(true, None, None, Path::new("C:/Users/u/.xhh-cli"));
        assert_eq!(d, std::path::PathBuf::from("D:/Atlas/output/xhh-cli"));
        let d2 = resolve_output_dir_from(false, None, None, Path::new("C:/Users/u/.xhh-cli"));
        assert_eq!(d2, std::path::PathBuf::from("C:/Users/u/.xhh-cli"));
        assert_eq!(d, std::path::PathBuf::from("D:/Atlas/output/xhh-cli"));
    }
}

