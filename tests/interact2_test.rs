mod common;
use common::spawn_mock;
use xiaoheihe_search::write_api::{coin_form, vote_form, parse_opt_ids};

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
    let bin = env!("CARGO_BIN_EXE_xhh-search");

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
