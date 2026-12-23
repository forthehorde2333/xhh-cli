use xiaoheihe_search::auth::{filter_xhh_cookies, http_get_json_loopback, merge_risk_token_preserving_login, run_cdp_collect};
use xiaoheihe_search::cookie::CookieJar;

#[test]
fn http_get_json_loopback_parses_keepalive_response() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut buf = [0u8; 1024];
        let _ = s.read(&mut buf);
        let body = b"{\"webSocketDebuggerUrl\":\"ws://127.0.0.1/devtools/browser/abc\"}";
        let hdr = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n", body.len());
        s.write_all(hdr.as_bytes()).unwrap();
        s.write_all(body).unwrap();
        s.flush().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1500)); // hold connection open like keep-alive
    });
    std::thread::sleep(std::time::Duration::from_millis(30));
    let v = http_get_json_loopback(port, "/json/version").unwrap();
    assert_eq!(v["webSocketDebuggerUrl"], "ws://127.0.0.1/devtools/browser/abc");
}

#[test]
fn filter_xhh_cookies_filters_domain_and_empty_values() {
    let v = serde_json::json!({
        "cookies": [
            {"name":"a","value":"1","domain":".xiaoheihe.cn"},
            {"name":"b","value":"2","domain":"api.xiaoheihe.cn"},
            {"name":"c","value":"","domain":".xiaoheihe.cn"},
            {"name":"d","value":"3","domain":".evilxiaoheihe.cn"},
            {"name":"e","value":"4","domain":"example.com"}
        ]
    });
    let jar = filter_xhh_cookies(&v);
    assert_eq!(jar.get("a"), Some("1"));
    assert_eq!(jar.get("b"), Some("2"));
    assert_eq!(jar.get("c"), None);
    assert_eq!(jar.get("d"), None);
    assert_eq!(jar.get("e"), None);
}

#[test]
fn merge_risk_token_never_overwrites_existing_user_pkey() {
    let mut local = CookieJar::parse("user_pkey=REAL_PK; pkey=REAL_PK");
    let token_jar = CookieJar::parse("x_xhh_tokenid=T2; user_pkey=OTHER");
    merge_risk_token_preserving_login(&mut local, &token_jar);
    assert_eq!(local.get("user_pkey"), Some("REAL_PK"));
    assert_eq!(local.get("pkey"), Some("REAL_PK"));
    assert_eq!(local.get("x_xhh_tokenid"), Some("T2"));
}

#[test]
fn run_cdp_collect_talks_to_mock_cdp_server() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut ws = tungstenite::accept(stream).unwrap();
        let mut cookie_calls = 0;
        loop {
            let msg = match ws.read() {
                Ok(m) => m,
                Err(_) => break,
            };
            let Ok(text) = msg.into_text() else { break };
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            let id = v["id"].as_u64().unwrap();
            let method = v["method"].as_str().unwrap_or("").to_string();
            let result = match method.as_str() {
                "Target.createTarget" => serde_json::json!({"targetId":"t1"}),
                "Target.attachToTarget" => serde_json::json!({"sessionId":"s1"}),
                "Network.getAllCookies" => {
                    cookie_calls += 1;
                    if cookie_calls >= 2 {
                        serde_json::json!({"cookies":[{"name":"x_xhh_tokenid","value":"TOK_CDP","domain":".xiaoheihe.cn"}]})
                    } else {
                        serde_json::json!({"cookies":[]})
                    }
                }
                _ => serde_json::json!({}),
            };
            let reply = serde_json::json!({"id": id, "result": result}).to_string();
            ws.send(tungstenite::Message::Text(reply.into())).unwrap();
            let _ = ws.flush();
        }
    });
    let ws_url = format!("ws://{}/devtools/browser/test", addr);
    let jar = run_cdp_collect(&ws_url, "https://www.xiaoheihe.cn/app/bbs/home", 5, std::time::Duration::from_millis(1)).unwrap();
    assert_eq!(jar.get("x_xhh_tokenid"), Some("TOK_CDP"));
    drop(jar);
    handle.join().unwrap();
}
