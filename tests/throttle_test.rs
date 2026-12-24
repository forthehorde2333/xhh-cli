mod common;
use common::spawn_mock;
use xhh_cli::client::{Client, ClientError};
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
fn check_write_cooldown_property_window_and_roundtrip() {
    let ks = [1i64, 8, 60, 86400, 86401];
    for ep in WRITE_COOLDOWN_ENDPOINTS {
        for now in [1000i64, 1000 + 86399] {
            for k in ks {
                let deadline = now + k;
                let st = if ep == "/bbs/app/api/link/post" {
                    RateState { next_write_ts: 0, next_write_post_ts: deadline }
                } else {
                    RateState { next_write_ts: deadline, next_write_post_ts: 0 }
                };
                let got = check_write_cooldown(&st, ep, now);
                if k <= 86400 {
                    assert_eq!(got, Err(k), "ep={} now={} k={}", ep, now, k);
                } else {
                    assert_eq!(got, Ok(()), "ep={} now={} k={} should be tolerated", ep, now, k);
                }
            }
        }
        assert_eq!(check_write_cooldown(&RateState::default(), ep, 1000), Ok(()));
    }
    assert_eq!(check_write_cooldown(&RateState { next_write_ts: 99999, next_write_post_ts: 99999 }, "/account/login_code/", 1000), Ok(()));
    let mut st = RateState::default();
    record_write_sent_to(&mut st, "/bbs/app/link/favour", 1000, 8);
    assert_eq!(check_write_cooldown(&st, "/bbs/app/link/favour", 1000), Err(8));
    assert_eq!(check_write_cooldown(&st, "/bbs/app/api/link/post", 1000), Ok(()));
    let mut st2 = RateState::default();
    record_write_sent_to(&mut st2, "/bbs/app/api/link/post", 1000, 60);
    assert_eq!(check_write_cooldown(&st2, "/bbs/app/api/link/post", 1000), Err(60));
    assert_eq!(check_write_cooldown(&st2, "/bbs/app/link/favour", 1000), Ok(()));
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

#[tokio::test]
async fn http_429_and_freq_text_and_500_no_retry_503_retry_and_500_captcha() {
    for body in [r#"{"msg":"too many"}"#.to_string(), "Too Many Requests".to_string()] {
        let b = body.clone();
        let srv = spawn_mock(move |_, _| (429, vec![], b.clone()));
        let c = Client::with_cookie_and_base_url(None, &srv.base_url);
        let r = c.request_raw("GET", "/t", &[], None).await;
        assert!(matches!(r, Err(ClientError::RateLimited(_))), "429 not RateLimited: {:?}", r);
        assert_eq!(srv.call_count(), 1, "429 GET must not retry");
    }
    // 200 JSON 含频控文案
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"error","msg":"操作过于频繁，请稍后再试"}"#.to_string()));
    let c = Client::with_cookie_and_base_url(None, &srv.base_url);
    assert!(matches!(c.request_raw("GET", "/t", &[], None).await, Err(ClientError::RateLimited(_))));
    // 500 普通错误不重试
    let srv = spawn_mock(|_, _| (500, vec![], r#"{"status":"error","msg":"boom"}"#.to_string()));
    let c = Client::with_cookie_and_base_url(None, &srv.base_url);
    assert!(c.request_raw("GET", "/t", &[], None).await.is_err());
    assert_eq!(srv.call_count(), 1, "500 normal error must not retry");
    // 503 重试 1 次
    let srv = spawn_mock(|_, _| (503, vec![], r#"{"status":"error","msg":"busy"}"#.to_string()));
    let c = Client::with_cookie_and_base_url(None, &srv.base_url);
    assert!(c.request_raw("GET", "/t", &[], None).await.is_err());
    assert_eq!(srv.call_count(), 2, "503 GET must retry once");
    // 500 show_captcha 退出码 5 不重试
    let srv = spawn_mock(|_, _| (500, vec![], r#"{"status":"show_captcha"}"#.to_string()));
    let c = Client::with_cookie_and_base_url(None, &srv.base_url);
    let r = c.request_raw("GET", "/t", &[], None).await;
    assert!(matches!(r, Err(ClientError::CaptchaRequired(_))));
    assert_eq!(srv.call_count(), 1);
}
