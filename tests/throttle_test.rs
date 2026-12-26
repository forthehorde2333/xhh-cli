mod common;
use xhh_cli::client::ClientError;
use xhh_cli::throttle::*;

#[test]
fn rate_limited_error_exit_code_is_6_and_display_redacts() {
    let e = ClientError::RateLimited("请求太频繁 pkey=SECRET_123".into());
    assert_eq!(e.exit_code(), 6);
    assert!(!e.to_string().contains("SECRET_123"));
}

#[test]
fn check_write_cooldown_blocks_until_deadline_and_separates_post() {
    let state = RateState { next_write_ts: 1010, next_write_post_ts: 900 };
    assert_eq!(check_write_cooldown(&state, "/bbs/app/link/favour", 1000), Err(10));
    assert_eq!(check_write_cooldown(&state, "/bbs/app/link/favour", 1010), Ok(()));
    assert_eq!(check_write_cooldown(&state, "/bbs/app/api/link/post", 1000), Ok(()));
    assert_eq!(check_write_cooldown(&state, "/account/login_code/", 1000), Ok(()));
    let far = RateState { next_write_ts: 1000 + 999999, next_write_post_ts: 0 };
    assert_eq!(check_write_cooldown(&far, "/bbs/app/link/favour", 1000), Ok(()));
}

#[test]
fn check_write_cooldown_window_and_roundtrip_invariants() {
    let ep = "/bbs/app/link/favour";
    let post_ep = "/bbs/app/api/link/post";
    for now in [1000i64, 1_000_000] {
        for secs in 1u64..=86400 {
            let mut st = RateState::default();
            record_write_sent_to(&mut st, ep, now, secs);
            let deadline = now + secs as i64;
            for remaining in [-5i64, 0, 1, 2, 86400, 86401, 86405] {
                let at = deadline - remaining;
                let expect_ok = remaining <= 0 || remaining > 86400;
                let got = check_write_cooldown(&st, ep, at);
                assert_eq!(got.is_ok(), expect_ok, "now={} secs={} remaining={} got={:?}", now, secs, remaining, got);
                if let Err(r) = got {
                    assert_eq!(r, remaining);
                }
            }
            assert!(check_write_cooldown(&st, post_ep, now + 1).is_ok(), "post field must not be polluted");
        }
    }
    let mut st = RateState::default();
    record_write_sent_to(&mut st, post_ep, 5000, 60);
    assert!(check_write_cooldown(&st, post_ep, 5059).is_err());
    assert!(check_write_cooldown(&st, post_ep, 5060).is_ok());
    assert!(check_write_cooldown(&st, ep, 5001).is_ok(), "normal field must not be polluted by post");
}

#[test]
fn rate_state_file_corrupt_json_or_missing_is_tolerated() {
    let home = std::env::temp_dir().join(format!("xhh-rate-test-{}", std::process::id()));
    std::fs::create_dir_all(home.join("bin")).unwrap();
    std::fs::write(home.join("bin/.rate-state.json"), "{\"next_write").unwrap();
    let s = load_rate_state(&home);
    assert_eq!(s.next_write_ts, 0);
    let s2 = RateState { next_write_ts: 1234, next_write_post_ts: 5678 };
    save_rate_state(&home, &s2).unwrap();
    assert_eq!(load_rate_state(&home), s2);
    let raw = std::fs::read_to_string(home.join("bin/.rate-state.json")).unwrap();
    assert!(!raw.contains("cookie") && !raw.contains("pkey"));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn min_interval_env_clamped_to_at_least_2s() {
    assert_eq!(write_interval_secs(Some("0")), 2);
    assert_eq!(write_interval_secs(Some("15")), 15);
    assert_eq!(write_interval_secs(None), 8);
}
