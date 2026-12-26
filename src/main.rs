use std::process::ExitCode;

use xhh_cli::api;
use xhh_cli::auth;
use xhh_cli::cli::{parse_args, Command, USAGE};
use xhh_cli::client::Client;
use xhh_cli::output::{human_limit, truncate_note, CommentsResult, SearchResult};
use xhh_cli::store;

fn print_usage() {
    println!("{}", USAGE);
}

fn format_time(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| ts.to_string())
}

fn print_search_human(r: &SearchResult, dir: &std::path::Path) {
    println!("[dir] {}", dir.display());
    println!("命中 {} 条（type={}）", r.total, r.r#type);
    if r.r#type == "game" || r.r#type == "general" {
        for (i, g) in r.games.iter().take(human_limit(r.games.len())).enumerate() {
            println!("[{}] {} | steam_appid={} | {}", i + 1, g.name, g.steam_appid, g.price);
        }
        if let Some(note) = truncate_note(human_limit(r.games.len()), r.games.len(), "results.json") {
            println!("{}", note);
        }
    }
    for (i, u) in r.users.iter().take(human_limit(r.users.len())).enumerate() {
        println!("[{}] {} | userid={} | 粉丝 {}", i + 1, u.username, u.userid, u.follower_count);
    }
    if let Some(note) = truncate_note(human_limit(r.users.len()), r.users.len(), "results.json") {
        println!("{}", note);
    }
    for (i, it) in r.items.iter().take(human_limit(r.items.len())).enumerate() {
        println!(
            "[{}] {} | 作者 {} | 评 {} · 赞 {} · 踩 {} | {}",
            i + 1,
            it.title,
            it.author,
            it.comment_num,
            it.award_num,
            it.down,
            format_time(it.create_at)
        );
    }
    if let Some(note) = truncate_note(human_limit(r.items.len()), r.items.len(), "results.json") {
        println!("{}", note);
    }
}

fn print_comments_human(r: &CommentsResult, dir: &std::path::Path) {
    println!("[dir] {}", dir.display());
    println!("帖子: {} (link_id={}) 共 {} 楼 / {} 页", r.title, r.link_id, r.total_floor_num, r.total_page);
    for e in &r.errors {
        eprintln!("警告: {}", e);
    }
    for (i, c) in r.comments.iter().take(human_limit(r.comments.len())).enumerate() {
        println!("[{}] {} ({}): {}", i + 1, c.author, format_time(c.create_at), c.content);
        for sc in &c.sub_comments {
            println!("    └ {} ({}): {}", sc.author, format_time(sc.create_at), sc.content);
        }
    }
    if let Some(note) = truncate_note(human_limit(r.comments.len()), r.comments.len(), "comments.json") {
        println!("{}", note);
    }
}


fn home_path() -> std::path::PathBuf {
    store::xhh_home()
}

fn print_status(s: &auth::LoginStatus, json: bool) {
    if json {
        println!("{}", serde_json::to_string(s).unwrap_or_default());
    } else {
        if s.logged_in {
            println!("已登录：昵称 {} | heybox_id {} | cookie 字段数 {}", s.nickname.as_deref().unwrap_or("未知"), s.heybox_id.as_deref().unwrap_or("未知"), s.cookie_count);
        } else {
            println!("未登录（本地没有 user_pkey）");
        }
        println!("user_pkey: {} | x_xhh_tokenid: {}", s.has_user_pkey, s.has_x_xhh_tokenid);
        if !s.has_x_xhh_tokenid {
            println!("提示：写操作还需风控 cookie x_xhh_tokenid，可运行 xhh-cli login token 补齐");
        }
    }
}

async fn run_login_cmd(cmd: xhh_cli::cli::LoginCommand) -> ExitCode {
    use xhh_cli::cli::LoginCommand;
    let home = store::xhh_home();
    match cmd {
        LoginCommand::Status { json } => {
            print_status(&auth::login_status_local(&home), json);
            ExitCode::SUCCESS
        }
        LoginCommand::ImportCookie { cookie, stdin, json } => {
            let text = if stdin { auth::read_stdin_all() } else { cookie.unwrap_or_default() };
            match auth::import_cookie_string(&home, &text) {
                Ok(()) => {
                    if json { let msg = r#"{"ok":true,"msg":"cookie 已导入"}"#; println!("{}", msg); } else { println!("cookie 已导入并保存到 {}", xhh_cli::cookie::cookie_store_path(&home).display()); }
                    ExitCode::SUCCESS
                }
                Err(e) => { eprintln!("{}", e); ExitCode::from(1) }
            }
        }
        LoginCommand::Send { phone, json } => {
            let client = Client::new();
            match auth::sms_send(&client, &phone).await {
                Ok(()) => {
                    let masked = auth::mask_phone_display(&phone);
                    if json {
                        println!("{}", serde_json::json!({"ok":true,"msg":format!("验证码已发送至 {}", masked)}));
                    } else {
                        println!("验证码已发送至 {}", masked);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()})); } else { eprintln!("发送失败: {}", e); }
                    ExitCode::from(e.exit_code() as u8)
                }
            }
        }
        LoginCommand::Verify { phone, code, json } => match auth::sms_verify(&Client::new(), &home, &phone, &code).await {
            Ok((jar, profile)) => {
                let nick = profile.get("nickname").and_then(|n| n.as_str()).or_else(|| jar.get("nickname")).unwrap_or("未知");
                if json {
                    println!("{}", serde_json::json!({"ok":true,"msg":"登录成功","nickname":nick,"cookie_count":jar.pairs.len()}));
                } else {
                    println!("登录成功，昵称：{}，cookie 字段数 {}", nick, jar.pairs.len());
                    print_status(&auth::login_status_local(&home), false);
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()})); } else { eprintln!("登录失败: {}", e); }
                ExitCode::from(e.exit_code() as u8)
            }
        },
        LoginCommand::Sms { json } => {
            let phone = auth::read_stdin_line("请输入手机号: ");
            let client = Client::new();
            if let Err(e) = auth::sms_send(&client, &phone).await {
                if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()})); } else { eprintln!("发送失败: {}", e); }
                return ExitCode::from(e.exit_code() as u8);
            }
            eprintln!("验证码已发送至 {}", auth::mask_phone_display(&phone));
            let code = match rpassword::prompt_password("请输入验证码: ") {
                Ok(c) => c.trim().to_string(),
                Err(e) => { eprintln!("读取验证码失败: {}", e); return ExitCode::from(1); }
            };
            match auth::sms_verify(&client, &home, &phone, &code).await {
                Ok((jar, profile)) => {
                    let nick = profile.get("nickname").and_then(|n| n.as_str()).unwrap_or("未知");
                    if json {
                        println!("{}", serde_json::json!({"ok":true,"msg":"登录成功","nickname":nick,"cookie_count":jar.pairs.len()}));
                    } else {
                        println!("登录成功，昵称：{}，cookie 字段数 {}", nick, jar.pairs.len());
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()})); } else { eprintln!("登录失败: {}", e); }
                    ExitCode::from(e.exit_code() as u8)
                }
            }
        }
        LoginCommand::TwoFa { code, json } => {
            let pending = match auth::load_pending(&home) {
                Some(p) => p,
                None => { eprintln!("没有挂起的两步验证会话，请重新登录"); return ExitCode::from(1); }
            };
            let ck = pending.get("cookies").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let client = Client::with_cookie_header(Some(ck)).with_persist(&home);
            match auth::verify_2fa_with_client(&client, &home, &code).await {
                Ok(jar) => {
                    if !jar.has_user_pkey() {
                        if json { println!("{}", serde_json::json!({"ok":false,"msg":"两步验证后仍未获得 user_pkey 登录态","exit_code":1})); }
                        else { eprintln!("两步验证后仍未获得 user_pkey 登录态"); }
                        return ExitCode::from(1);
                    }
                    if json {
                        println!("{}", serde_json::json!({"ok":true,"msg":"两步验证成功，登录完成","cookie_count":jar.pairs.len()}));
                    } else {
                        println!("两步验证成功，登录完成");
                        print_status(&auth::login_status_local(&home), false);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()})); } else { eprintln!("两步验证失败: {}", e); }
                    ExitCode::from(e.exit_code() as u8)
                }
            }
        }
        LoginCommand::Token { json } => {
            let h = home.clone();
            let res = tokio::task::spawn_blocking(move || auth::login_token_sync(&h)).await;
            match res {
                Ok(Ok(jar)) => {
                    if json {
                        println!("{}", serde_json::json!({"ok":true,"msg":"已获取风控 cookie","has_x_xhh_tokenid":true,"has_user_pkey":jar.has_user_pkey()}));
                    } else {
                        println!("已获取风控 cookie 并保存（user_pkey 保持原状: {}）", jar.has_user_pkey());
                    }
                    ExitCode::SUCCESS
                }
                Ok(Err(e)) => {
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e})); } else { eprintln!("{}", e); }
                    ExitCode::from(1)
                }
                Err(e) => { eprintln!("login token 执行异常: {}", e); ExitCode::from(1) }
            }
        }
        LoginCommand::Qr { timeout, json } => {
            run_login_qr(&home, timeout, json).await
        }
    }
}

async fn run_login_qr(home: &std::path::Path, timeout_override: u64, json: bool) -> ExitCode {
    let client = Client::with_persist(Client::new(), home);
    let (qr_url, qr, expire) = match auth::qr_start(&client, "web").await {
        Ok(v) => v,
        Err(e) => { eprintln!("申请登录二维码失败: {}", e); return ExitCode::from(1); }
    };
    if !json {
        match auth::render_qr_terminal(&qr_url) {
            Ok(art) => println!("\n{}", art),
            Err(e) => eprintln!("{}", e),
        }
        println!("登录链接（如二维码扫不出可复制到工具生成二维码）：\n{}", qr_url);
        println!("请使用小黑盒 App 扫码，等待确认...（超时 {} 秒）", if timeout_override > 0 { timeout_override } else { expire });
    }
    let app_param = auth::extract_query_param(&qr_url, "app").unwrap_or_else(|| "web".to_string());
    let wait_secs = if timeout_override > 0 { timeout_override } else { expire };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait_secs);
    loop {
        match auth::qr_poll_once(&client, &qr, &app_param).await {
            Ok(auth::QrPoll::Wait) | Ok(auth::QrPoll::Ready) => {
                if !json { eprint!("."); let _ = std::io::Write::flush(&mut std::io::stderr()); }
            }
            Ok(auth::QrPoll::Ok { pkey, profile }) => {
                let hb_init = profile.get("heybox_id").map(|v| match v { serde_json::Value::String(s) => s.clone(), o => o.to_string() }).unwrap_or_default();
                let base = auth::build_login_cookie_base(&xhh_cli::cookie::CookieJar::default(), &pkey, &hb_init);
                let (jar, info) = match auth::finalize_login_session(&client, home, &base, &profile).await {
                    Ok(v) => v,
                    Err(e) => {
                        let msg = xhh_cli::cookie::redact_secrets(&e.to_string());
                        if json {
                            println!("{}", serde_json::json!({"ok": false, "error": msg, "exit_code": e.exit_code()}));
                        } else {
                            eprintln!("登录状态保存失败: {}", msg);
                        }
                        return ExitCode::from(e.exit_code() as u8);
                    }
                };
                auth::clear_pending(home);
                if jar.has_user_pkey() {
                    let nick = info.get("nickname").or_else(|| info.get("profile").and_then(|p| p.get("nickname"))).and_then(|n| n.as_str()).unwrap_or("未知");
                    let hbid = info.get("heybox_id").or_else(|| info.get("account_detail").and_then(|d| d.get("userid"))).map(|v| match v { serde_json::Value::String(s) => s.clone(), o => o.to_string() }).unwrap_or_default();
                    if json {
                        println!("{}", serde_json::json!({"ok":true,"msg":"登录成功","nickname":nick,"heybox_id":hbid,"cookie_count":jar.pairs.len()}));
                    } else {
                        println!("\n登录成功，昵称：{}", nick);
                        print_status(&auth::login_status_local(home), false);
                    }
                    return ExitCode::SUCCESS;
                }
                eprintln!("\n扫码确认成功，但未能建立登录态，请重试");
                auth::clear_pending(home);
                return ExitCode::from(1);
            }
            Ok(auth::QrPoll::Need2fa) => {
                let ck = client.cookie_header().unwrap_or_default().to_string();
                let _ = auth::save_pending(home, &serde_json::json!({"kind":"2fa","cookies":ck}));
                eprintln!("\n检测到账号开启两步验证，请运行：xhh-cli login 2fa <6位验证码>");
                return ExitCode::from(1);
            }
            Ok(auth::QrPoll::Expired) => {
                eprintln!("\n二维码已失效");
                auth::clear_pending(home);
                return ExitCode::from(4);
            }
            Ok(auth::QrPoll::Cancelled(msg)) => {
                eprintln!("\n扫码登录已取消或二维码失效: {}", msg);
                auth::clear_pending(home);
                return ExitCode::from(4);
            }
            Err(e) => {
                if e.exit_code() == 5 {
                    eprintln!("\n扫码接口风控限制: {}", e);
                    auth::clear_pending(home);
                    return ExitCode::from(5);
                }
                eprintln!("\n查询扫码状态出错: {}", e);
            }
        }
        if std::time::Instant::now() >= deadline {
            eprintln!("\n扫码超时，二维码已过期，请重新执行 login qr");
            auth::clear_pending(home);
            return ExitCode::from(4);
        }
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    }
}


fn print_write_result(r: &xhh_cli::write_api::WriteResult, json: bool) {
    use xhh_cli::client::form_encode;
    if json {
        println!("{}", serde_json::to_string(r).unwrap_or_default());
        return;
    }
    if r.dry_run {
        println!("[预览 dry_run: true] 动作 {} —— {}（加 --yes 才会真正执行）", r.action, r.msg);
        if let Some(lid) = &r.link_id { println!("  目标帖子 link_id: {}", lid); }
        if let Some(cid) = &r.comment_id { println!("  目标评论 comment_id: {}", cid); }
        let fields: Vec<(String, String)> = r.preview.as_array().map(|arr| {
            arr.iter().filter_map(|pair| {
                let a = pair.get(0).and_then(|v| v.as_str())?;
                let b = pair.get(1).and_then(|v| v.as_str()).unwrap_or("");
                Some((a.to_string(), b.to_string()))
            }).collect()
        }).unwrap_or_default();
        println!("  表单参数: {}", form_encode(&fields));
    } else {
        println!("执行结果 ok={} | {} | msg={}", r.ok, r.action, r.msg);
        if let Some(cid) = &r.comment_id { println!("  新评论 ID: {}", cid); }
    }
}

fn load_login_client(home: &std::path::Path, json: bool) -> Result<(xhh_cli::cookie::CookieJar, Client), ExitCode> {
    let jar = xhh_cli::cookie::load_store(home);
    if !jar.has_user_pkey() {
        let msg = "未登录，请先运行 xhh-cli login qr 或 login send 完成登录";
        if json {
            println!("{}", serde_json::json!({"ok":false,"msg":msg,"exit_code":1}));
        } else {
            eprintln!("{}", msg);
        }
        return Err(ExitCode::from(1));
    }
    let client = Client::with_cookie_header(Some(jar.to_header())).with_persist(home);
    Ok((jar, client))
}

fn write_json_err(msg: &str, code: u32, json: bool, stderr_prefix: &str) -> ExitCode {
    let clean = xhh_cli::cookie::redact_secrets(msg);
    if json {
        println!("{}", serde_json::json!({"ok":false,"msg":clean,"exit_code":code}));
    } else {
        eprintln!("{}{}", stderr_prefix, clean);
    }
    ExitCode::from(code as u8)
}

fn client_err_exit(e: xhh_cli::client::ClientError, json: bool) -> ExitCode {
    let code = e.exit_code();
    let msg = e.to_string();
    let _ = write_json_err(&msg, code, json, "");
    if !json && code == 5 {
        eprintln!("提示：先运行 xhh-cli login token 补风控 cookie 或人工过滑块，冷却 3–10 分钟后再试（本工具不会自动重发）");
    } else if !json && code == 6 {
        eprintln!("提示：触发频率限制或写冷却保护，请冷却 3–10 分钟后再试，切勿连续重试");
    }
    ExitCode::from(code as u8)
}



fn low_quality_hint(text: &str) -> Option<&'static str> {
    let trimmed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if trimmed.chars().count() > 20 {
        let distinct: std::collections::HashSet<char> = trimmed.chars().collect();
        if distinct.len() <= 2 {
            return Some("提示：内容重复度较高，频繁发送低质内容易触发社区治理，请确认");
        }
    }
    None
}

fn write_interval_env() -> u64 {
    xhh_cli::throttle::write_interval_secs(std::env::var("XHH_WRITE_INTERVAL_SECS").ok().as_deref())
}

/// 返回 Some(exit) 表示被冷却拦截，None 表示放行（回环地址豁免）
fn check_write_gate(endpoint: &str, json: bool) -> Option<ExitCode> {
    let base = std::env::var("XHH_API_BASE_URL").unwrap_or_default();
    if xhh_cli::throttle::is_loopback_url(&base) { return None; }
    let home = home_path();
    let state = xhh_cli::throttle::load_rate_state(&home);
    let now = chrono::Utc::now().timestamp();
    if let Err(rem) = xhh_cli::throttle::check_write_cooldown(&state, endpoint, now) {
        let msg = format!("距离上次写操作仍在冷却期内（剩余 {} 秒），为避免触发风控请稍后再试（可用 XHH_WRITE_INTERVAL_SECS 调大间隔）", rem);
        let _ = write_json_err(&msg, 6, json, "");
        return Some(ExitCode::from(6));
    }
    None
}

fn record_write_sent(endpoint: &str) {
    let base = std::env::var("XHH_API_BASE_URL").unwrap_or_default();
    if xhh_cli::throttle::is_loopback_url(&base) || !xhh_cli::throttle::is_write_cooldown_endpoint(endpoint) { return; }
    let home = home_path();
    let now = chrono::Utc::now().timestamp();
    let mut state = xhh_cli::throttle::load_rate_state(&home);
    let interval = if endpoint == xhh_cli::write_api::ENDPOINT_POST { write_interval_env().max(60) } else { write_interval_env() };
    xhh_cli::throttle::record_write_sent_to(&mut state, endpoint, now, interval);
    let _ = xhh_cli::throttle::save_rate_state(&home, &state);
}

async fn run_write_cmd(cmd: &Command) -> ExitCode {
    use xhh_cli::write_api as w;
    let home = home_path();

    let (action, endpoint, link_id_opt, comment_id_opt, form_res, yes, json) = match cmd {
        Command::Comment { link_id, text, reply, root, imgs, yes, json } => {
            ("comment", w::ENDPOINT_COMMENT, Some(link_id.clone()), None, w::comment_form(link_id, text, reply, root, imgs), *yes, *json)
        }
        Command::Like { link_id, undo, yes, json } => {
            ("like", w::ENDPOINT_FAVOUR, Some(link_id.clone()), None, Ok(w::favour_form(link_id, 1, !*undo, None)), *yes, *json)
        }
        Command::Fav { link_id, undo, folder, yes, json } => {
            ("fav", w::ENDPOINT_FAVOUR, Some(link_id.clone()), None, Ok(w::favour_form(link_id, 2, !*undo, folder.as_deref())), *yes, *json)
        }
        Command::LikeComment { comment_id, link_id, yes, json } => {
            ("like-comment", w::ENDPOINT_COMMENT_SUPPORT, link_id.clone(), Some(comment_id.clone()), Ok(w::comment_support_form(comment_id, link_id.as_deref())), *yes, *json)
        }
        _ => return ExitCode::from(1),
    };
    let form = match form_res {
        Ok(f) => f,
        Err(msg) => return write_json_err(&msg, 2, json, ""),
    };
    let preview_pairs: Vec<serde_json::Value> = form.iter().map(|(k, v)| serde_json::json!([k, v])).collect();
    let preview_val = serde_json::Value::Array(preview_pairs);
    if !yes {
        let f3_note = low_quality_hint(form.iter().find(|(k, _)| k == "text").map(|(_, v)| v.as_str()).unwrap_or("")).map(|s| format!("（{}）", s)).unwrap_or_default();
        let msg = format!("{} 预览：加 --yes 才会发送{}", action, f3_note);
        print_write_result(&w::WriteResult { action: action.into(), dry_run: true, ok: true, link_id: link_id_opt.clone(), comment_id: comment_id_opt.clone(), preview: preview_val, msg }, json);
        return ExitCode::SUCCESS;
    }

    if let Some(ex) = check_write_gate(endpoint, json) { return ex; }
    let (_jar, client) = match load_login_client(&home, json) {
        Ok(v) => v,
        Err(code) => return code,
    };

    match client.post_form(endpoint, &[], &form).await {
        Ok(val) => {
            record_write_sent(endpoint);
            let cid = val.get("comment_id").or_else(|| val.get("commentid")).or_else(|| val.get("id"))
                .map(|v| match v { serde_json::Value::String(s) => s.clone(), o => o.to_string() });
            let msg = val.get("msg").and_then(|m| m.as_str()).unwrap_or("成功");
            print_write_result(&w::WriteResult { action: action.into(), dry_run: false, ok: true, link_id: link_id_opt, comment_id: cid.or(comment_id_opt), preview: serde_json::Value::Null, msg: msg.to_string() }, json);
            ExitCode::SUCCESS
        }
        Err(e) => {
            if e.exit_code() != 5 && e.exit_code() != 6 { record_write_sent(endpoint); }
            client_err_exit(e, json)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            if args.iter().any(|a| a == "--json") {
                println!("{}", serde_json::json!({"ok":false,"msg":e.message,"exit_code":e.code}));
            } else {
                eprintln!("{}", e.message);
            }
            return ExitCode::from(e.code as u8);
        }
    };
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    rt.block_on(async move {
        match cmd {
            Command::Help => {
                print_usage();
                ExitCode::SUCCESS
            }
            Command::LoginHelp => {
                println!("{}", xhh_cli::cli::LOGIN_USAGE);
                ExitCode::SUCCESS
            }
            Command::Login(c) => run_login_cmd(c).await,
            Command::Comment { .. } | Command::Like { .. } | Command::Fav { .. } | Command::LikeComment { .. } => run_write_cmd(&cmd).await,
            Command::Upload { .. } => run_upload_cmd(&cmd).await,
            Command::Limits { json } => run_limits_cmd(json).await,
            Command::Games { offset, limit, json } => {
                let home = home_path();
                let jar = xhh_cli::cookie::load_store(&home);
                if !jar.get("user_pkey").map(|s| !s.is_empty()).unwrap_or(false) {
                    return write_json_err("未登录，请先运行 xhh-cli login qr 完成登录", 1, json, "");
                }
                let client = Client::with_local_cookie_header(&home);
                match xhh_cli::games::owned_games(&client, offset, limit).await {
                    Ok(list) => {
                        if json { println!("{}", serde_json::to_string(&list).unwrap_or_default()); }
                        else {
                            for (i, g) in list.iter().take(human_limit(list.len())).enumerate() {
                                println!("{}. {} (appid={}) 游戏时长 {}", i + 1 + offset as usize, g.name, g.appid, g.play_time.map(|t| format!("{:.1}h", t as f64 / 3600.0)).unwrap_or_else(|| "未知".into()));
                            }
                            if let Some(note) = truncate_note(human_limit(list.len()), list.len(), &format!("xhh-cli games --offset {}", offset + limit)) {
                                if !note.trim().is_empty() { println!("{}", note); }
                            }
                            if list.is_empty() { println!("游戏库为空或未返回游戏列表"); }
                        }
                        ExitCode::SUCCESS
                    }
                    Err(e) => client_err_exit(e, json),
                }
            }
            Command::Review { appid, limit, offset, json } => {
                let client = Client::with_local_cookie_header(&home_path());
                match xhh_cli::games::game_reviews(&client, &appid, offset, limit).await {
                    Ok(list) => {
                        if json { println!("{}", serde_json::to_string(&list).unwrap_or_default()); }
                        else {
                            for (i, r) in list.iter().take(human_limit(list.len())).enumerate() {
                                println!("{}. [{}分] {} ({}): {} (赞 {})", i + 1 + offset as usize, r.score.map(|s| s.to_string()).unwrap_or_else(|| "?".into()), r.author, format_time(r.create_at), r.text, r.up);
                            }
                            if list.is_empty() { println!("暂无评测"); }
                        }
                        ExitCode::SUCCESS
                    }
                    Err(e) => client_err_exit(e, json),
                }
            }
            Command::GameDetail { appid, json } => {
                let client = Client::with_local_cookie_header(&home_path());
                match xhh_cli::games::game_detail(&client, &appid).await {
                    Ok(d) => {
                        if json { println!("{}", serde_json::to_string(&d).unwrap_or_default()); }
                        else { println!("{}", serde_json::to_string_pretty(&d).unwrap_or_default()); }
                        ExitCode::SUCCESS
                    }
                    Err(e) => client_err_exit(e, json),
                }
            }
            Command::Post { .. } => run_post_cmd(&cmd).await,
            Command::MdRender { file, json } => run_md_render_cmd(file, json),
            Command::Mcp { allow_write } => {
                match xhh_cli::mcp::run_mcp_server(xhh_cli::mcp::McpOptions { allow_write }).await {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => { eprintln!("MCP 运行出错: {}", e); ExitCode::from(1) }
                }
            }
            Command::Vote { .. } | Command::Coin { .. } => run_vote_coin_cmd(&cmd).await,
            Command::Logout { all, json } => {
                match auth::logout_local(&home_path(), all) {
                    Ok(()) => {
                        if json { let msg = r#"{"ok":true,"msg":"已清除本机登录 cookie"}"#; println!("{}", msg); } else { println!("已清除本机登录 cookie{}\n（仅清除本地保存，不影响服务端会话）", if all { "（含风控 token 与待验证状态）" } else { "（保留风控 token）" }); }
                        ExitCode::SUCCESS
                    }
                    Err(e) => { eprintln!("{}", e); ExitCode::from(1) }
                }
            }
            Command::Selftest => {
                use xhh_cli::sign::generate_code;
                let vectors = [
                    ("/bbs/app/api/general/search/v1", 1700000000u64, "ABC123", "MPH4F94"),
                    ("/bbs/app/api/general/search/v1", 1700000000u64, "0123456789ABCDEF0123456789ABCDEF", "1GGFA18"),
                    ("/bbs/app/link/tree", 1700000000u64, "ABC123", "24TKK82"),
                ];
                let ok = vectors.iter().all(|(ep, ts, nonce, want)| generate_code(ep, *ts, nonce) == *want);
                if ok {
                    println!("[xhh-cli] selftest OK");
                    ExitCode::SUCCESS
                } else {
                    eprintln!("[xhh-cli] selftest FAILED");
                    ExitCode::from(1)
                }
            }
            Command::Check => {
                let home = store::xhh_home();
                println!("[xhh-cli] check OK");
                println!("XHH_HOME (登录凭据目录) = {}", home.display());
                println!("XHH_OUTPUT_DIR (结果落盘目录) = {}", store::xhh_output_dir().display());
                ExitCode::SUCCESS
            }
            Command::Search { q, search_type, limit, offset, sort_filter, time_range, json, with_comments, comment_top } => {
                let home = home_path();
                let client = Client::with_local_cookie_header(&home);
                if with_comments && search_type != "link" {
                    return write_json_err(&format!("--with-comments 仅支持 --type link（帖子搜索），当前类型为 {}", search_type), 2, json, "");
                }
                match api::search(&client, &q, &search_type, limit, offset, &sort_filter, &time_range).await {
                    Err(e) => {
                        if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()})); }
                        eprintln!("接口/网络错误: {}", e);
                        ExitCode::from(e.exit_code() as u8)
                    }
                    Ok(mut r) => {
                        let code = xhh_cli::cli::search_exit_code(r.total);
                        if code != 0 {
                            eprintln!("没有结果，换个更短的词试试");
                            return ExitCode::from(code);
                        }
                        if with_comments {
                            let has_login = xhh_cli::cookie::load_store(&home).get("user_pkey").map(|s| !s.is_empty()).unwrap_or(false);
                            let max_posts = if has_login { 5 } else { 3 };
                            if !has_login {
                                eprintln!("提示：当前未登录，仅对前 {} 条结果拉取评论以避免匿名风控，建议先运行 login qr", max_posts);
                            }
                            let top_n = comment_top.clamp(1, 5);
                            let mut fetched = 0usize;
                            for it in r.items.iter_mut() {
                                if fetched >= max_posts { break; }
                                if it.linkid <= 0 { continue; }
                                fetched += 1;
                                match api::comments(&client, &it.linkid.to_string(), 1, top_n, "hot").await {
                                    Ok(cr) => {
                                        let mut cs = cr.comments;
                                        cs.truncate(top_n as usize);
                                        it.top_comments = cs;
                                    }
                                    Err(e) if e.exit_code() == 5 || e.exit_code() == 6 => {
                                        it.comments_error = Some(e.to_string());
                                        r.partial = Some(true);
                                        if json {
                                            println!("{}", serde_json::to_string(&r).unwrap_or_default());
                                        } else {
                                            let dir = store::save_search(&r, &q).ok();
                                            if let Some(ref d) = dir { eprintln!("[已落盘部分结果] {}", d.display()); }
                                            print_search_human(&r, std::path::Path::new(""));
                                            println!("（部分结果 partial: 仅成功拉取前 {} 帖的评论，后续因风控停止）", fetched);
                                        }
                                        eprintln!("拉取第 {} 帖评论触发风控/限流，已停止后续请求: {}", fetched, e);
                                        if !json { eprintln!("已保存部分结果到本地"); }
                                        return ExitCode::from(e.exit_code() as u8);
                                    }
                                    Err(e) => {
                                        it.comments_error = Some(e.to_string());
                                    }
                                }
                            }
                        }
                        let dir = store::save_search(&r, &q);
                        match dir {
                            Err(e) => { eprintln!("落盘失败: {}", e); ExitCode::from(1) }
                            Ok(dir) => {
                                if json { println!("{}", serde_json::to_string(&r).unwrap_or_default()); }
                                else { print_search_human(&r, &dir); }
                                ExitCode::SUCCESS
                            }
                        }
                    }
                }
            }
            Command::Read { link_id, with_comments, comment_top, json } => {
                let lid = match xhh_cli::post_content::extract_link_id(&link_id) {
                    Ok(l) => l,
                    Err(e) => return write_json_err(&e, 2, json, ""),
                };
                let client = Client::with_local_cookie_header(&home_path());
                match xhh_cli::api::fetch_link_tree_value(&client, &lid, 20).await {
                    Ok(res) => {
                        let link = res.get("link").cloned().unwrap_or(serde_json::Value::Null);
                        if link.is_null() || (link.as_object().map(|o| o.is_empty()).unwrap_or(false)) {
                            return write_json_err("帖子不存在或已被删除", 1, json, "");
                        }
                        let pc = xhh_cli::post_content::parse_post_content(&link, &lid);
                        let mut comments_val = serde_json::Value::Null;
                        if with_comments {
                            // 首次 link/tree 响应自带第一页评论，优先直接复用避免二次请求（读上限 20 条，--comment-top 可调小）
                            let want = comment_top.clamp(1, 20) as usize;
                            let from_tree = res.get("comments").or_else(|| res.get("comment")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
                            if !from_tree.is_empty() {
                                let arr: Vec<serde_json::Value> = from_tree.into_iter().take(want).map(|c| {
                                    serde_json::json!({
                                        "comment_id": c.get("commentid").or_else(|| c.get("comment_id")).cloned().unwrap_or(serde_json::Value::Null),
                                        "content": c.get("text").or_else(|| c.get("content")).cloned().unwrap_or(serde_json::Value::Null),
                                        "author": c.get("user").and_then(|u| u.get("username")).or_else(|| c.get("username")).cloned().unwrap_or(serde_json::Value::Null),
                                        "like_num": c.get("like_num").cloned().unwrap_or(serde_json::Value::Null),
                                    })
                                }).collect();
                                comments_val = serde_json::Value::Array(arr);
                            } else {
                                match api::comments(&client, &lid, 1, 20, "hot").await {
                                    Ok(cr) => {
                                        let top: Vec<_> = cr.comments.into_iter().take(want).collect();
                                        comments_val = serde_json::to_value(&top).unwrap_or(serde_json::Value::Array(vec![]));
                                    }
                                    Err(e) => {
                                        let code = e.exit_code();
                                        if code == 5 || code == 6 { return client_err_exit(e, json); }
                                        eprintln!("拉取评论失败: {}", e);
                                    }
                                }
                            }
                        }
                        // 落盘到 read-<lid>-<毫秒时间戳>/post.json
                        let ts = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
                        let dir = match store::unique_dir(&store::xhh_output_dir(), &format!("read-{}-{}", lid, ts)) {
                            Ok(d) => d,
                            Err(e) => { eprintln!("落盘失败: {}", e); return ExitCode::from(1); }
                        };
                        let save_res: Result<(), std::io::Error> = {
                            let mut val = serde_json::to_value(&pc).unwrap_or_default();
                            val["comments"] = comments_val.clone();
                            std::fs::write(dir.join("post.json"), serde_json::to_string_pretty(&val).unwrap_or_default())
                        };
                        match save_res {
                            Err(e) => { eprintln!("落盘失败: {}", e); ExitCode::from(1) }
                            Ok(()) => {
                                if json {
                                    let mut v = serde_json::to_value(&pc).unwrap_or_default();
                                    v["ok"] = serde_json::json!(true);
                                    v["dir"] = serde_json::json!(dir.display().to_string());
                                    if with_comments { v["comments"] = comments_val; }
                                    println!("{}", v);
                                } else {
                                    println!("[dir] {}", dir.display());
                                    println!("标题: {}", pc.title);
                                    println!("作者: {} | link_id: {} | 类型: {} | 阅读 {} · 评 {} · 赞 {} | 发布时间: {}", pc.author, pc.link_id, pc.kind, pc.view_num, pc.comment_num, pc.like_num, pc.create_at);
                                    if !pc.text.is_empty() { println!("正文:\n{}", pc.text); }
                                    for im in &pc.images { println!("图片: {}", im.url); }
                                    if let Some(v) = &pc.video { println!("视频: {}", v); }
                                    if let Some(arr) = comments_val.as_array() {
                                        println!("热门评论（前 {} 条）:", arr.len());
                                        for (i, c) in arr.iter().enumerate() {
                                            println!("  {}. {}: {}", i + 1, c.get("author").and_then(|x| x.as_str()).unwrap_or(""), c.get("content").and_then(|x| x.as_str()).unwrap_or(""));
                                        }
                                    }
                                }
                                ExitCode::SUCCESS
                            }
                        }
                    }
                    Err(e) => client_err_exit(e, json),
                }
            }
            Command::Comments { link_id, page, limit, sort, json } => {
                let client = Client::with_local_cookie_header(&home_path());
                match api::comments(&client, &link_id, page, limit, &sort).await {
                    Err(e) => {
                        if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()})); }
                        eprintln!("接口/网络错误: {}", e);
                        ExitCode::from(e.exit_code() as u8)
                    }
                    Ok(r) => {
                        let dir = store::save_comments(&r);
                        match dir {
                            Err(e) => { eprintln!("落盘失败: {}", e); ExitCode::from(1) }
                            Ok(dir) => {
                                if json {
                                    println!("{}", serde_json::to_string(&r).unwrap_or_default());
                                } else {
                                    print_comments_human(&r, &dir);
                                }
                                ExitCode::SUCCESS
                            }
                        }
                    }
                }
            }
        }
    })
}

async fn run_upload_cmd(cmd: &Command) -> ExitCode {
    use xhh_cli::write_api as w;
    let home = home_path();
    let (imgs, yes, json) = match cmd {
        Command::Upload { paths, yes, json } => (paths, *yes, *json),
        _ => return ExitCode::from(1),
    };
    if imgs.is_empty() {
        return write_json_err("upload 至少需要一张图片路径", 2, json, "");
    }
    let mut preloaded: Vec<(std::path::PathBuf, Vec<u8>, String, u32, u32)> = Vec::new();
    for p in imgs {
        match w::read_local_image(p) {
            Ok((bytes, mime, w, h)) => preloaded.push((p.clone(), bytes, mime.to_string(), w, h)),
            Err(e) => return write_json_err(&e, 2, json, ""),
        }
    }
    let preview: Vec<serde_json::Value> = preloaded.iter().map(|(p, b, mime, w, h)| serde_json::json!({"path": p.display().to_string(), "bytes": b.len(), "mime": mime, "width": w, "height": h})).collect();
    if !yes {
        if json { println!("{}", serde_json::json!({"action":"upload","dry_run":true,"ok":true,"count":imgs.len(),"images":preview,"msg":"upload 预览：加 --yes 才会上传图片"})); }
        else { println!("[预览 dry_run: true] 将上传 {} 张图片（加 --yes 才会真正上传）", imgs.len()); }
        return ExitCode::SUCCESS;
    }
    let (_, client) = match load_login_client(&home, json) { Ok(v) => v, Err(c) => return c };
    let mut urls = Vec::new();
    for (idx, (p, b, mime, w, h)) in preloaded.iter().enumerate() {
        if idx > 0 {
            let base = std::env::var("XHH_API_BASE_URL").unwrap_or_default();
            let cos_base = std::env::var("XHH_COS_BASE_URL_OVERRIDE").unwrap_or(base.clone());
            if !xhh_cli::throttle::is_loopback_url(&cos_base) {
                tokio::time::sleep(std::time::Duration::from_millis(800)).await;
            }
        }
        match w::upload_one_with_data(&client, p, b, mime, *w, *h, std::env::var("XHH_COS_BASE_URL_OVERRIDE").ok().as_deref()).await {
            Ok(u) => urls.push(u),
            Err(e) => {
                let is_cap = e.is_captcha();
                let code = if is_cap { 5 } else { 1 };
                return write_json_err(&e.to_string(), code, json, "上传失败: ");
            }
        }
    }
    if json { println!("{}", serde_json::json!({"ok":true,"action":"upload","count":urls.len(),"urls":urls})); }
    else { for u in &urls { println!("{}", u); } }
    ExitCode::SUCCESS
}

async fn run_limits_cmd(json: bool) -> ExitCode {
    use xhh_cli::write_api as w;
    let home = home_path();
    let (_, client) = match load_login_client(&home, json) { Ok(v) => v, Err(c) => return c };
    match w::get_post_limits(&client).await {
        Ok(lim) => {
            if json { println!("{}", serde_json::json!({"ok":true,"limits":lim})); }
            else { println!("{}", serde_json::to_string_pretty(&lim).unwrap_or_default()); }
            ExitCode::SUCCESS
        }
        Err(e) => client_err_exit(e, json),
    }
}

fn run_md_render_cmd(file: std::path::PathBuf, json: bool) -> ExitCode {
    use xhh_cli::md_post;
    let base_dir = file.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| std::path::PathBuf::from("."));
    let content = match std::fs::read_to_string(&file) {
        Ok(c) => c,
        Err(e) => return write_json_err(&format!("读取 Markdown 文件失败 {}: {}", file.display(), e), 2, json, ""),
    };
    if let Err(e) = md_post::validate_markdown_image_urls(&content) { return write_json_err(&e, 2, json, ""); }
    let r = md_post::render_markdown(&content, &base_dir);
    // dry-render 校验所有本地图存在与格式
    for im in &r.local_images {
        if let Err(e) = md_post::validate_local_image_for_md(&im.path) {
            return write_json_err(&e, 2, json, "");
        }
    }
    let mut html_preview = r.html.clone();
    for im in &r.local_images {
        let ph = format!("{}{}__", md_post::LOCAL_IMG_PLACEHOLDER_PREFIX, im.index);
        html_preview = html_preview.replace(&ph, &format!("preview://local/{}", im.index));
    }
    if json {
        println!("{}", serde_json::json!({
            "ok": true, "html": html_preview, "plain_text": r.plain_text,
            "images": r.local_images, "external_images": r.external_images
        }));
    } else {
        println!("{}", html_preview);
    }
    ExitCode::SUCCESS
}

async fn run_post_cmd(cmd: &Command) -> ExitCode {
    use xhh_cli::write_api as w;
    use xhh_cli::md_post;
    let home = home_path();
    let (title, text_opt, md_file, markdown_flag, rehost_external, topics, imgs, yes, json) = match cmd {
        Command::Post { title, text, md_file, markdown, rehost_external, topics, imgs, yes, json } =>
            (title, text.as_deref(), md_file.as_deref(), *markdown, *rehost_external, topics, imgs, *yes, *json),
        _ => return ExitCode::from(1),
    };
    if text_opt.is_some() == md_file.is_some() {
        return write_json_err("--text 与 --md-file 必须且只能提供一个", 2, json, "");
    }
    let is_markdown = md_file.is_some() || markdown_flag;
    if let Err(e) = w::parse_topic_ids(topics) {
        return write_json_err(&e, 2, json, "");
    }

    if !is_markdown {
        let text = text_opt.unwrap_or("");
        if title.trim().is_empty() || text.trim().is_empty() {
            return write_json_err("帖子标题和正文不能为空", 2, json, "");
        }
        let mut preloaded: Vec<(std::path::PathBuf, Vec<u8>, String, u32, u32)> = Vec::new();
        for (idx, p) in imgs.iter().enumerate() {
            match w::read_local_image(p) {
                Ok((b, mime, iw, ih)) => preloaded.push((p.clone(), b, mime.to_string(), iw, ih)),
                Err(e) => return write_json_err(&format!("第 {} 张图片（{}）读取失败：{}", idx + 1, p.display(), e), 2, json, ""),
            }
        }
        if !yes {
            let local_info: Vec<(std::path::PathBuf, u32, u32)> = preloaded.iter().map(|(p, _, _, w, h)| (p.clone(), *w, *h)).collect();
            let placeholder_urls: Vec<(String, u32, u32)> = local_info.iter().map(|(p, w, h)| (format!("待上传:{}", p.display()), *w, *h)).collect();
            let form = w::post_form_payload(title, text, topics, &placeholder_urls).unwrap_or_default();
            let form_obj: serde_json::Map<String, serde_json::Value> = form.into_iter().map(|(k, v)| (k, serde_json::Value::String(v))).collect();
            if json {
                println!("{}", serde_json::json!({
                    "action":"post", "dry_run":true, "ok":true, "title":title, "link_tag":w::LINK_TAG,
                    "preview": form_obj,
                    "local_images":imgs.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                    "msg":"post 预览（未查询 limits、未上传图片；preview 即待发送 form 字段，图片 url 待上传后填入）：加 --yes 才会实发"
                }));
            } else {
                println!("[预览 dry_run: true] 加 --yes 后流程：查 limits → 上传 {} 张图 → 发布图文帖", imgs.len());
                println!("标题: {} (link_tag={})", title, w::LINK_TAG);
                println!("字数: {} | 话题: {}", text.chars().count(), form_obj.get("topic_ids").and_then(|v| v.as_str()).unwrap_or(""));
                println!("正文预览: {}", form_obj.get("desc").and_then(|v| v.as_str()).unwrap_or(""));
                for (p, _, _) in &local_info { println!("待上传本地图: {}", p.display()); }
            }
            return ExitCode::SUCCESS;
        }
        return (async {
            if let Some(ex) = check_write_gate(w::ENDPOINT_POST, json) { return ex; }
            let (_, client) = match load_login_client(&home, json) { Ok(v) => v, Err(c) => return c };
            let limits = match w::get_post_limits(&client).await {
                Ok(l) => l,
                Err(e) => return client_err_exit(e, json),
            };
            if let Err(e) = w::check_post_limits(&limits, title, text, preloaded.len()) {
                return write_json_err(&e, 1, json, "限额校验未通过: ");
            }
            let mut uploaded: Vec<(String, u32, u32)> = Vec::new();
            for (idx, (p, b, mime, w, h)) in preloaded.iter().enumerate() {
                if idx > 0 {
                    let base = std::env::var("XHH_API_BASE_URL").unwrap_or_default();
                    let cos_base = std::env::var("XHH_COS_BASE_URL_OVERRIDE").unwrap_or(base.clone());
                    if !xhh_cli::throttle::is_loopback_url(&cos_base) { tokio::time::sleep(std::time::Duration::from_millis(800)).await; }
                }
                match w::upload_one_with_data(&client, p, b, mime, *w, *h, std::env::var("XHH_COS_BASE_URL_OVERRIDE").ok().as_deref()).await {
                    Ok(u) => uploaded.push((u, *w, *h)),
                    Err(e) => {
                        let code = e.exit_code();
                        return write_json_err(&e.to_string(), code, json, "上传图片失败: ");
                    }
                }
            }
            let form = match w::post_form_payload(title, text, topics, &uploaded) {
                Ok(f) => f, Err(e) => return write_json_err(&e, 2, json, ""),
            };
            match client.post_form(w::ENDPOINT_POST, &[], &form).await {
                Ok(res) => {
                    record_write_sent(w::ENDPOINT_POST);
                    let lid = res.get("link_id").or_else(|| res.get("linkid")).map(|v| match v { serde_json::Value::String(s) => s.clone(), other => other.to_string() }).unwrap_or_default();
                    if json { println!("{}", serde_json::json!({"ok":true,"action":"post","link_id":lid,"result":res})); }
                    else if !lid.is_empty() { println!("发布成功，帖子 ID: {}", lid); }
                    else { println!("发布成功"); }
                    ExitCode::SUCCESS
                }
                Err(e) => client_err_exit(e, json),
            }
        }).await;
    }

    // Markdown 模式
    let (md_content, base_dir) = if let Some(mf) = md_file {
        let bd = mf.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| std::path::PathBuf::from("."));
        match std::fs::read_to_string(mf) {
            Ok(c) => (c, bd),
            Err(e) => return write_json_err(&format!("读取 Markdown 文件失败 {}: {}", mf.display(), e), 2, json, ""),
        }
    } else {
        (text_opt.unwrap_or("").to_string(), std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")))
    };
    if title.trim().is_empty() {
        return write_json_err("帖子标题不能为空", 2, json, "");
    }
    if let Err(e) = md_post::validate_markdown_image_urls(&md_content) { return write_json_err(&e, 2, json, ""); }
    let rendered = md_post::render_markdown(&md_content, &base_dir);
    for im in &rendered.local_images {
        if let Err(e) = md_post::validate_local_image_for_md(&im.path) {
            return write_json_err(&e, 2, json, "");
        }
    }
    // 额外 --img 预检
    let mut extra_preloaded: Vec<(std::path::PathBuf, Vec<u8>, String, u32, u32)> = Vec::new();
    for (idx, p) in imgs.iter().enumerate() {
        match w::read_local_image(p) {
            Ok((b, mime, iw, ih)) => extra_preloaded.push((p.clone(), b, mime.to_string(), iw, ih)),
            Err(e) => return write_json_err(&format!("第 {} 张 --img 图片（{}）读取失败：{}", idx + 1, p.display(), e), 2, json, ""),
        }
    }
    let plain_for_limits = if rendered.plain_text.trim().is_empty() { title.trim() } else { rendered.plain_text.as_str() };
    if !yes {
        let preview_local: Vec<(std::path::PathBuf, String)> = rendered.local_images.iter().enumerate().map(|(i, im)| (im.path.clone(), format!("preview://local/{}", i))).collect();
        let form = md_post::build_markdown_post_form(title, &rendered, &preview_local, &[], &[], topics).unwrap_or_default();
        let form_obj: serde_json::Map<String, serde_json::Value> = form.into_iter().map(|(k, v)| (k, serde_json::Value::String(v))).collect();
        if json {
            println!("{}", serde_json::json!({
                "action":"post", "dry_run":true, "ok":true, "markdown":true, "title":title, "link_tag":w::LINK_TAG,
                "preview": form_obj, "local_images": rendered.local_images, "external_images": rendered.external_images,
                "rehost_external": rehost_external,
                "msg":"Markdown 发帖预览（本地图将在 --yes 时上传并替换 URL）：加 --yes 才会实发"
            }));
        } else {
            println!("[预览 dry_run: true] Markdown 发帖：内嵌本地图 {} 张，外链图 {} 张，额外 --img {} 张", rendered.local_images.len(), rendered.external_images.len(), imgs.len());
            println!("标题: {}", title);
            println!("正文预览: {}", rendered.plain_text.chars().take(200).collect::<String>());
        }
        return ExitCode::SUCCESS;
    }
    (async {
        if let Some(ex) = check_write_gate(w::ENDPOINT_POST, json) { return ex; }
        let (_, client) = match load_login_client(&home, json) { Ok(v) => v, Err(c) => return c };
        let limits = match w::get_post_limits(&client).await { Ok(l) => l, Err(e) => return client_err_exit(e, json) };
        let total_imgs = rendered.local_images.len() + extra_preloaded.len();
        if let Err(e) = w::check_post_limits(&limits, title, plain_for_limits, total_imgs) {
            return write_json_err(&e, 1, json, "限额校验未通过: ");
        }
        // 上传正文内嵌本地图
        let mut uploaded_local: Vec<(std::path::PathBuf, String)> = Vec::new();
        let mut upload_count = 0usize;
        let cos_ov = std::env::var("XHH_COS_BASE_URL_OVERRIDE").ok();
        for im in &rendered.local_images {
            if upload_count > 0 {
                let base = std::env::var("XHH_API_BASE_URL").unwrap_or_default();
                let cb = cos_ov.clone().unwrap_or(base);
                if !xhh_cli::throttle::is_loopback_url(&cb) { tokio::time::sleep(std::time::Duration::from_millis(800)).await; }
            }
            upload_count += 1;
            match w::upload_one(&client, &im.path, cos_ov.as_deref()).await {
                Ok(u) => uploaded_local.push((im.path.clone(), u)),
                Err(e) => {
                    let code = e.exit_code();
                    return write_json_err(&e.to_string(), code, json, "上传正文图片失败: ");
                }
            }
        }
        // 上传额外 --img
        let mut extra_uploaded: Vec<(String, u32, u32)> = Vec::new();
        for (p, b, mime, iw, ih) in &extra_preloaded {
            if upload_count > 0 {
                let base = std::env::var("XHH_API_BASE_URL").unwrap_or_default();
                let cb = cos_ov.clone().unwrap_or(base);
                if !xhh_cli::throttle::is_loopback_url(&cb) { tokio::time::sleep(std::time::Duration::from_millis(800)).await; }
            }
            upload_count += 1;
            match w::upload_one_with_data(&client, p, b, mime, *iw, *ih, cos_ov.as_deref()).await {
                Ok(u) => extra_uploaded.push((u, *iw, *ih)),
                Err(e) => {
                    let code = e.exit_code();
                    return write_json_err(&e.to_string(), code, json, "上传 --img 图片失败: ");
                }
            }
        }
        // 外链转存
        let mut external_map: Vec<(String, String)> = Vec::new();
        if rehost_external {
            for url in &rendered.external_images {
                match w::rehost_external_image(&client, url).await {
                    Ok(new_url) => external_map.push((url.clone(), new_url)),
                    Err(e) => {
                        let code = e.exit_code();
                        return write_json_err(&e.to_string(), code, json, "外链图片转存失败（未发帖）: ");
                    }
                }
            }
        }
        let form = match md_post::build_markdown_post_form(title, &rendered, &uploaded_local, &external_map, &extra_uploaded, topics) {
            Ok(f) => f, Err(e) => return write_json_err(&e, 2, json, ""),
        };
        match client.post_form(w::ENDPOINT_POST, &[], &form).await {
            Ok(res) => {
                record_write_sent(w::ENDPOINT_POST);
                let lid = res.get("link_id").or_else(|| res.get("linkid")).map(|v| match v { serde_json::Value::String(s) => s.clone(), other => other.to_string() }).unwrap_or_default();
                if json { println!("{}", serde_json::json!({"ok":true,"action":"post","link_id":lid,"result":res})); }
                else if !lid.is_empty() { println!("发布成功，帖子 ID: {}", lid); }
                else { println!("发布成功"); }
                ExitCode::SUCCESS
            }
            Err(e) => {
                if e.exit_code() != 5 && e.exit_code() != 6 { record_write_sent(xhh_cli::write_api::ENDPOINT_POST); }
                client_err_exit(e, json)
            }
        }
    }).await
}

type VoteCoinSpec<'a> = (&'a str, &'a str, &'a str, Result<Vec<(String, String)>, String>, bool, bool);

async fn run_vote_coin_cmd(cmd: &Command) -> ExitCode {
    use xhh_cli::write_api as w;
    let home = home_path();
    let (action, endpoint, link_id, form_res, yes, json): VoteCoinSpec = match cmd {
        Command::Vote { link_id, options, yes, json } => {
            match w::parse_opt_ids(options) {
                Ok(ids) => ("vote", w::ENDPOINT_VOTE, link_id.as_str(), w::vote_form(link_id, &ids), *yes, *json),
                Err(e) => ("vote", w::ENDPOINT_VOTE, link_id.as_str(), Err(e), *yes, *json),
            }
        }
        Command::Coin { link_id, undo, yes, json } => ("coin", w::ENDPOINT_COIN, link_id.as_str(), w::coin_form(link_id, !*undo), *yes, *json),
        _ => return ExitCode::from(1),
    };
    let form = match form_res {
        Ok(f) => f,
        Err(e) => return write_json_err(&e, 2, json, ""),
    };
    let preview_arr: Vec<serde_json::Value> = form.iter().map(|(k, v)| serde_json::json!([k, v])).collect();
    let preview_obj: serde_json::Map<String, serde_json::Value> = form.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect();
    if !yes {
        let preview = if action == "vote" { serde_json::Value::Object(preview_obj) } else { serde_json::Value::Array(preview_arr) };
        if json { println!("{}", serde_json::json!({"action":action,"dry_run":true,"ok":true,"link_id":link_id,"preview":preview,"msg":format!("{} 预览：加 --yes 才会发送", action)})); }
        else { println!("[预览 dry_run: true] 动作 {}（加 --yes 才会真正执行）: {}", action, serde_json::to_string(&preview).unwrap_or_default()); }
        return ExitCode::SUCCESS;
    }
    if let Some(ex) = check_write_gate(endpoint, json) { return ex; }
    let (_, client) = match load_login_client(&home, json) { Ok(v) => v, Err(c) => return c };
    match client.post_form(endpoint, &[], &form).await {
        Ok(res) => {
            record_write_sent(endpoint);
            if json { println!("{}", serde_json::json!({"action":action,"dry_run":false,"ok":true,"link_id":link_id,"result":res,"msg":"成功"})); }
            else { println!("{} 成功", action); }
            ExitCode::SUCCESS
        }
        Err(e) => { if e.exit_code() != 5 && e.exit_code() != 6 { record_write_sent(endpoint); } client_err_exit(e, json) },
    }
}

#[cfg(test)]
mod audit_time_tests {
    #[test]
    fn format_time_uses_local_timezone() {
        let ts: i64 = 1704067200;
        let expect = chrono::DateTime::from_timestamp(ts, 0).unwrap().with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string();
        assert_eq!(super::format_time(ts), expect);
    }
}
