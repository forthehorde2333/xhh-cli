mod common;
use common::spawn_mock;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn tmp_home(tag: &str) -> common::TempHome {
    let th = common::TempHome::new(&format!("mcp-{}", tag));
    std::fs::create_dir_all(th.path.join("bin")).unwrap();
    std::fs::write(th.path.join("bin/cookies.json"), r#"{"cookie":"user_pkey=PK_MCP_SECRET","pkey":"PK_MCP_SECRET"}"#).unwrap();
    th
}

pub struct ChildGuard(std::process::Child);

impl std::ops::Deref for ChildGuard {
    type Target = std::process::Child;
    fn deref(&self) -> &std::process::Child { &self.0 }
}
impl std::ops::DerefMut for ChildGuard {
    fn deref_mut(&mut self) -> &mut std::process::Child { &mut self.0 }
}
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_mcp(home: &PathBuf, base_url: &str, extra_args: &[&str]) -> (ChildGuard, std::process::ChildStdin, BufReader<std::process::ChildStdout>) {
    let mut args = vec!["mcp"];
    args.extend_from_slice(extra_args);
    let mut child = Command::new(env!("CARGO_BIN_EXE_xhh-cli"))
        .env("XHH_HOME", home).env("XHH_API_BASE_URL", base_url)
        .args(&args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    (ChildGuard(child), stdin, stdout)
}
fn send_line(stdin: &mut std::process::ChildStdin, line: &str) {
    stdin.write_all(line.as_bytes()).unwrap(); stdin.write_all(b"\n").unwrap(); stdin.flush().unwrap();
}
fn read_json_line(reader: &mut BufReader<std::process::ChildStdout>) -> Value {
    let mut s = String::new();
    let n = reader.read_line(&mut s).unwrap();
    assert!(n > 0, "EOF on MCP stdout unexpectedly");
    serde_json::from_str(&s).unwrap_or_else(|e| panic!("invalid JSON line {}: {}", s, e))
}

#[test]
fn mcp_handshake_notifications_errors_and_whitelist() {
    let h = tmp_home("proto");
    let (mut child, mut stdin, mut out) = spawn_mcp(&h, "http://127.0.0.1:9", &[]);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#);
    let r1 = read_json_line(&mut out);
    assert_eq!(r1["result"]["serverInfo"]["name"], "xhh-cli");
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    send_line(&mut stdin, "");
    send_line(&mut stdin, "not json at all");
    let err_line = read_json_line(&mut out);
    assert_eq!(err_line["error"]["code"], -32700);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#);
    assert_eq!(read_json_line(&mut out)["id"], 2);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":3,"method":"foo/bar"}"#);
    assert_eq!(read_json_line(&mut out)["error"]["code"], -32601);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#);
    let tl = read_json_line(&mut out);
    let names: Vec<String> = tl["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names.len(), 8);
    for wname in ["comment", "like", "post_markdown"] { assert!(!names.contains(&wname.to_string())); }
    drop(stdin);
    let st = child.wait().unwrap();
    assert_eq!(st.code(), Some(0));
}

#[test]
fn mcp_allow_write_is_noop_compat_and_exposes_only_8_readonly_tools() {
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{}}"#.to_string()));
    let h = tmp_home("write");
    let (mut child, mut stdin, mut out) = spawn_mcp(&h, &srv.base_url, &["--allow-write"]);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let tl = read_json_line(&mut out);
    let tools = tl["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 8, "allow-write must not add write tools: {}", tools.len());
    let names: Vec<String> = tools.iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    for ro in xhh_cli::mcp::READ_TOOLS {
        assert!(names.contains(&ro.to_string()), "missing read tool {}", ro);
    }
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"like","arguments":{"link_id":"1","yes":true}}}"#);
    let r = read_json_line(&mut out);
    assert_eq!(r["error"]["code"], -32601, "write tool must be unknown: {}", r);
    assert_eq!(srv.call_count(), 0, "MCP must never hit network for write tools");
    drop(stdin); child.wait().unwrap();
}

#[test]
fn mcp_tools_call_results_and_circuit_breaker() {
    use xhh_cli::mcp::{McpOptions, McpServer};
    use xhh_cli::client::Client;
    let srv = spawn_mock(|idx, req| {
        if req.path.contains("search") && idx >= 1 {
            return (200, vec![], r#"{"status":"show_captcha"}"#.to_string());
        }
        (200, vec![], r#"{"status":"ok","result":{"items":[{"type":"link","info":{"linkid":7,"title":"命中"}}],"total":1}}"#.to_string())
    });
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let c = Client::with_cookie_and_base_url(None, &srv.base_url);
        let mut s = McpServer::new(c, McpOptions::default());
        let search_req = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"q":"艾尔登"}}});
        let r1 = s.handle_rpc(search_req.clone()).await.unwrap();
        assert_eq!(r1["result"]["isError"], false);
        assert_eq!(srv.call_count(), 1);

        // 触发 captcha 的第 2 次请求
        let r2 = s.handle_rpc(search_req.clone()).await.unwrap();
        assert_eq!(r2["result"]["isError"], true);
        assert_eq!(srv.call_count(), 2);

        // 第 3 次应熔断，不发网络
        let r3 = s.handle_rpc(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read","arguments":{"link_id":"123"}}})).await.unwrap();
        assert_eq!(r3["result"]["isError"], true);
        assert!(r3["result"]["content"][0]["text"].as_str().unwrap().contains("冷却"));
        assert_eq!(srv.call_count(), 2, "circuit must prevent network calls");

        // md_render 与 login_status 在熔断期仍可用
        let r4 = s.handle_rpc(json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"md_render","arguments":{"markdown":"# Hi"}}})).await.unwrap();
        assert_eq!(r4["result"]["isError"], false);
        assert!(r4["result"]["content"][0]["text"].as_str().unwrap().contains("<h1>"));
        let r5 = s.handle_rpc(json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"login_status","arguments":{}}})).await.unwrap();
        assert_eq!(r5["result"]["isError"], false);
        assert!(!r5["result"]["content"][0]["text"].as_str().unwrap().contains("PK_MCP_SECRET"));

        // 未知工具 -32601
        let ru = s.handle_rpc(json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"nonexistent_tool"}})).await.unwrap();
        assert_eq!(ru["error"]["code"], -32601);
        // 参数错误 isError:true
        let rp = s.handle_rpc(json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"read","arguments":{"link_id":"abc"}}})).await.unwrap();
        // 在熔断期会优先触发熔断错误也是 isError:true；直接测熔断前已过的情况无需额外断言
        assert_eq!(rp["result"]["isError"], true);
        assert_eq!(srv.call_count(), 2);
    });

    // login_status 子进程级绝不泄露 cookie 字符串
    let h = tmp_home("sub_status");
    let (mut child, mut stdin, mut out) = spawn_mcp(&h, &srv.base_url, &[]);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"login_status","arguments":{}}}"#);
    let r = read_json_line(&mut out);
    assert!(!r["result"]["content"][0]["text"].as_str().unwrap().contains("PK_MCP_SECRET"));
    drop(stdin); child.wait().unwrap();
}
#[test]
fn circuit_cooldown_secs_thresholds() {
    assert_eq!(xhh_cli::mcp::cooldown_secs(1), 180);
    assert_eq!(xhh_cli::mcp::cooldown_secs(2), 600);
    assert_eq!(xhh_cli::mcp::cooldown_secs(3), 600);
    assert!(xhh_cli::mcp::is_risk_code(5) && xhh_cli::mcp::is_risk_code(6) && !xhh_cli::mcp::is_risk_code(1));
}

#[test]
fn search_with_comments_show_captcha_trips_circuit() {
    use xhh_cli::client::Client;
    use xhh_cli::mcp::{McpOptions, McpServer};
    use serde_json::json;
    let srv = spawn_mock(|idx, req| {
        if req.path.contains("general/search") {
            return (200, vec![], r#"{"status":"ok","result":{"items":[{"type":"link","info":{"linkid":7,"title":"命中"}}],"total":1}}"#.to_string());
        }
        if idx == 1 {
            return (200, vec![], r#"{"status":"show_captcha"}"#.to_string());
        }
        (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":7},"comments":[],"total_floor_num":0,"total_page":1}}"#.to_string())
    });
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let c = Client::with_cookie_and_base_url(None, &srv.base_url);
        let mut s = McpServer::new(c, McpOptions::default());
        let req = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"q":"艾尔登","with_comments":true}}});
        let r1 = s.handle_rpc(req).await.unwrap();
        assert_eq!(r1["result"]["isError"], true, "{}", r1);
        let txt = r1["result"]["content"][0]["text"].as_str().unwrap();
        let pv: serde_json::Value = serde_json::from_str(txt).expect("partial response must be valid JSON");
        assert_eq!(pv["partial"], true, "expected partial:true in {}", pv);
        let calls_after = srv.call_count();
        let r2 = s.handle_rpc(json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search","arguments":{"q":"艾尔登"}}})).await.unwrap();
        assert_eq!(r2["result"]["isError"], true, "{}", r2);
        assert!(r2["result"]["content"][0]["text"].as_str().unwrap().contains("冷却"), "{}", r2);
        assert_eq!(srv.call_count(), calls_after, "circuit must stop network calls");
    });
}

#[test]
fn mcp_protocol_handshake_and_errors() {
    let h = tmp_home("proto2");
    let (mut child, mut stdin, mut out) = spawn_mcp(&h, "http://127.0.0.1:9", &[]);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#);
    let r = read_json_line(&mut out);
    assert_eq!(r["id"], Value::Null, "id null must be echoed: {}", r);
    send_line(&mut stdin, "123");
    let r2 = read_json_line(&mut out);
    assert_eq!(r2["error"]["code"], -32600, "{}", r2);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":5}"#);
    let r3 = read_json_line(&mut out);
    assert_eq!(r3["error"]["code"], -32600, "{}", r3);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":0,"method":"ping"}"#);
    let r4 = read_json_line(&mut out);
    assert_eq!(r4["id"], 0, "{}", r4);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#);
    let r5 = read_json_line(&mut out);
    assert_eq!(r5["id"], 9, "notification must not produce a response: {}", r5);
    drop(stdin); child.wait().unwrap();
}

#[test]
fn mcp_local_param_validation_makes_zero_network_requests() {
    use xhh_cli::client::Client;
    use xhh_cli::mcp::{McpOptions, McpServer};
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{}}"#.to_string()));
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let c = Client::with_cookie_and_base_url(None, &srv.base_url);
        let mut s = McpServer::new(c, McpOptions::default());
        for (name, args) in [
            ("search", json!({"q":"x","search_type":"game","with_comments":true})),
            ("search", json!({"q":"x","search_type":"bogus"})),
            ("review", json!({"appid":""})),
            ("game_detail", json!({"appid":"abc"})),
        ] {
            let r = s.handle_rpc(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}})).await.unwrap();
            assert_eq!(r["result"]["isError"], true, "{} {} must fail locally: {}", name, args, r);
        }
        assert_eq!(srv.call_count(), 0, "all four must be rejected before network");
    });
}

#[test]
fn mcp_refreshes_client_cookie_from_disk_between_calls() {
    let srv = spawn_mock(|_, _| (200, vec![], r#"{"status":"ok","result":{"link":{"linkid":7,"title":"T","text":"正文"},"comments":[],"total_floor_num":0,"total_page":1}}"#.to_string()));
    let h = tmp_home("refresh");
    // 清空 cookies.json 模拟启动时未登录
    std::fs::write(h.join("bin/cookies.json"), r#"{"cookie":"x_old=1","pkey":""}"#).unwrap();
    let (mut child, mut stdin, mut out) = spawn_mcp(&h, &srv.base_url, &[]);
    std::fs::write(h.join("bin/cookies.json"), r#"{"cookie":"user_pkey=PK_RUNTIME_NEW","pkey":"PK_RUNTIME_NEW"}"#).unwrap();
    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"read","arguments":{"link_id":"7"}}}"#);
    let r = read_json_line(&mut out);
    assert_eq!(r["result"]["isError"], false, "{}", r);
    let reqs = srv.requests.lock().unwrap();
    assert!(reqs.iter().any(|r| r.header("Cookie").map(|c| c.contains("PK_RUNTIME_NEW")).unwrap_or(false)), "cookie not refreshed from disk: {:?}", reqs.iter().map(|r| r.header("Cookie")).collect::<Vec<_>>());
    drop(stdin); child.wait().unwrap();
}
