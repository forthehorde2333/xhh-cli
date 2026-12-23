use std::process::ExitCode;

use xiaoheihe_search::api;
use xiaoheihe_search::auth;
use xiaoheihe_search::cli::{parse_args, Command, USAGE};
use xiaoheihe_search::client::Client;
use xiaoheihe_search::output::{human_limit, truncate_note, CommentsResult, SearchResult};
use xiaoheihe_search::store;

fn print_usage() {
    println!("{}", USAGE);
}

fn format_time(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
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
            println!("提示：写操作还需风控 cookie x_xhh_tokenid，可运行 xhh-search login token 补齐");
        }
    }
}

async fn run_login_cmd(cmd: xiaoheihe_search::cli::LoginCommand) -> ExitCode {
    use xiaoheihe_search::cli::LoginCommand;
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
                    if json { println!("{}", "{\"ok\":true,\"msg\":\"cookie 已导入\"}"); } else { println!("cookie 已导入并保存到 {}", xiaoheihe_search::cookie::cookie_store_path(&home).display().to_string()); }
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
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e}).to_string()); } else { eprintln!("发送失败: {}", e); }
                    ExitCode::from(1)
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
                if json { println!("{}", serde_json::json!({"ok":false,"msg":e}).to_string()); } else { eprintln!("登录失败: {}", e); }
                ExitCode::from(1)
            }
        },
        LoginCommand::Sms { json } => {
            let phone = auth::read_stdin_line("请输入手机号: ");
            let client = Client::new();
            if let Err(e) = auth::sms_send(&client, &phone).await {
                if json { println!("{}", serde_json::json!({"ok":false,"msg":e}).to_string()); } else { eprintln!("发送失败: {}", e); }
                return ExitCode::from(1);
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
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e}).to_string()); } else { eprintln!("登录失败: {}", e); }
                    ExitCode::from(1)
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
                    if json {
                        println!("{}", serde_json::json!({"ok":true,"msg":"两步验证成功，登录完成","cookie_count":jar.pairs.len()}).to_string());
                    } else {
                        println!("两步验证成功，登录完成");
                        print_status(&auth::login_status_local(&home), false);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    if json { println!("{}", serde_json::json!({"ok":false,"msg":e}).to_string()); } else { eprintln!("两步验证失败: {}", e); }
                    ExitCode::from(1)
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
    let wait_secs = if timeout_override > 0 { timeout_override } else { expire };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait_secs);
    loop {
        match auth::qr_poll_once(&client, &qr, "web").await {
            Ok(auth::QrPoll::Wait) | Ok(auth::QrPoll::Ready) => {
                if !json { eprint!("."); let _ = std::io::Write::flush(&mut std::io::stderr()); }
            }
            Ok(auth::QrPoll::Ok { pkey, profile }) => {
                let base = auth::build_login_cookie_base(&xiaoheihe_search::cookie::CookieJar::default(), &pkey, "");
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
                return ExitCode::from(1);
            }
            Ok(auth::QrPoll::Need2fa) => {
                let ck = client.cookie_header().unwrap_or("").to_string();
                let _ = auth::save_pending(home, &serde_json::json!({"kind":"2fa","cookies":ck}));
                eprintln!("\n检测到账号开启两步验证，请运行：xhh-search login 2fa <6位验证码>");
                return ExitCode::from(1);
            }
            Ok(auth::QrPoll::Expired) => {
                eprintln!("\n二维码已失效");
                return ExitCode::from(4);
            }
            Ok(auth::QrPoll::Cancelled(msg)) => {
                eprintln!("\n扫码登录已取消或二维码失效: {}", msg);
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
            return ExitCode::from(4);
        }
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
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
                println!("{}", xiaoheihe_search::cli::LOGIN_USAGE);
                ExitCode::SUCCESS
            }
            Command::Login(c) => run_login_cmd(c).await,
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
                use xiaoheihe_search::sign::generate_code;
                let vectors = [
                    ("/bbs/app/api/general/search/v1", 1700000000u64, "ABC123", "MPH4F94"),
                    ("/bbs/app/api/general/search/v1", 1700000000u64, "0123456789ABCDEF0123456789ABCDEF", "1GGFA18"),
                    ("/bbs/app/link/tree", 1700000000u64, "ABC123", "24TKK82"),
                ];
                let ok = vectors.iter().all(|(ep, ts, nonce, want)| generate_code(ep, *ts, nonce) == *want);
                if ok {
                    println!("[xhh-search] selftest OK");
                    ExitCode::SUCCESS
                } else {
                    eprintln!("[xhh-search] selftest FAILED");
                    ExitCode::from(1)
                }
            }
            Command::Check => {
                let home = store::xhh_home();
                println!("[xhh-search] check OK");
                println!("XHH_HOME = {}", home.display());
                ExitCode::SUCCESS
            }
            Command::Search { q, search_type, limit, offset, sort_filter, time_range, json } => {
                let client = Client::new();
                match api::search(&client, &q, &search_type, limit, offset, &sort_filter, &time_range).await {
                    Err(e) => {
                        eprintln!("接口/网络错误: {}", e);
                        ExitCode::from(1)
                    }
                    Ok(r) => {
                        let code = xiaoheihe_search::cli::search_exit_code(r.total);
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
                let client = Client::new();
                match api::comments(&client, &link_id, page, limit, &sort).await {
                    Err(e) => {
                        eprintln!("接口/网络错误: {}", e);
                        ExitCode::from(1)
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