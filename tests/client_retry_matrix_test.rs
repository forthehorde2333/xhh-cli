mod common;
use common::spawn_mock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use xhh_cli::client::{envelope_result, Client, ClientError};

fn msg_json(msg: &str) -> String {
    serde_json::json!({"status":"error","msg": msg}).to_string()
}

#[tokio::test]
async fn get_503_retries_once_and_succeeds() {
    let srv = spawn_mock(|idx, _| {
        if idx == 0 {
            (503, vec![], r#"{"status":"error","msg":"busy"}"#.to_string())
        } else {
            (200, vec![], r#"{"status":"ok","result":{"ok":1}}"#.to_string())
        }
    });
    let c = Client::with_cookie_and_base_url(None, &srv.base_url);
    let start = Instant::now();
    let (v, _) = c.request_raw("GET", "/t", &[], None).await.expect("retry should succeed");
    assert_eq!(v["status"], "ok");
    assert_eq!(srv.call_count(), 2, "503 GET must retry exactly once");
    assert!(start.elapsed() >= Duration::from_millis(750), "retry must wait backoff before resend, took {:?}", start.elapsed());
}

#[tokio::test]
async fn get_connection_error_does_not_retry() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits2 = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(s) = stream else { break };
            hits2.fetch_add(1, Ordering::SeqCst);
            drop(s);
        }
    });
    let c = Client::with_cookie_and_base_url(None, &format!("http://127.0.0.1:{}", port));
    let r = c.request_raw("GET", "/t", &[], None).await;
    assert!(matches!(r, Err(ClientError::Network(_))), "expected Network error, got {:?}", r);
    assert_eq!(hits.load(Ordering::SeqCst), 1, "non-timeout network error must not retry");
}

#[tokio::test]
async fn freq_text_matrix() {
    let phrases = ["操作过于频繁", "请求太频繁", "访问过于频繁"];
    for p in phrases {
        let body = msg_json(p);
        let b = body.clone();
        let srv = spawn_mock(move |_, _| (200, vec![], b.clone()));
        let c = Client::with_cookie_and_base_url(None, &srv.base_url);
        let r = c.request_raw("GET", "/t", &[], None).await;
        assert!(matches!(r, Err(ClientError::RateLimited(_))), "request_raw {} must be RateLimited: {:?}", p, r);
        let env: serde_json::Value = serde_json::from_str(&body).unwrap();
        let r2 = envelope_result(env);
        assert!(matches!(r2, Err(ClientError::RateLimited(_))), "envelope_result {} must be RateLimited: {:?}", p, r2);
    }
}

const STATUSES: [u16; 11] = [200, 201, 400, 401, 403, 404, 429, 500, 502, 503, 504];

#[tokio::test]
async fn get_status_body_matrix_asserts_requests_and_variants() {
    for status in STATUSES {
        for body_kind in ["json", "captcha", "freq", "nonjson"] {
            let body = match body_kind {
                "json" => r#"{"status":"ok","result":{"x":1}}"#.to_string(),
                "captcha" => r#"{"status":"show_captcha","msg":"captcha"}"#.to_string(),
                "freq" => r#"{"status":"error","msg":"操作过于频繁，请稍后再试"}"#.to_string(),
                _ => "<html>bad gateway</html>".to_string(),
            };
            let b = body.clone();
            let srv = spawn_mock(move |_, _| (status, vec![], b.clone()));
            let c = Client::with_cookie_and_base_url(None, &srv.base_url);
            let r = c.request_raw("GET", "/matrix", &[], None).await;
            let calls = srv.call_count();
            match body_kind {
                "captcha" => {
                    assert!(matches!(r, Err(ClientError::CaptchaRequired(_))), "status={} captcha => {:?}", status, r);
                    assert_eq!(calls, 1, "captcha never retries (status={})", status);
                }
                "freq" => {
                    assert!(matches!(r, Err(ClientError::RateLimited(_))), "status={} freq => {:?}", status, r);
                    assert_eq!(calls, 1, "freq never retries (status={})", status);
                }
                _ if status == 429 => {
                    assert!(matches!(r, Err(ClientError::RateLimited(_))), "429 must be RateLimited: {:?}", r);
                    assert_eq!(calls, 1, "429 must not retry");
                }
                _ if (502..=504).contains(&status) => {
                    assert!(r.is_err());
                    assert_eq!(calls, 2, "502/503/504 GET must retry once regardless of body kind, got {}", calls);
                }
                "json" if (200..=299).contains(&status) => {
                    assert!(r.is_ok(), "status={} json must be Ok: {:?}", status, r);
                    assert_eq!(calls, 1);
                }
                _ => {
                    assert!(r.is_err(), "status={} body={} must Err", status, body_kind);
                    assert_eq!(calls, 1, "status={} body={} must not retry, got calls={}", status, body_kind, calls);
                }
            }
        }
    }
}

#[tokio::test]
async fn post_write_never_retries_on_5xx_or_connection_error() {
    for status in [200u16, 400, 429, 500, 503, 504] {
        let srv = spawn_mock(move |_, _| (status, vec![], r#"{"status":"ok","result":{}}"#.to_string()));
        let c = Client::with_cookie_and_base_url(None, &srv.base_url);
        let form = [("text".to_string(), "hi".to_string())];
        let _ = c.request_raw("POST", "/bbs/app/link/favour", &[], Some(&form)).await;
        assert_eq!(srv.call_count(), 1, "POST status={} must never retry", status);
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits2 = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(s) = stream else { break };
            hits2.fetch_add(1, Ordering::SeqCst);
            drop(s);
        }
    });
    let c = Client::with_cookie_and_base_url(None, &format!("http://127.0.0.1:{}", port));
    let form = [("text".to_string(), "hi".to_string())];
    let r = c.request_raw("POST", "/bbs/app/link/favour", &[], Some(&form)).await;
    assert!(matches!(r, Err(ClientError::Network(_))));
    assert_eq!(hits.load(Ordering::SeqCst), 1, "POST network error must never retry");
}

#[test]
fn high_risk_read_throttle_interval_is_at_least_1000ms() {
    use xhh_cli::throttle::min_interval_for_endpoint;
    assert!(min_interval_for_endpoint("/bbs/app/link/tree") >= 1000);
    assert!(min_interval_for_endpoint("/bbs/app/api/general/search/v1") >= 1000);
}

#[test]
fn urlencode_and_form_encode_match_expected_bytes() {
    use xhh_cli::client::{form_encode, make_nonce, urlencode};
    assert_eq!(urlencode("a b+中~/"), "a%20b%2B%E4%B8%AD~%2F");
    assert_eq!(form_encode(&[("k".to_string(), "a b+中~/".to_string())]), "k=a+b%2B%E4%B8%AD~%2F");
    let n = make_nonce(123);
    assert_eq!(n.len(), 32);
    assert!(n.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()));
}

#[tokio::test]
async fn timeout_retry_rebuilds_signed_url_with_fresh_time() {
    // 仅验证签名 URL 构造器：相同 endpoint 在不同 ts 下 _time 不同且 hkey 随 ts 变化
    let c = Client::with_cookie_and_base_url(None, "http://127.0.0.1:1");
    let u1 = c.build_signed_url("/bbs/app/api/general/search/v1", &[], &None, 1000, "NONCE1");
    let u2 = c.build_signed_url("/bbs/app/api/general/search/v1", &[], &None, 1035, "NONCE2");
    assert!(u1.contains("_time=1000"), "{}", u1);
    assert!(u2.contains("_time=1035"), "{}", u2);
    assert_ne!(u1, u2);
}
