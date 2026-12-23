#![allow(dead_code)]
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Clone)]
pub struct RecordedRequest {
    pub raw: String,
    pub path: String,
    pub query: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub body_bytes: Vec<u8>,
}

impl RecordedRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    pub fn query_param(&self, name: &str) -> Option<String> {
        self.query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
    }
    pub fn form_param(&self, name: &str) -> Option<String> {
        self.body.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
    }
}

pub struct MockServer {
    pub base_url: String,
    pub requests: Arc<Mutex<Vec<RecordedRequest>>>,
    pub handle: Option<JoinHandle<()>>,
}

impl MockServer {
    pub fn call_count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

pub fn spawn_mock<F>(handler: F) -> MockServer
where
    F: Fn(usize, &RecordedRequest) -> (u16, Vec<(String, String)>, String) + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let reqs_clone = Arc::clone(&requests);
    let handle = std::thread::spawn(move || {
        for (_idx, stream) in listener.incoming().enumerate() {
            let Ok(mut s) = stream else { break };
            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            let header_end;
            loop {
                match s.read(&mut tmp) {
                    Ok(0) => return,
                    Ok(n) => {
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
                            header_end = pos + 4;
                            break;
                        }
                    }
                    Err(_) => return,
                }
            }
            let header_text = String::from_utf8_lossy(&buf[..header_end]).to_string();
            let mut lines = header_text.split("\r\n");
            let first = lines.next().unwrap_or("");
            let mut parts = first.split_whitespace();
            let _method = parts.next().unwrap_or("");
            let target = parts.next().unwrap_or("");
            let mut headers = Vec::new();
            let mut content_len = 0usize;
            for hl in lines {
                if hl.is_empty() { break; }
                if let Some((k, v)) = hl.split_once(':') {
                    if k.eq_ignore_ascii_case("content-length") {
                        content_len = v.trim().parse().unwrap_or(0);
                    }
                    headers.push((k.to_string(), v.trim().to_string()));
                }
            }
            while buf.len() < header_end + content_len {
                match s.read(&mut tmp) {
                    Ok(0) => break,
                    Ok(n) => buf.extend_from_slice(&tmp[..n]),
                    Err(_) => break,
                }
            }
            let body_bytes = &buf[header_end..(header_end + content_len).min(buf.len())];
            let body = String::from_utf8_lossy(body_bytes).to_string();
            let (path, query) = match target.split_once('?') {
                Some((p, q)) => (p.to_string(), q.to_string()),
                None => (target.to_string(), String::new()),
            };
            let req = RecordedRequest { raw: String::from_utf8_lossy(&buf).to_string(), path, query, headers, body, body_bytes: body_bytes.to_vec() };
            let (resp_idx, rec_for_cb) = {
                let mut guard = reqs_clone.lock().unwrap();
                guard.push(req);
                (guard.len() - 1, guard[guard.len() - 1].clone())
            };
            let (code, extra_headers, body_resp) = handler(resp_idx, &rec_for_cb);
            let reason = match code { 200 => "OK", 400 => "Bad Request", 500 => "Internal Server Error", _ => "OK" };
            let mut resp = format!("HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n", code, reason, body_resp.as_bytes().len());
            for (k, v) in extra_headers {
                resp.push_str(&format!("{}: {}\r\n", k, v));
            }
            resp.push_str("\r\n");
            resp.push_str(&body_resp);
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
        }
    });
    MockServer { base_url: format!("http://127.0.0.1:{}", addr.port()), requests, handle: Some(handle) }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}
