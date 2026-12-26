mod common;

mod cli_test {
    #![allow(dead_code)]
            use xhh_cli::cli::{parse_args, Command};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn search_missing_query_is_param_error() {
        let e = parse_args(&args(&["search"])).unwrap_err();
        assert_eq!(e.code, 2);
    }

    #[test]
    fn search_bad_type_is_param_error() {
        let e = parse_args(&args(&["search", "q", "--type", "bad"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.message.contains("--type"));
    }

    #[test]
    fn search_sort_filter_and_time_range_flags() {
        match parse_args(&args(&["search", "q", "--sort-filter", "hot", "--time-range", "week"])).unwrap() {
            Command::Search { sort_filter, time_range, .. } => {
                assert_eq!(sort_filter, "hot");
                assert_eq!(time_range, "week");
            }
            other => panic!("unexpected {:?}", other),
        }
    }

    #[test]
    fn search_sort_filter_missing_value_is_param_error() {
        let e = parse_args(&args(&["search", "q", "--sort-filter"])).unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.message.contains("--sort-filter"));
    }

    #[test]
    fn search_bad_limit_is_param_error() {
        let e = parse_args(&args(&["search", "q", "--limit", "abc"])).unwrap_err();
        assert_eq!(e.code, 2);
    }

    #[test]
    fn search_defaults() {
        match parse_args(&args(&["search", "艾尔登法环"])).unwrap() {
            Command::Search { q, search_type, limit, offset, sort_filter, time_range, json, .. } => {
                assert_eq!(q, "艾尔登法环");
                assert_eq!(search_type, "link");
                assert_eq!(limit, 20);
                assert_eq!(offset, 0);
                assert_eq!(sort_filter, "");
                assert_eq!(time_range, "");
                assert!(!json);
            }
            other => panic!("unexpected {:?}", other),
        }
    }

    #[test]
    fn comments_defaults_and_sort_new() {
        match parse_args(&args(&["comments", "198769120", "--sort", "new", "--limit", "5"])).unwrap() {
            Command::Comments { link_id, page, limit, sort, json } => {
                assert_eq!(link_id, "198769120");
                assert_eq!(page, 1);
                assert_eq!(limit, 5);
                assert_eq!(sort, "new");
                assert!(!json);
            }
            other => panic!("unexpected {:?}", other),
        }
    }

    #[test]
    fn selftest_and_check_and_help() {
        assert!(matches!(parse_args(&args(&["--selftest"])).unwrap(), Command::Selftest));
        assert!(matches!(parse_args(&args(&["check"])).unwrap(), Command::Check));
        assert!(matches!(parse_args(&args(&[])).unwrap(), Command::Help));
        assert!(matches!(parse_args(&args(&["--help"])).unwrap(), Command::Help));
    }

    #[test]
    fn unknown_command_is_param_error() {
        let e = parse_args(&args(&["nope"])).unwrap_err();
        assert_eq!(e.code, 2);
    }

    #[test]
    fn value_flag_does_not_swallow_next_flag() {
        let e1 = parse_args(&args(&["like-comment", "123", "--link", "--yes"])).unwrap_err();
        assert_eq!(e1.code, 2, "{}", e1.message);
        let e2 = parse_args(&args(&["search", "q", "--sort-filter", "--json"])).unwrap_err();
        assert_eq!(e2.code, 2, "{}", e2.message);
        match parse_args(&args(&["post", "--title", "t", "--text", "-- 分割线"])).unwrap() {
            Command::Post { text, .. } => assert_eq!(text.as_deref(), Some("-- 分割线")),
            other => panic!("unexpected {:?}", other),
        }
    }

}

mod api_test {
    #![allow(dead_code)]
            use xhh_cli::output::{clean_title, parse_comments_response, parse_search_response};

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!("{}/tests/fixtures/{}", env!("CARGO_MANIFEST_DIR"), name)).unwrap()
    }

    #[test]
    fn clean_title_strips_em_tags() {
        assert_eq!(clean_title("72块钱的<em>法环</em>"), "72块钱的法环");
        assert_eq!(clean_title("普通标题"), "普通标题");
    }

    #[test]
    fn parse_link_search() {
        let r = parse_search_response(&fixture("search_link.json"), "link").unwrap();
        assert_eq!(r.r#type, "link");
        assert_eq!(r.total, 1);
        assert_eq!(r.items[0].title, "72块钱的法环");
        assert_eq!(r.items[0].linkid, 198769120);
        assert_eq!(r.items[0].author, "哈哈恒0101");
        assert_eq!(r.items[0].comment_num, 99);
        assert_eq!(r.items[0].award_num, 121);
        assert_eq!(r.items[0].down, 15);
        assert_eq!(r.items[0].hashtags, vec!["艾尔登法环", "steam"]);
    }

    #[test]
    fn parse_game_search() {
        let r = parse_search_response(&fixture("search_game.json"), "game").unwrap();
        assert_eq!(r.total, 1);
        let g = &r.games[0];
        assert_eq!(g.steam_appid, 1245620);
        assert_eq!(g.name, "艾尔登法环");
        assert_eq!(g.price, "¥ 298");
    }

    #[test]
    fn parse_failed_status_is_error() {
        let e = parse_search_response(&fixture("failed.json"), "link").unwrap_err();
        assert!(e.contains("x_xhh_tokenid"));
    }

    #[test]
    fn parse_comments() {
        let r = parse_comments_response(&fixture("comments.json")).unwrap();
        assert_eq!(r.link_id, 198769120);
        assert_eq!(r.title, "72块钱的法环");
        assert_eq!(r.total_floor_num, 2);
        assert_eq!(r.comments.len(), 2);
        assert_eq!(r.comments[1].sub_comments.len(), 1);
        assert_eq!(r.comments[1].sub_comments[0].content, "楼中楼");
    }

    #[test]
    fn parse_real_link_search_skips_space_entries() {
        let r = parse_search_response(&fixture("real_search_link.json"), "link").unwrap();
        assert_eq!(r.total, 1);
        assert_eq!(r.items[0].title, "72块钱的法环");
        assert_eq!(r.items[0].hashtags, vec!["艾尔登法环"]);
    }

    #[test]
    fn parse_real_game_search_object_price_and_platform_infos() {
        let r = parse_search_response(&fixture("real_search_game.json"), "game").unwrap();
        assert_eq!(r.total, 1);
        let g = &r.games[0];
        assert_eq!(g.name, "艾尔登法环");
        assert_eq!(g.steam_appid, 1245620);
        assert_eq!(g.price, "193.7");
        assert_eq!(g.platforms, vec!["steam"]);
    }

    #[test]
    fn parse_real_comments_groups() {
        let r = parse_comments_response(&fixture("real_comments.json")).unwrap();
        assert_eq!(r.link_id, 198769120);
        assert_eq!(r.title, "72块钱的法环");
        assert_eq!(r.total_floor_num, 47);
        assert_eq!(r.comments.len(), 2);
        assert_eq!(r.comments[0].id, 1023898009);
        assert_eq!(r.comments[0].content, "主楼评论");
        assert_eq!(r.comments[0].sub_comments.len(), 1);
        assert_eq!(r.comments[0].sub_comments[0].content, "楼中楼回复");
        assert_eq!(r.comments[1].content, "第二条主楼");
    }

}

mod print_test {
    #![allow(dead_code)]
            use xhh_cli::output::{human_limit, truncate_note, HUMAN_PRINT_LIMIT};

    #[test]
    fn human_limit_caps_at_default() {
        assert_eq!(human_limit(3), 3);
        assert_eq!(human_limit(20), 20);
        assert_eq!(human_limit(21), HUMAN_PRINT_LIMIT);
        assert_eq!(human_limit(0), 0);
    }

    #[test]
    fn truncate_note_reports_remaining_and_file() {
        assert_eq!(truncate_note(3, 3, "results.json"), None);
        assert_eq!(truncate_note(20, 20, "results.json"), None);
        let note = truncate_note(20, 35, "results.json").unwrap();
        assert!(note.contains("15"), "{}", note);
        assert!(note.contains("results.json"), "{}", note);
        let cnote = truncate_note(20, 47, "comments.json").unwrap();
        assert!(cnote.contains("27"), "{}", cnote);
    }

}

mod output_property_test {
    #![allow(dead_code)]
            use serde_json::{json, Value};
    use xhh_cli::output::{parse_comments_value, parse_search_value};

    struct XorShift(u64);
    impl XorShift {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13; x ^= x >> 7; x ^= x << 17;
            self.0 = x; x
        }
        fn pick<T: Clone>(&mut self, xs: &[T]) -> T { xs[(self.next() as usize) % xs.len()].clone() }
    }

    fn rand_scalar(rng: &mut XorShift) -> Value {
        match rng.next() % 6 {
            0 => Value::Null,
            1 => Value::Bool(rng.next().is_multiple_of(2)),
            2 => json!((rng.next() % 1000) as i64),
            3 => json!(-((rng.next() % 1000) as i64)),
            4 => json!(format!("s{}", rng.next() % 100)),
            _ => json!(rng.next() as f64 / 7.0),
        }
    }

    fn rand_comment_item(rng: &mut XorShift) -> Value {
        let mut m = serde_json::Map::new();
        if !rng.next().is_multiple_of(4) { m.insert("commentid".into(), json!(1000 + (rng.next() % 9000) as i64)); }
        if !rng.next().is_multiple_of(4) { m.insert("text".into(), json!(format!("评论{}", rng.next() % 50))); }
        if !rng.next().is_multiple_of(3) { m.insert("user".into(), json!({"username": format!("u{}", rng.next() % 20), "userid": (rng.next() % 500) as i64})); }
        if rng.next().is_multiple_of(3) { m.insert("up".into(), json!((rng.next() % 100) as i64)); }
        if rng.next().is_multiple_of(3) { m.insert("create_at".into(), json!(1700000000 + (rng.next() % 1000) as i64)); }
        if rng.next().is_multiple_of(5) { m.insert("sub_comments".into(), json!([rand_comment_item(rng)])); }
        Value::Object(m)
    }

    fn rand_comment_group(rng: &mut XorShift) -> Value {
        match rng.next() % 4 {
            0 => json!({"comment": [rand_comment_item(rng), rand_comment_item(rng)]}),
            1 => json!({"comment": [rand_comment_item(rng)]}),
            2 => rand_comment_item(rng),
            _ => json!({"unexpected": 1}),
        }
    }

    fn rand_search_item(rng: &mut XorShift, kind: &str) -> Value {
        let info = json!({
            "linkid": (rng.next() % 10000) as i64,
            "title": format!("标题{}", rng.next() % 100),
            "description": "desc",
            "user": {"username": format!("作者{}", rng.next() % 30)},
            "link_award_num": (rng.next() % 50) as i64,
            "comment_num": (rng.next() % 20) as i64,
        });
        json!({"type": kind, "info": info})
    }

    #[test]
    fn parse_search_and_comments_on_random_nested_values_never_panic() {
        let mut rng = XorShift(0x0bad_c0de_1234_5678);
        let types = ["link", "game", "user", "general", "unknown"];
        for i in 0..200 {
            let inner = json!({
                "items": [rand_search_item(&mut rng, "link"), rand_search_item(&mut rng, "game")],
                "total": 2,
            });
            let env = json!({"status": "ok", "result": inner});
            let st = types[i % types.len()];
            let r1 = parse_search_value(&env, st);
            let r2 = parse_search_value(&env, st);
            assert_eq!(r1.is_ok(), r2.is_ok());
            if let (Ok(a), Ok(b)) = (&r1, &r2) {
                assert_eq!(serde_json::to_value(a).unwrap(), serde_json::to_value(b).unwrap());
            }
            let c1 = parse_comments_value(&env);
            let c2 = parse_comments_value(&env);
            assert_eq!(c1.is_ok(), c2.is_ok());
            if let (Ok(a), Ok(b)) = (&c1, &c2) {
                assert_eq!(serde_json::to_value(a).unwrap(), serde_json::to_value(b).unwrap());
            }
        }
    }

    #[test]
    fn parse_comments_groups_preserve_count_invariant() {
        let mut rng = XorShift(0xdead_beef_4242_4242);
        let mut nonempty_hits = 0usize;
        for _ in 0..500 {
            let n = (rng.next() % 6) as usize;
            let mut arr = Vec::new();
            for _ in 0..n { arr.push(rand_comment_group(&mut rng)); }
            let env = json!({"status": "ok", "result": {"link": {"linkid": 1, "title": "t"}, "comments": arr, "total_floor_num": n, "total_page": 1}});
            let c = parse_comments_value(&env).expect("ok envelope must parse");
            assert_eq!(c.comments.len() + c.errors.len(), n, "comments + errors must equal input length");
            if !c.comments.is_empty() { nonempty_hits += 1; }
        }
        assert!(nonempty_hits >= 200, "generator must hit non-empty comments at least 200 times, got {}", nonempty_hits);
    }

    #[test]
    fn parse_search_total_and_items_invariant() {
        let mut rng = XorShift(0x1357_9bdf_2468_ace0);
        let mut nonempty_hits = 0usize;
        for _ in 0..500 {
            let n = 1 + (rng.next() % 5) as usize;
            let mut items = Vec::new();
            for _ in 0..n {
                let kind = if rng.next().is_multiple_of(2) { "link" } else { "game" };
                items.push(rand_search_item(&mut rng, kind));
            }
            let env = json!({"status": "ok", "result": {"items": items, "total": n}});
            let r = parse_search_value(&env, "link").expect("ok envelope must parse");
            let parsed_total = r.items.len() + r.games.len() + r.users.len();
            assert_eq!(parsed_total, n, "items + games + users must equal input count");
            if parsed_total > 0 { nonempty_hits += 1; }
        }
        assert!(nonempty_hits >= 200, "generator must hit nonempty search results, got {}", nonempty_hits);
    }

}

