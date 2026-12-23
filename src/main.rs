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

#[cfg(test)]
mod audit_time_tests {
    #[test]
    fn format_time_uses_local_timezone() {
        let ts: i64 = 1704067200;
        let expect = chrono::DateTime::from_timestamp(ts, 0).unwrap().with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string();
        assert_eq!(super::format_time(ts), expect);
    }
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
                    if json { println!("{}", "{\"ok\":true,\"msg\":\"cookie 已导入\"}"); } else { println!("cookie 已导入并保存到 {}", xhh_cli::cookie::cookie_store_path(&home).display().to_string()); }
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
                        println!("{}", serde_json::json!({"ok":true,"msg":format!("验证码已发送至 {}", masked)}).to_string());
                    } else {
                        println!("验证码已发送至 {}", masked);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()}).to_string()); } else { eprintln!("发送失败: {}", e); }
                    ExitCode::from(e.exit_code() as u8)
                }
            }
        }
        LoginCommand::Verify { phone, code, json } => match auth::sms_verify(&Client::new(), &home, &phone, &code).await {
            Ok((jar, profile)) => {
                let nick = profile.get("nickname").and_then(|n| n.as_str()).or_else(|| jar.get("nickname")).unwrap_or("未知");
                if json {
                    println!("{}", serde_json::json!({"ok":true,"msg":"登录成功","nickname":nick,"cookie_count":jar.pairs.len()}).to_string());
                } else {
                    println!("登录成功，昵称：{}，cookie 字段数 {}", nick, jar.pairs.len());
                    print_status(&auth::login_status_local(&home), false);
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()}).to_string()); } else { eprintln!("登录失败: {}", e); }
                ExitCode::from(e.exit_code() as u8)
            }
        },
        LoginCommand::Sms { json } => {
            let phone = auth::read_stdin_line("请输入手机号: ");
            let client = Client::new();
            if let Err(e) = auth::sms_send(&client, &phone).await {
                if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()}).to_string()); } else { eprintln!("发送失败: {}", e); }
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
                        println!("{}", serde_json::json!({"ok":true,"msg":"登录成功","nickname":nick,"cookie_count":jar.pairs.len()}).to_string());
                    } else {
                        println!("登录成功，昵称：{}，cookie 字段数 {}", nick, jar.pairs.len());
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()}).to_string()); } else { eprintln!("登录失败: {}", e); }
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
                        println!("{}", serde_json::json!({"ok":true,"msg":"两步验证成功，登录完成","cookie_count":jar.pairs.len()}).to_string());
                    } else {
                        println!("两步验证成功，登录完成");
                        print_status(&auth::login_status_local(&home), false);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()}).to_string()); } else { eprintln!("两步验证失败: {}", e); }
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
                        println!("{}", serde_json::json!({"ok":true,"msg":"已获取风控 cookie","has_x_xhh_tokenid":true,"has_user_pkey":jar.has_user_pkey()}).to_string());
                    } else {
                        println!("已获取风控 cookie 并保存（user_pkey 保持原状: {}）", jar.has_user_pkey());
                    }
                    ExitCode::SUCCESS
                }
                Ok(Err(e)) => {
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e}).to_string()); } else { eprintln!("{}", e); }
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
                let (jar, info) = auth::finalize_login_session(&client, home, &base, &profile).await;
                auth::clear_pending(home);
                if jar.has_user_pkey() {
                    let nick = info.get("nickname").or_else(|| info.get("profile").and_then(|p| p.get("nickname"))).and_then(|n| n.as_str()).unwrap_or("未知");
                    let hbid = info.get("heybox_id").or_else(|| info.get("account_detail").and_then(|d| d.get("userid"))).map(|v| match v { serde_json::Value::String(s) => s.clone(), o => o.to_string() }).unwrap_or_default();
                    if json {
                        println!("{}", serde_json::json!({"ok":true,"msg":"登录成功","nickname":nick,"heybox_id":hbid,"cookie_count":jar.pairs.len()}).to_string());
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
        println!("[预览 dry_run: true] 动作 {} —— 未发送任何写请求（加 --yes 才会真正执行）", r.action);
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
            println!("{}", serde_json::json!({"ok":false,"msg":msg,"exit_code":1}).to_string());
        } else {
            eprintln!("{}", msg);
        }
        return Err(ExitCode::from(1));
    }
    let client = Client::with_cookie_header(Some(jar.to_header())).with_persist(home);
    Ok((jar, client))
}

fn client_err_exit(e: xhh_cli::client::ClientError, json: bool) -> ExitCode {
    let code = e.exit_code();
    if json {
        println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":code}).to_string());
    } else {
        eprintln!("{}", e);
        if code == 5 { eprintln!("提示：先运行 xhh-cli login token 补风控 cookie 后再重试（写请求本工具不会自动重发）"); }
    }
    ExitCode::from(code as u8)
}

async fn run_write_cmd(cmd: &Command) -> ExitCode {
    use xhh_cli::write_api as w;
    let home = home_path();
    let json = match cmd {
        Command::Comment { json, .. } | Command::Like { json, .. } | Command::Fav { json, .. } | Command::LikeComment { json, .. } => *json,
        _ => false,
    };

    let (action, link_id_opt, comment_id_opt, form_res): (&str, Option<String>, Option<String>, Result<Vec<(String, String)>, String>) = match cmd {
        Command::Comment { link_id, text, reply, root, imgs, .. } => {
            ("comment", Some(link_id.clone()), None, w::comment_form(link_id, text, reply, root, imgs))
        }
        Command::Like { link_id, undo, .. } => {
            ("like", Some(link_id.clone()), None, Ok(w::favour_form(link_id, 1, !*undo, None)))
        }
        Command::Fav { link_id, undo, folder, .. } => {
            ("fav", Some(link_id.clone()), None, Ok(w::favour_form(link_id, 2, !*undo, folder.as_deref())))
        }
        Command::LikeComment { comment_id, link_id, .. } => {
            ("like-comment", link_id.clone(), Some(comment_id.clone()), Ok(w::comment_support_form(comment_id, link_id.as_deref())))
        }
        _ => return ExitCode::from(1),
    };
    let form = match form_res {
        Ok(f) => f,
        Err(msg) => {
            if json { println!("{}", serde_json::json!({"ok":false,"msg":msg,"exit_code":2}).to_string()); } else { eprintln!("{}", msg); }
            return ExitCode::from(2);
        }
    };
    let preview_pairs: Vec<serde_json::Value> = form.iter().map(|(k, v)| serde_json::json!([k, v])).collect();
    let preview_val = serde_json::Value::Array(preview_pairs);

    let yes = match cmd {
        Command::Comment { yes, .. } | Command::Like { yes, .. } | Command::Fav { yes, .. } | Command::LikeComment { yes, .. } => *yes,
        _ => false,
    };
    if !yes {
        let msg = format!("{} 预览：加 --yes 才会发送", action);
        print_write_result(&w::WriteResult { action: action.into(), dry_run: true, ok: true, link_id: link_id_opt.clone(), comment_id: comment_id_opt.clone(), preview: preview_val, msg }, json);
        return ExitCode::SUCCESS;
    }

    let (_jar, client) = match load_login_client(&home, json) {
        Ok(v) => v,
        Err(code) => return code,
    };

    let send_res = match action {
        "comment" => w::comment(&client, &form).await,
        "like" | "fav" => w::like_or_fav(&client, &form).await,
        _ => w::like_comment(&client, &form).await,
    };

    match send_res {
        Ok(val) => {
            let cid = val.get("comment_id").or_else(|| val.get("commentid")).or_else(|| val.get("id"))
                .map(|v| match v { serde_json::Value::String(s) => s.clone(), o => o.to_string() });
            let msg = val.get("msg").and_then(|m| m.as_str()).unwrap_or("成功");
            print_write_result(&w::WriteResult { action: action.into(), dry_run: false, ok: true, link_id: link_id_opt, comment_id: cid.or(comment_id_opt), preview: serde_json::Value::Null, msg: msg.to_string() }, json);
            ExitCode::SUCCESS
        }
        Err(e) => client_err_exit(e, json),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{}", e.message);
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
            Command::Post { .. } => run_post_cmd(&cmd).await,
            Command::Vote { .. } | Command::Coin { .. } => run_vote_coin_cmd(&cmd).await,
            Command::Logout { all, json } => {
                match auth::logout_local(&home_path(), all) {
                    Ok(()) => {
                        if json { println!("{}", "{\"ok\":true,\"msg\":\"已清除本机登录 cookie\"}"); } else { println!("已清除本机登录 cookie{}\n（仅清除本地保存，不影响服务端会话）", if all { "（含风控 token 与待验证状态）" } else { "（保留风控 token）" }); }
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
                println!("XHH_HOME = {}", home.display());
                ExitCode::SUCCESS
            }
            Command::Search { q, search_type, limit, offset, sort_filter, time_range, json } => {
                let client = Client::with_local_cookie_header(&home_path());
                match api::search(&client, &q, &search_type, limit, offset, &sort_filter, &time_range).await {
                    Err(e) => {
                        if json { println!("{}", serde_json::json!({"ok":false,"msg":e.to_string(),"exit_code":e.exit_code()})); }
                        eprintln!("接口/网络错误: {}", e);
                        ExitCode::from(e.exit_code() as u8)
                    }
                    Ok(r) => {
                        let code = xhh_cli::cli::search_exit_code(r.total);
                        if code != 0 {
                            eprintln!("没有结果，换个更短的词试试");
                            return ExitCode::from(code);
                        }
                        let dir = store::save_search(&r, &q);
                        match dir {
                            Err(e) => { eprintln!("落盘失败: {}", e); ExitCode::from(1) }
                            Ok(dir) => {
                                if json {
                                    println!("{}", serde_json::to_string(&r).unwrap_or_default());
                                } else {
                                    print_search_human(&r, &dir);
                                }
                                ExitCode::SUCCESS
                            }
                        }
                    }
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
    let (paths, yes, json) = match cmd {
        Command::Upload { paths, yes, json } => (paths, *yes, *json),
        _ => return ExitCode::from(2),
    };
    let mut info = Vec::new();
    for p in paths {
        let mime = match w::image_mime(p) {
            Ok(m) => m,
            Err(e) => { if json { println!("{}", serde_json::json!({"ok":false,"msg":e,"exit_code":2})); } else { eprintln!("{}", e); } return ExitCode::from(2); }
        };
        let bytes = match std::fs::read(p) {
            Ok(b) => b,
            Err(e) => { let msg = format!("读取图片失败 {}: {}", p.display(), e); if json { println!("{}", serde_json::json!({"ok":false,"msg":msg,"exit_code":2})); } else { eprintln!("{}", msg); } return ExitCode::from(2); }
        };
        let (width, height) = w::image_dimensions(&bytes);
        info.push((p.clone(), serde_json::json!({
            "path": p.display().to_string(), "name": p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
            "bytes": bytes.len(), "width": width, "height": height, "mimetype": mime
        })));
    }
    if !yes {
        if json {
            println!("{}", serde_json::json!({"action":"upload","dry_run":true,"ok":true,"images":info.iter().map(|(_, j)| j.clone()).collect::<Vec<_>>(),"msg":"upload 预览：加 --yes 才会上传"}));
        } else {
            println!("[预览 dry_run: true] 将上传 {} 张图片（加 --yes 才会真正上传）：", info.len());
            for (_, j) in &info {
                println!("- {} ({}x{}, {} B, {})", j["path"].as_str().unwrap_or(""), j["width"], j["height"], j["bytes"], j["mimetype"].as_str().unwrap_or(""));
            }
        }
        return ExitCode::SUCCESS;
    }
    let home = home_path();
    let (_, client) = match load_login_client(&home, json) { Ok(v) => v, Err(c) => return c };
    let path_list: Vec<std::path::PathBuf> = paths.iter().map(|p| (*p).clone()).collect();
    match w::upload_images(&client, &path_list).await {
        Ok(urls) => {
            if json {
                println!("{}", serde_json::json!({"ok":true,"action":"upload","urls":urls}));
            } else {
                for u in &urls { println!("{}", u); }
            }
            ExitCode::SUCCESS
        }
        Err(msg) => {
            let is_captcha = msg.is_captcha();
            if json {
                println!("{}", serde_json::json!({"ok":false,"msg":xhh_cli::cookie::redact_secrets(&msg.to_string()),"exit_code": if is_captcha {5} else {1}}));
            } else {
                eprintln!("{}", xhh_cli::cookie::redact_secrets(&msg.to_string()));
                if is_captcha { eprintln!("提示：先运行 xhh-cli login token 补风控 cookie 后再重试"); }
            }
            ExitCode::from(if is_captcha { 5 } else { 1 })
        }
    }
}

async fn run_limits_cmd(json: bool) -> ExitCode {
    let home = home_path();
    let (_, client) = match load_login_client(&home, json) { Ok(v) => v, Err(c) => return c };
    match xhh_cli::write_api::get_post_limits(&client).await {
        Ok(res) => {
            if json { println!("{}", serde_json::json!({"ok":true,"limits":res})); }
            else { println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default()); }
            ExitCode::SUCCESS
        }
        Err(e) => client_err_exit(e, json),
    }
}

async fn run_post_cmd(cmd: &Command) -> ExitCode {
    use xhh_cli::write_api as w;
    let (title, text, topics, imgs, _link_tag, yes, json) = match cmd {
        Command::Post { title, text, topics, imgs, link_tag, yes, json } => (title, text, topics, imgs, link_tag, *yes, *json),
        _ => return ExitCode::from(2),
    };
    if title.trim().is_empty() || text.trim().is_empty() {
        let msg = "帖子标题和正文不能为空";
        if json { println!("{}", serde_json::json!({"ok":false,"msg":msg,"exit_code":2})); } else { eprintln!("{}", msg); }
        return ExitCode::from(2);
    }
    if let Err(e) = w::parse_topic_ids(topics) {
        if json { println!("{}", serde_json::json!({"ok":false,"msg":e,"exit_code":2})); } else { eprintln!("{}", e); }
        return ExitCode::from(2);
    }
    // 先本地校验图片存在与格式（dry-run 也校验，不联网）
    let mut local_info = Vec::new();
    for p in imgs {
        if let Err(e) = w::image_mime(p) { eprintln!("{}", e); return ExitCode::from(2); }
        match std::fs::read(p) {
            Ok(b) => { let (width, height) = w::image_dimensions(&b); local_info.push((p.clone(), width, height)); }
            Err(e) => { eprintln!("读取图片失败 {}: {}", p.display(), e); return ExitCode::from(2); }
        }
    }
    if !yes {
        let placeholder_urls: Vec<(String, u32, u32)> = local_info.iter().map(|(p, w, h)| (format!("待上传:{}", p.display()), *w, *h)).collect();
        let form = w::post_form_payload(title, text, topics, &placeholder_urls).unwrap_or_default();
        let form_obj: serde_json::Map<String, serde_json::Value> = form.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect();
        if json {
            println!("{}", serde_json::json!({
                "action":"post", "dry_run":true, "ok":true, "title":title, "link_tag":"27",
                "preview": form_obj,
                "local_images":imgs.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                "msg":"post 预览（未查询 limits、未上传图片；preview 即待发送 form 字段，图片 url 待上传后填入）：加 --yes 才会实发"
            }));
        } else {
            println!("[预览 dry_run: true] 加 --yes 后流程：查 limits → 上传 {} 张图 → 发布图文帖", imgs.len());
            println!("标题: {} (link_tag=27)", title);
            println!("字数: {} | 话题: {}", text.chars().count(), form_obj.get("topic_ids").and_then(|v| v.as_str()).unwrap_or(""));
            println!("正文预览: {}", form_obj.get("desc").and_then(|v| v.as_str()).unwrap_or(""));
            for (p, _, _) in &local_info { println!("待上传本地图: {}", p.display()); }
        }
        return ExitCode::SUCCESS;
    }
    // 实发前再次用 post_form_payload 校验非空与 topic 合法性
    if let Err(e) = w::post_form_payload(title, text, topics, &[]) {
        eprintln!("{}", e);
        return ExitCode::from(2);
    }
    let home = home_path();
    let (_, client) = match load_login_client(&home, json) { Ok(v) => v, Err(c) => return c };
    match w::get_post_limits(&client).await {
        Ok(lim) => {
            if let Err(msg) = w::check_post_limits(&lim, title, text, imgs.len()) {
                if json { println!("{}", serde_json::json!({"ok":false,"msg":msg,"exit_code":1})); } else { eprintln!("发帖限额校验未通过：{}", msg); }
                return ExitCode::from(1);
            }
        }
        Err(e) => return client_err_exit(e, json),
    }
    let path_list: Vec<std::path::PathBuf> = local_info.iter().map(|(p, _, _)| p.clone()).collect();
    let urls = match w::upload_images(&client, &path_list).await {
        Ok(u) => u,
        Err(msg) => {
            let clean = xhh_cli::cookie::redact_secrets(&msg.to_string());
            let code = if msg.is_captcha() { 5 } else { 1 };
            if json { println!("{}", serde_json::json!({"ok":false,"msg":clean,"exit_code":code})); } else { eprintln!("{}", clean); }
            return ExitCode::from(code);
        }
    };
    let uploaded: Vec<(String, u32, u32)> = urls.into_iter().enumerate().map(|(i, u)| (u, local_info[i].1, local_info[i].2)).collect();
    let form = match w::post_form_payload(title, text, topics, &uploaded) {
        Ok(f) => f,
        Err(e) => { eprintln!("{}", e); return ExitCode::from(2); }
    };
    match client.post_form("/bbs/app/api/link/post", &[], &form).await {
        Ok(res) => {
            let lid = res.get("link_id").or_else(|| res.get("linkid")).map(|v| match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            }).unwrap_or_default();
            if json { println!("{}", serde_json::json!({"ok":true,"action":"post","link_id":lid,"result":res})); }
            else if !lid.is_empty() { println!("发布成功，帖子 ID: {}", lid); }
            else { println!("发布成功"); }
            ExitCode::SUCCESS
        }
        Err(e) => client_err_exit(e, json),
    }
}

async fn run_vote_coin_cmd(cmd: &Command) -> ExitCode {
    use xhh_cli::write_api as w;
    let home = home_path();
    let (action, link_id, form_res, yes, json) = match cmd {
        Command::Vote { link_id, options, yes, json } => {
            let form = w::parse_opt_ids(options).and_then(|ids| w::vote_form(link_id, &ids));
            ("vote", link_id.clone(), form, *yes, *json)
        }
        Command::Coin { link_id, undo, yes, json } => {
            ("coin", link_id.clone(), w::coin_form(link_id, !*undo), *yes, *json)
        }
        _ => return ExitCode::from(2),
    };
    let form = match form_res { Ok(f) => f, Err(e) => { eprintln!("{}", e); return ExitCode::from(2); } };
    if !yes {
        let preview: serde_json::Value = serde_json::Value::Object(form.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect());
        if json {
            println!("{}", serde_json::json!({"action":action,"dry_run":true,"ok":true,"link_id":link_id,"preview":preview,"msg":format!("{} 预览：加 --yes 才会发送", action)}));
        } else {
            println!("[预览 dry_run: true] 动作 {}（加 --yes 才会真正执行）: {}", action, serde_json::to_string(&preview).unwrap_or_default());
        }
        return ExitCode::SUCCESS;
    }
    let (_, client) = match load_login_client(&home, json) { Ok(v) => v, Err(c) => return c };
    let endpoint = if action == "vote" { "/bbs/app/link/vote" } else { "/bbs/app/profile/award/link" };
    match client.post_form(endpoint, &[], &form).await {
        Ok(res) => {
            if json { println!("{}", serde_json::json!({"action":action,"dry_run":false,"ok":true,"link_id":link_id,"result":res,"msg":"成功"})); }
            else { println!("{} 成功", action); }
            ExitCode::SUCCESS
        }
        Err(e) => client_err_exit(e, json),
    }
}
