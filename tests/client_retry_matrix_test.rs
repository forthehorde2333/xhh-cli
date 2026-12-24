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
    // 接受连接后立即关闭：服务端不可用（非超时），不应重试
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
