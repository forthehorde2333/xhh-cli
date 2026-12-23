use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

#[test]
fn cdp_collect_survives_slow_partial_frame_and_checks_cookies_immediately() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let ws_url = format!("ws://{}/devtools/browser/test", addr);

    let handle = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut ws = tungstenite::accept(stream).unwrap();
        loop {
            let msg = match ws.read() {
                Ok(m) => m,
                Err(_) => break,
            };
            let txt = match msg.into_text() { Ok(t) => t.to_string(), Err(_) => continue };
            let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
            let id = v["id"].as_u64().unwrap_or(0);
            let method = v["method"].as_str().unwrap_or("");
            match method {
                "Target.createTarget" => {
                    let r = format!(r#"{{"id":{},"result":{{"targetId":"T1"}}}}"#, id);
                    ws.send(tungstenite::Message::Text(r.into())).unwrap();
                }
                "Target.attachToTarget" => {
                    let r = format!(r#"{{"id":{},"result":{{"sessionId":"S1"}}}}"#, id);
                    ws.send(tungstenite::Message::Text(r.into())).unwrap();
                }
                "Page.navigate" => {
                    // 把原始响应字节分两段发送，中间间隔 350ms（超过旧的 300ms socket 超时）
                    let payload = format!(r#"{{"id":{},"result":{{"frameId":"F1"}}}}"#, id);
                    let mut full = Vec::new();
                    let b = payload.as_bytes();
                    full.push(0x81);
                    if b.len() < 126 { full.push(b.len() as u8); } else { full.push(126); full.extend_from_slice(&(b.len() as u16).to_be_bytes()); }
                    full.extend_from_slice(b);
                    let tcp: &mut TcpStream = ws.get_mut();
                    tcp.write_all(&full[..3]).unwrap();
                    tcp.flush().unwrap();
                    std::thread::sleep(Duration::from_millis(350));
                    tcp.write_all(&full[3..]).unwrap();
                    tcp.flush().unwrap();
                }
                "Network.getAllCookies" => {
                    let r = format!(r#"{{"id":{},"result":{{"cookies":[{{"name":"x_xhh_tokenid","value":"TOK_CDP_TEST","domain":".xiaoheihe.cn"}}]}}}}"#, id);
                    ws.send(tungstenite::Message::Text(r.into())).unwrap();
                    // 第 1 次拿到 cookie 后直接关闭本测试服务端
                    break;
                }
                _ => {
                    let r = format!(r#"{{"id":{},"result":{{}}}}"#, id);
                    ws.send(tungstenite::Message::Text(r.into())).unwrap();
                }
            }
        }
    });

    let start = Instant::now();
    let jar = xhh_cli::auth::run_cdp_collect(&ws_url, "https://www.xiaoheihe.cn/app/bbs/home", 5, Duration::from_millis(800));
    let elapsed = start.elapsed();
    let _ = handle.join();
    let jar = jar.expect("run_cdp_collect should succeed on 350ms split frame");
    assert_eq!(jar.get("x_xhh_tokenid"), Some("TOK_CDP_TEST"));
    assert!(elapsed < Duration::from_millis(800), "did not check cookies before sleeping: {:?}", elapsed);
}

