use crate::{api, auth, client::Client, games, md_post, post_content, store, write_api as w};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const READ_TOOLS: [&str; 8] = ["search", "comments", "read", "games", "review", "game_detail", "login_status", "md_render"];
pub const WRITE_TOOLS: [&str; 8] = ["comment", "like", "fav", "like_comment", "post_markdown", "upload", "vote", "coin"];

pub struct McpOptions {
    pub allow_write: bool,
}
impl Default for McpOptions {
    fn default() -> Self { Self { allow_write: false } }
}

/// 风控熔断冷却秒数：首次触发 3 分钟，再次触发 10 分钟。
pub fn cooldown_secs(trips: u32) -> u64 {
    if trips >= 2 { 600 } else { 180 }
}

/// 退出码 5（验证码风控）与 6（频率限制）视为风控信号。
pub fn is_risk_code(code: u32) -> bool {
    code == 5 || code == 6
}

pub struct McpServer {
    pub client: Client,
    pub opts: McpOptions,
    pub circuit_until: Option<Instant>,
    pub circuit_trips: u32,
}

fn tool_def(name: &str, desc: &str, props: Value, required: &[&str]) -> Value {
    json!({"name": name, "description": desc, "inputSchema": {"type": "object", "properties": props, "required": required}})
}
fn s_schema() -> Value { json!({"type":"string"}) }
fn u_schema() -> Value { json!({"type":"integer","minimum":0}) }

impl McpServer {
    pub fn new(client: Client, opts: McpOptions) -> Self {
        Self { client, opts, circuit_until: None, circuit_trips: 0 }
    }

    pub fn circuit_remaining_secs(&self) -> u64 {
        match self.circuit_until {
            Some(until) => until.saturating_duration_since(Instant::now()).as_secs(),
            None => 0,
        }
    }

    fn trip_circuit(&mut self) {
        self.circuit_trips += 1;
        let secs = cooldown_secs(self.circuit_trips);
        self.circuit_until = Some(Instant::now() + Duration::from_secs(secs));
    }

    pub fn list_tools(&self) -> Value {
        let mut tools = vec![
            tool_def("search", "搜索小黑盒帖子/游戏/用户", json!({"q": s_schema(), "search_type": {"type":"string","enum":["link","game","user","general"]}, "limit": u_schema(), "offset": u_schema(), "with_comments": {"type":"boolean"}}), &["q"]),
            tool_def("comments", "读取帖子评论树", json!({"link_id": s_schema(), "page": u_schema(), "limit": u_schema(), "sort": s_schema()}), &["link_id"]),
            tool_def("read", "读取帖子正文与图片/视频", json!({"link_id": s_schema()}), &["link_id"]),
            tool_def("games", "读取当前登录账号游戏库", json!({"offset": u_schema(), "limit": u_schema()}), &[]),
            tool_def("review", "读取指定游戏评测", json!({"appid": s_schema(), "offset": u_schema(), "limit": u_schema()}), &["appid"]),
            tool_def("game_detail", "查询游戏详情", json!({"appid": s_schema()}), &["appid"]),
            tool_def("login_status", "查询本地登录状态（不含 cookie）", json!({}), &[]),
            tool_def("md_render", "本地 Markdown 转 HTML 预览（纯本地零网络）", json!({"markdown": s_schema()}), &["markdown"]),
        ];
        if self.opts.allow_write {
            tools.extend(vec![
                tool_def("comment", "评论预览（仅 dry-run 预览，MCP 内不实发）", json!({"link_id": s_schema(), "text": s_schema(), "reply": s_schema(), "root": s_schema()}), &["link_id", "text"]),
                tool_def("like", "点赞预览（仅 dry-run 预览）", json!({"link_id": s_schema(), "undo": {"type":"boolean"}}), &["link_id"]),
                tool_def("fav", "收藏预览（仅 dry-run 预览）", json!({"link_id": s_schema(), "undo": {"type":"boolean"}}), &["link_id"]),
                tool_def("like_comment", "点赞评论预览（仅 dry-run 预览）", json!({"comment_id": s_schema(), "link_id": s_schema()}), &["comment_id"]),
                tool_def("post_markdown", "Markdown 发帖预览（仅 dry-run 预览）", json!({"title": s_schema(), "markdown": s_schema(), "topics": {"type":"array","items":{"type":"string"}}}), &["title", "markdown"]),
                tool_def("upload", "图片上传预览（仅 dry-run 预览）", json!({"paths": {"type":"array","items":{"type":"string"}}}), &["paths"]),
                tool_def("vote", "投票预览（仅 dry-run 预览）", json!({"link_id": s_schema(), "options": s_schema()}), &["link_id", "options"]),
                tool_def("coin", "投币预览（仅 dry-run 预览）", json!({"link_id": s_schema(), "undo": {"type":"boolean"}}), &["link_id"]),
            ]);
        }
        json!({"tools": tools})
    }

    pub async fn handle_rpc(&mut self, msg: Value) -> Option<Value> {
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        if method.starts_with("notifications/") { return None; }
        let id = match msg.get("id") {
            Some(v) if !v.is_null() => v.clone(),
            _ => return None,
        };
        let respond_result = |val: Value| Some(json!({"jsonrpc": "2.0", "id": id, "result": val}));
        match method {
            "initialize" => {
                let pv = msg.get("params").and_then(|p| p.get("protocolVersion")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("2024-11-05");
                respond_result(json!({"protocolVersion": pv, "capabilities": {"tools": {}}, "serverInfo": {"name": "xhh-cli", "version": env!("CARGO_PKG_VERSION")}}))
            }
            "ping" => respond_result(json!({})),
            "tools/list" => respond_result(self.list_tools()),
            "tools/call" => {
                let params = msg.get("params").cloned().unwrap_or(Value::Null);
                let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let allowed = READ_TOOLS.contains(&name) || (self.opts.allow_write && WRITE_TOOLS.contains(&name));
                if !allowed {
                    return Some(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":format!("未知工具: {}", name)}}));
                }
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let text_res = self.call_tool(name, &args).await;
                match text_res {
                    Ok((val, is_err)) => respond_result(json!({"content":[{"type":"text","text":val}],"isError": is_err})),
                    Err(err_msg) => respond_result(json!({"content":[{"type":"text","text":err_msg}],"isError": true})),
                }
            }
            _ => Some(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":format!("Method not found: {}", method)}})),
        }
    }

    fn err_client(&mut self, e: crate::client::ClientError) -> Result<(String, bool), String> {
        let code = e.exit_code();
        let msg = e.to_string();
        if is_risk_code(code) {
            self.trip_circuit();
            let rem = self.circuit_remaining_secs();
            return Ok((format!("触发风控/频率限制（退出码 {}）：{}。已进入 MCP 熔断冷却 {} 秒，请人工执行 xhh-cli login token 或手动过滑块处理，切勿重试。", code, msg, rem), true));
        }
        Ok((format!("业务/网络错误：{}", msg), true))
    }

    async fn call_tool(&mut self, name: &str, a: &Value) -> Result<(String, bool), String> {
        // 熔断检查（纯本地工具除外）
        if name != "md_render" && name != "login_status" {
            let rem = self.circuit_remaining_secs();
            if rem > 0 {
                return Ok((format!("风控冷却中，剩余约 {} 秒，请稍后或人工处理，切勿重试", rem), true));
            }
        }
        let s_arg = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("");
        let u_arg = |k: &str, def: u32| a.get(k).and_then(|v| v.as_u64()).unwrap_or(def as u64) as u32;
        match name {
            "md_render" => {
                let md = s_arg("markdown");
                let base = std::env::current_dir().unwrap_or_else(|_| ".".into());
                let r = md_post::render_markdown(md, &base);
                let mut html_preview = r.html.clone();
                for im in &r.local_images {
                    let ph = format!("{}{}__", md_post::LOCAL_IMG_PLACEHOLDER_PREFIX, im.index);
                    html_preview = html_preview.replace(&ph, &format!("preview://local/{}", im.index));
                }
                Ok((json!({"html": html_preview, "images": r.local_images}).to_string(), false))
            }
            "login_status" => {
                let st = auth::login_status_local(&store::xhh_home());
                Ok((serde_json::to_string(&json!({"logged_in": st.logged_in, "has_user_pkey": st.has_user_pkey, "has_x_xhh_tokenid": st.has_x_xhh_tokenid, "heybox_id": st.heybox_id, "nickname": st.nickname})).unwrap_or_default(), false))
            }
            "search" => {
                let q = s_arg("q");
                if q.trim().is_empty() { return Ok(("参数 q 不能为空".into(), true)); }
                let st = if s_arg("search_type").is_empty() { "link" } else { s_arg("search_type") };
                match api::search(&self.client, q, st, u_arg("limit", 20), u_arg("offset", 0), "", "").await {
                    Ok(mut r) => {
                        if a.get("with_comments").and_then(|v| v.as_bool()).unwrap_or(false) {
                            if st != "link" { return Ok(("--with-comments 仅支持 search_type=link".into(), true)); }
                            let top_n = 3usize;
                            for it in r.items.iter_mut().take(3) {
                                if it.linkid <= 0 { continue; }
                                match api::comments(&self.client, &it.linkid.to_string(), 1, top_n as u32, "hot").await {
                                    Ok(cr) => {
                                        it.top_comments = cr.comments.into_iter().take(top_n).collect();
                                    }
                                    Err(e) if is_risk_code(e.exit_code()) => {
                                        it.comments_error = Some(e.to_string());
                                        r.partial = Some(true);
                                        let code = e.exit_code();
                                        self.trip_circuit();
                                        return Ok((serde_json::to_string(&json!({"partial": true, "exit_code": code, "results": r})).unwrap_or_default(), true));
                                    }
                                    Err(e) => {
                                        it.comments_error = Some(e.to_string());
                                    }
                                }
                            }
                        }
                        Ok((serde_json::to_string(&r).unwrap_or_default(), false))
                    }
                    Err(e) => self.err_client(e),
                }
            }
            "comments" => {
                if s_arg("link_id").is_empty() { return Ok(("参数 link_id 不能为空".into(), true)); }
                match api::comments(&self.client, s_arg("link_id"), u_arg("page", 1).max(1), u_arg("limit", 20), if s_arg("sort").is_empty() { "hot" } else { s_arg("sort") }).await {
                    Ok(r) => Ok((serde_json::to_string(&r).unwrap_or_default(), false)),
                    Err(e) => self.err_client(e),
                }
            }
            "read" => {
                let lid = match post_content::extract_link_id(s_arg("link_id")) { Ok(l) => l, Err(e) => return Ok((e, true)) };
                match api::fetch_link_tree_value(&self.client, &lid, 20).await {
                    Ok(res) => {
                        let link = res.get("link").cloned().unwrap_or(Value::Null);
                        if link.is_null() { return Ok(("帖子不存在或已被删除".into(), true)); }
                        Ok((serde_json::to_string(&post_content::parse_post_content(&link, &lid)).unwrap_or_default(), false))
                    }
                    Err(e) => self.err_client(e),
                }
            }
            "games" => match games::owned_games(&self.client, u_arg("offset", 0), u_arg("limit", 20).min(50)).await {
                Ok(g) => Ok((serde_json::to_string(&g).unwrap_or_default(), false)),
                Err(e) => self.err_client(e),
            },
            "review" => match games::game_reviews(&self.client, s_arg("appid"), u_arg("offset", 0), u_arg("limit", 20).min(50)).await {
                Ok(r) => Ok((serde_json::to_string(&r).unwrap_or_default(), false)),
                Err(e) => self.err_client(e),
            },
            "game_detail" => match games::game_detail(&self.client, s_arg("appid")).await {
                Ok(d) => Ok((serde_json::to_string(&d).unwrap_or_default(), false)),
                Err(e) => self.err_client(e),
            },
            // 写工具一律 dry-run 预览，绝不实发
            "comment" => match w::comment_form(s_arg("link_id"), s_arg("text"), if s_arg("reply").is_empty() { "-1" } else { s_arg("reply") }, if s_arg("root").is_empty() { "-1" } else { s_arg("root") }, &[]) {
                Ok(f) => Ok((preview_json("comment", f), false)),
                Err(e) => Ok((e, true)),
            },
            "like" => Ok((preview_json("like", w::favour_form(s_arg("link_id"), 1, !a.get("undo").and_then(|v| v.as_bool()).unwrap_or(false), None)), false)),
            "fav" => Ok((preview_json("fav", w::favour_form(s_arg("link_id"), 2, !a.get("undo").and_then(|v| v.as_bool()).unwrap_or(false), None)), false)),
            "like_comment" => Ok((preview_json("like-comment", w::comment_support_form(s_arg("comment_id"), if s_arg("link_id").is_empty() { None } else { Some(s_arg("link_id")) })), false)),
            "post_markdown" => {
                if let Err(e) = md_post::validate_markdown_image_urls(s_arg("markdown")) { return Ok((e, true)); }
                let base = std::env::current_dir().unwrap_or_else(|_| ".".into());
                let r = md_post::render_markdown(s_arg("markdown"), &base);
                for im in &r.local_images { if let Err(e) = md_post::validate_local_image_for_md(&im.path) { return Ok((e, true)); } }
                if r.plain_text.trim().is_empty() { return Ok(("帖子正文不能为空".into(), true)); }
                let preview_local: Vec<(std::path::PathBuf, String)> = r.local_images.iter().map(|im| (im.path.clone(), format!("preview://local/{}", im.index))).collect();
                let topics: Vec<String> = a.get("topics").and_then(|t| t.as_array()).map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
                match md_post::build_markdown_post_form(s_arg("title"), &r, &preview_local, &[], &[], &topics) {
                    Ok(f) => Ok((preview_json("post", f), false)),
                    Err(e) => Ok((e, true)),
                }
            }
            "upload" => {
                let list: Vec<String> = a.get("paths").and_then(|v| v.as_array()).map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
                Ok((json!({"dry_run": true, "ok": true, "action": "upload", "count": list.len(), "msg": "MCP 写工具仅提供预览，不实际上传图片"}).to_string(), false))
            }
            "vote" => {
                let opts: Vec<String> = s_arg("options").split(",").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                match w::vote_form(s_arg("link_id"), &opts) { Ok(f) => Ok((preview_json("vote", f), false)), Err(e) => Ok((e, true)) }
            }
            "coin" => match w::coin_form(s_arg("link_id"), !a.get("undo").and_then(|v| v.as_bool()).unwrap_or(false)) {
                Ok(f) => Ok((preview_json("coin", f), false)), Err(e) => Ok((e, true))
            },
            _ => Ok((format!("未知工具: {}", name), true)),
        }
    }
}

fn preview_json(action: &str, form: Vec<(String, String)>) -> String {
    json!({"action": action, "dry_run": true, "ok": true, "preview": form, "msg": "MCP 写工具仅预览不执行（传 yes 也会被忽略）"}).to_string()
}

pub async fn run_mcp_server(opts: McpOptions) -> Result<(), String> {
    use std::io::{BufRead, Write};
    let client = Client::with_local_cookie_header(&store::xhh_home());
    let mut server = McpServer::new(client, opts);
    loop {
        // tokio 未启用 io-std，这里用 block_in_place 阻塞读 stdin；依赖 #[tokio::main] 的多线程 runtime（单线程 runtime 调用会 panic）。
        let line = tokio::task::block_in_place(|| {
            let stdin = std::io::stdin();
            let mut l = String::new();
            match stdin.lock().read_line(&mut l) {
                Ok(0) => None,
                Ok(_) => Some(l),
                Err(_) => None,
            }
        });
        let Some(line) = line else { break };
        if line.trim().is_empty() { continue; }
        let out = match serde_json::from_str::<Value>(&line) {
            Ok(v) => server.handle_rpc(v).await,
            Err(e) => Some(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":format!("Parse error: {}", e)}})),
        };
        if let Some(resp) = out {
            let mut out_s = serde_json::to_string(&resp).unwrap_or_default();
            out_s.push('\n');
            let mut so = std::io::stdout().lock();
            so.write_all(out_s.as_bytes()).map_err(|e| e.to_string())?;
            so.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
