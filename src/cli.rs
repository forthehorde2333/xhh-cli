//! CLI argument parsing for xhh-cli.

#[derive(Debug, Clone, PartialEq)]
pub struct ArgError {
    pub code: i32,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Vote { link_id: String, options: String, yes: bool, json: bool },
    Coin { link_id: String, undo: bool, yes: bool, json: bool },
    Limits { json: bool },
    Games { offset: u32, limit: u32, json: bool },
    Review { appid: String, limit: u32, offset: u32, json: bool },
    GameDetail { appid: String, json: bool },
    Read { link_id: String, with_comments: bool, comment_top: u32, json: bool },
    MdRender { file: std::path::PathBuf, json: bool },
    Mcp { allow_write: bool },
    Post { title: String, text: Option<String>, md_file: Option<std::path::PathBuf>, markdown: bool, rehost_external: bool, topics: Vec<String>, imgs: Vec<std::path::PathBuf>, yes: bool, json: bool },
    Upload { paths: Vec<std::path::PathBuf>, yes: bool, json: bool },
    Search {
        q: String,
        search_type: String,
        limit: u32,
        offset: u32,
        sort_filter: String,
        time_range: String,
        json: bool,
        with_comments: bool,
        comment_top: u32,
    },
    Comments {
        link_id: String,
        page: u32,
        limit: u32,
        sort: String,
        json: bool,
    },
    Comment { link_id: String, text: String, reply: String, root: String, imgs: Vec<String>, yes: bool, json: bool },
    Like { link_id: String, undo: bool, yes: bool, json: bool },
    Fav { link_id: String, undo: bool, folder: Option<String>, yes: bool, json: bool },
    LikeComment { comment_id: String, link_id: Option<String>, yes: bool, json: bool },
    Login(LoginCommand),
    Logout { all: bool, json: bool },
    Check,
    Selftest,
    Help,
    LoginHelp,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LoginCommand {
    Qr { timeout: u64, json: bool },
    Send { phone: String, json: bool },
    Verify { phone: String, code: String, json: bool },
    Sms { json: bool },
    TwoFa { code: String, json: bool },
    Token { json: bool },
    Status { json: bool },
    ImportCookie { cookie: Option<String>, stdin: bool, json: bool },
}

/// Exit code for a completed search: 4 when there are zero results, otherwise 0.
pub fn search_exit_code(total: usize) -> u8 {
    if total == 0 { 4 } else { 0 }
}

pub const USAGE: &str = "用法:\n  xhh-cli search <关键词> [--type link|game|user|general] [--limit N] [--offset N] [--sort-filter S] [--time-range S] [--json]\n  xhh-cli comments <link_id> [--page N] [--limit N] [--sort hot|new] [--json]\n  xhh-cli login <qr|send|verify|sms|2fa|status|import-cookie>（见 xhh-cli login --help）\n  xhh-cli logout [--all] [--json]\n  xhh-cli comment <link_id> --text 内容 [--reply ID] [--root ID] [--img URL]... [--yes] [--json]\n  xhh-cli like <link_id> [--undo] [--yes] [--json]\n  xhh-cli fav <link_id> [--undo] [--folder ID] [--yes] [--json]\n  xhh-cli like-comment <comment_id> [--link <link_id>] [--yes] [--json]  （不支持取消）\n  xhh-cli upload <图片路径>... [--yes] [--json]\n  xhh-cli limits [--json]\n  xhh-cli vote <link_id> --options id1,id2 [--yes] [--json]\n  xhh-cli coin <link_id> [--undo] [--yes] [--json]\n  xhh-cli post --title 标题 --text 正文 [--topic ID]... [--img 本地图]... [--yes] [--json]\n  xhh-cli check\n  xhh-cli --selftest\n";

pub const LOGIN_USAGE: &str = "登录与凭据命令:\n  xhh-cli login qr [--timeout <秒>] [--json]              扫码登录（终端二维码 + 链接）\n  xhh-cli login send <手机号> [--json]                     发送短信验证码\n  xhh-cli login verify <手机号> <验证码> [--json]          短信验证码登录\n  xhh-cli login sms [--json]                               交互式短信登录（隐藏输入验证码）\n  xhh-cli login 2fa <验证码> [--json]                      两步验证（need_google_check 后继续）\n  xhh-cli login token [--json]                             用本机 Chrome/Edge 补风控 cookie x_xhh_tokenid\n  xhh-cli login status [--json]                            查看当前登录状态\n  xhh-cli login import-cookie [--stdin] [cookie串] [--json] 导入 cookie 字符串\n  xhh-cli logout [--all] [--json]                          清除本机登录 cookie（默认保留风控 token，--all 全清）\n";

fn err(msg: &str) -> ArgError {
    ArgError { code: 2, message: msg.to_string() }
}

fn parse_u32(flag: &str, v: Option<&String>) -> Result<u32, ArgError> {
    let s = v.filter(|x| !x.starts_with("--")).ok_or_else(|| err(&format!("{} 缺少参数值", flag)))?;
    s.parse::<u32>().map_err(|_| err(&format!("{} 需要非负整数，收到 {}", flag, s)))
}

fn parse_login_args(args: &[String]) -> Result<Command, ArgError> {
    if args.is_empty() {
        return Ok(Command::LoginHelp);
    }
    let sub = args[0].as_str();
    let rest = &args[1..];
    let flag_json = |args: &[String]| args.iter().any(|a| a == "--json");
    match sub {
        "--help" | "-h" | "help" => Ok(Command::LoginHelp),
        "qr" => {
            let mut timeout: u64 = 0;
            let mut json = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--timeout" => { i += 1; timeout = parse_u32("--timeout", rest.get(i))? as u64; }
                    "--json" => json = true,
                    "--help" | "-h" => return Ok(Command::LoginHelp),
                    other => return Err(err(&format!("未知参数 {}", other))),
                }
                i += 1;
            }
            Ok(Command::Login(LoginCommand::Qr { timeout, json }))
        }
        "send" => {
            let mut phone: Option<String> = None;
            let mut json = false;
            for a in rest {
                if a == "--json" { json = true; }
                else if a.starts_with("--") { return Err(err(&format!("未知参数 {}", a))); }
                else if phone.is_none() { phone = Some(a.clone()); }
                else { return Err(err(&format!("多余参数 {}", a))); }
            }
            let phone = phone.ok_or_else(|| err("login send 需要 <手机号>"))?;
            Ok(Command::Login(LoginCommand::Send { phone, json }))
        }
        "verify" => {
            let mut pos: Vec<String> = Vec::new();
            let mut json = false;
            for a in rest {
                if a == "--json" { json = true; }
                else if a.starts_with("--") { return Err(err(&format!("未知参数 {}", a))); }
                else { pos.push(a.clone()); }
            }
            if pos.len() != 2 {
                return Err(err("login verify 需要 <手机号> 和 <验证码> 两个参数"));
            }
            Ok(Command::Login(LoginCommand::Verify { phone: pos[0].clone(), code: pos[1].clone(), json }))
        }
        "sms" => {
            for a in rest { if a != "--json" { return Err(err(&format!("未知参数 {}", a))); } }
            Ok(Command::Login(LoginCommand::Sms { json: flag_json(rest) }))
        }
        "2fa" => {
            let mut code: Option<String> = None;
            let mut json = false;
            for a in rest {
                if a == "--json" { json = true; }
                else if a.starts_with("--") { return Err(err(&format!("未知参数 {}", a))); }
                else if code.is_none() { code = Some(a.clone()); }
                else { return Err(err(&format!("多余参数 {}", a))); }
            }
            Ok(Command::Login(LoginCommand::TwoFa { code: code.ok_or_else(|| err("login 2fa 需要 <验证码>"))?, json }))
        }
        "token" => {
            for a in rest { if a != "--json" { return Err(err(&format!("未知参数 {}", a))); } }
            Ok(Command::Login(LoginCommand::Token { json: flag_json(rest) }))
        }
        "status" => {
            for a in rest { if a != "--json" { return Err(err(&format!("未知参数 {}", a))); } }
            Ok(Command::Login(LoginCommand::Status { json: flag_json(rest) }))
        }
        "import-cookie" => {
            let mut cookie: Option<String> = None;
            let mut stdin_flag = false;
            let mut json = false;
            for a in rest {
                match a.as_str() {
                    "--stdin" => stdin_flag = true,
                    "--json" => json = true,
                    other if other.starts_with("--") => return Err(err(&format!("未知参数 {}", other))),
                    other => { if cookie.is_none() { cookie = Some(other.to_string()); } else { return Err(err(&format!("多余参数 {}", other))); } }
                }
            }
            if stdin_flag && cookie.is_some() {
                return Err(err("import-cookie 不能同时指定位置 cookie 参数和 --stdin"));
            }
            if !stdin_flag && cookie.is_none() {
                return Err(err("import-cookie 需要提供 <cookie串> 或使用 --stdin 从标准输入读取"));
            }
            Ok(Command::Login(LoginCommand::ImportCookie { cookie, stdin: stdin_flag, json }))
        }
        other => Err(err(&format!("未知 login 子命令 {}，运行 xhh-cli login --help 查看用法", other))),
    }
}

fn validate_digits_cli(field: &str, val: &str) -> Result<(), ArgError> {
    if val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit()) {
        return Err(err(&format!("{} 必须是纯数字 ID，收到 {}", field, val)));
    }
    Ok(())
}

fn parse_interact_args(args: &[String]) -> Result<Command, ArgError> {
    let cmd_name = args[0].as_str();
    let mut pos: Vec<String> = Vec::new();
    let mut text: Option<String> = None;
    let mut reply: Option<String> = None;
    let mut root: Option<String> = None;
    let mut imgs: Vec<String> = Vec::new();
    let mut folder: Option<String> = None;
    let mut link: Option<String> = None;
    let mut undo = false;
    let mut yes = false;
    let mut json = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--text" if cmd_name == "comment" => { i += 1; text = Some(args.get(i).ok_or_else(|| err("--text 缺少参数值"))?.clone()); }
            "--reply" if cmd_name == "comment" => { i += 1; reply = Some(args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--reply 缺少参数值"))?.clone()); }
            "--root" if cmd_name == "comment" => { i += 1; root = Some(args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--root 缺少参数值"))?.clone()); }
            "--img" if cmd_name == "comment" => { i += 1; imgs.push(args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--img 缺少参数值"))?.clone()); }
            "--folder" if cmd_name == "fav" => { i += 1; folder = Some(args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--folder 缺少参数值"))?.clone()); }
            "--link" if cmd_name == "like-comment" => { i += 1; link = Some(args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--link 缺少参数值"))?.clone()); }
            "--undo" if matches!(cmd_name, "like" | "fav") => undo = true,
            "--undo" if cmd_name == "like-comment" => return Err(err("评论点赞（like-comment）暂不支持取消")),
            "--yes" => yes = true,
            "--json" => json = true,
            other if other.starts_with("--") => return Err(err(&format!("未知参数 {}（命令 {}）", other, cmd_name))),
            other => pos.push(other.to_string()),
        }
        i += 1;
    }
    if pos.len() != 1 {
        return Err(err(&format!("{} 需要一个位置 ID 参数", cmd_name)));
    }
    validate_digits_cli(if cmd_name == "like-comment" { "comment_id" } else { "link_id" }, &pos[0])?;
    match cmd_name {
        "comment" => {
            let t = text.ok_or_else(|| err("comment 需要 --text <内容>"))?;
            let reply_v = reply.unwrap_or_else(|| "-1".into());
            let root_v = root.unwrap_or_else(|| "-1".into());
            crate::write_api::comment_form(&pos[0], &t, &reply_v, &root_v, &imgs).map_err(|e| err(&e))?;
            Ok(Command::Comment { link_id: pos[0].clone(), text: t, reply: reply_v, root: root_v, imgs, yes, json })
        }
        "like" => Ok(Command::Like { link_id: pos[0].clone(), undo, yes, json }),
        "fav" => {
            if let Some(ref f) = folder { validate_digits_cli("folder_id", f)?; }
            Ok(Command::Fav { link_id: pos[0].clone(), undo, folder, yes, json })
        }
        "like-comment" => {
            if let Some(ref l) = link { validate_digits_cli("link_id", l)?; }
            Ok(Command::LikeComment { comment_id: pos[0].clone(), link_id: link, yes, json })
        }
        _ => unreachable!(),
    }
}

pub fn parse_args(args: &[String]) -> Result<Command, ArgError> {
    if args.is_empty() {
        return Ok(Command::Help);
    }
    match args[0].as_str() {
        "--selftest" => return Ok(Command::Selftest),
        "check" => return Ok(Command::Check),
        "--help" | "-h" | "help" => return Ok(Command::Help),
        "login" => return parse_login_args(&args[1..]),
        "comment" | "like" | "fav" | "like-comment" => return parse_interact_args(args),
        "logout" => {
            let mut all = false;
            let mut json = false;
            for a in &args[1..] {
                match a.as_str() {
                    "--all" => all = true,
                    "--json" => json = true,
                    "--help" | "-h" => return Ok(Command::LoginHelp),
                    other => return Err(err(&format!("未知参数 {}", other))),
                }
            }
            return Ok(Command::Logout { all, json });
        }
        _ => {}
    }
    match args[0].as_str() {
        "games" => {
            let mut limit: u32 = 20;
            let mut offset: u32 = 0;
            let mut json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--limit" => { i += 1; limit = parse_u32("--limit", args.get(i))?; }
                    "--offset" => { i += 1; offset = parse_u32("--offset", args.get(i))?; }
                    "--json" => json = true,
                    other => return Err(err(&format!("未知参数 {}", other))),
                }
                i += 1;
            }
            Ok(Command::Games { offset, limit: limit.min(50), json })
        }
        "review" => {
            let mut pos_appid: Option<String> = None;
            let mut flag_appid: Option<String> = None;
            let mut limit: u32 = 20;
            let mut offset: u32 = 0;
            let mut json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--game" => {
                        i += 1;
                        let v = args.get(i).ok_or_else(|| err("--game 缺少参数值"))?;
                        if v.starts_with("--") { return Err(err("--game 缺少参数值")); }
                        flag_appid = Some(v.clone());
                    }
                    "--limit" => { i += 1; limit = parse_u32("--limit", args.get(i))?; }
                    "--offset" => { i += 1; offset = parse_u32("--offset", args.get(i))?; }
                    "--json" => json = true,
                    other if other.starts_with("--") => return Err(err(&format!("未知参数 {}", other))),
                    other => {
                        if pos_appid.is_none() { pos_appid = Some(other.to_string()); }
                        else { return Err(err(&format!("多余参数 {}", other))); }
                    }
                }
                i += 1;
            }
            if pos_appid.is_some() && flag_appid.is_some() {
                return Err(err("review 的位置参数 appid 与 --game 不能同时传入"));
            }
            let appid = pos_appid.or(flag_appid).ok_or_else(|| err("review 需要 <appid> 或 --game <appid>"))?;
            if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) {
                return Err(err(&format!("appid 必须为非空纯数字，收到 {}", appid)));
            }
            Ok(Command::Review { appid, limit: limit.min(50), offset, json })
        }
        "mcp" => {
            let mut allow_write = false;
            let mut read_only = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--allow-write" => allow_write = true,
                    "--read-only" => read_only = true,
                    other => return Err(err(&format!("未知参数 {}", other))),
                }
                i += 1;
            }
            Ok(Command::Mcp { allow_write: allow_write && !read_only })
        }
        "md-render" => {
            let mut file: Option<std::path::PathBuf> = None;
            let mut json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--file" => { i += 1; file = Some(std::path::PathBuf::from(args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--file 缺少路径"))?)); }
                    "--json" => json = true,
                    other => return Err(err(&format!("未知参数 {}", other))),
                }
                i += 1;
            }
            let file = file.ok_or_else(|| err("md-render 需要 --file <markdown 文件>"))?;
            Ok(Command::MdRender { file, json })
        }
        "read" => {
            let mut input: Option<String> = None;
            let mut with_comments = false;
            let mut comment_top: u32 = 3;
            let mut json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--with-comments" => with_comments = true,
                    "--comment-top" => { i += 1; comment_top = parse_u32("--comment-top", args.get(i))?.clamp(1, 5); }
                    "--json" => json = true,
                    other if other.starts_with("--") => return Err(err(&format!("未知参数 {}", other))),
                    other => {
                        if input.is_none() { input = Some(other.to_string()); }
                        else { return Err(err(&format!("多余参数 {}", other))); }
                    }
                }
                i += 1;
            }
            let input = input.ok_or_else(|| err("read 需要 <link_id 或分享链接>"))?;
            let link_id = crate::post_content::extract_link_id(&input).map_err(|e| err(&e))?;
            Ok(Command::Read { link_id, with_comments, comment_top, json })
        }
        "game-detail" => {
            let mut appid: Option<String> = None;
            let mut json = false;
            for a in &args[1..] {
                match a.as_str() {
                    "--json" => json = true,
                    other if other.starts_with("--") => return Err(err(&format!("未知参数 {}", other))),
                    other => {
                        if appid.is_none() { appid = Some(other.to_string()); }
                        else { return Err(err(&format!("多余参数 {}", other))); }
                    }
                }
            }
            let appid = appid.ok_or_else(|| err("game-detail 需要 <appid>"))?;
            if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) {
                return Err(err(&format!("appid 必须为非空纯数字，收到 {}", appid)));
            }
            Ok(Command::GameDetail { appid, json })
        }
        "search" => {
            let mut q: Option<String> = None;
            let mut search_type = "link".to_string();
            let mut limit: u32 = 20;
            let mut offset: u32 = 0;
            let mut sort_filter = String::new();
            let mut time_range = String::new();
            let mut json = false;
            let mut with_comments = false;
            let mut comment_top: u32 = 3;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--type" => {
                        i += 1;
                        let v = args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--type 缺少参数值"))?;
                        if !matches!(v.as_str(), "link" | "game" | "user" | "general") {
                            return Err(err(&format!("--type 只能是 link|game|user|general，收到 {}", v)));
                        }
                        search_type = v.clone();
                    }
                    "--limit" => { i += 1; limit = parse_u32("--limit", args.get(i))?; }
                    "--offset" => { i += 1; offset = parse_u32("--offset", args.get(i))?; }
                    "--sort-filter" => {
                        i += 1;
                        let v = args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--sort-filter 缺少参数值"))?;
                        sort_filter = v.clone();
                    }
                    "--time-range" => {
                        i += 1;
                        let v = args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--time-range 缺少参数值"))?;
                        time_range = v.clone();
                    }
                    "--json" => json = true,
                    "--with-comments" => with_comments = true,
                    "--comment-top" => { i += 1; comment_top = parse_u32("--comment-top", args.get(i))?.clamp(1, 5); },
                    other if other.starts_with("--") => return Err(err(&format!("未知参数 {}", other))),
                    other => {
                        if q.is_none() { q = Some(other.to_string()); }
                        else { return Err(err(&format!("多余参数 {}", other))); }
                    }
                }
                i += 1;
            }
            let q = q.ok_or_else(|| err(&format!("search 需要 <关键词>\n\n{}", USAGE)))?;
            Ok(Command::Search { q, search_type, limit, offset, sort_filter, time_range, json, with_comments, comment_top })
        }
        "comments" => {
            let mut link_id: Option<String> = None;
            let mut page: u32 = 1;
            let mut limit: u32 = 20;
            let mut sort = "hot".to_string();
            let mut json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--page" => { i += 1; page = parse_u32("--page", args.get(i))?; }
                    "--limit" => { i += 1; limit = parse_u32("--limit", args.get(i))?; }
                    "--sort" => {
                        i += 1;
                        let v = args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--sort 缺少参数值"))?;
                        if !matches!(v.as_str(), "hot" | "new") {
                            return Err(err(&format!("--sort 只能是 hot|new，收到 {}", v)));
                        }
                        sort = v.clone();
                    }
                    "--json" => json = true,
                    other if other.starts_with("--") => return Err(err(&format!("未知参数 {}", other))),
                    other => {
                        if link_id.is_none() { link_id = Some(other.to_string()); }
                        else { return Err(err(&format!("多余参数 {}", other))); }
                    }
                }
                i += 1;
            }
            let link_id = link_id.ok_or_else(|| err(&format!("comments 需要 <link_id>\n\n{}", USAGE)))?;
            Ok(Command::Comments { link_id, page, limit, sort, json })
        }
        "upload" => {
            let mut paths = Vec::new();
            let mut yes = false;
            let mut json = false;
            for a in &args[1..] {
                match a.as_str() {
                    "--yes" => yes = true,
                    "--json" => json = true,
                    other if other.starts_with("--") => return Err(err(&format!("未知参数 {}", other))),
                    p => paths.push(std::path::PathBuf::from(p)),
                }
            }
            if paths.is_empty() { return Err(err("upload 至少需要 1 张图片路径")); }
            Ok(Command::Upload { paths, yes, json })
        }
        "limits" => {
            let mut json = false;
            for a in &args[1..] {
                if a == "--json" { json = true; }
                else { return Err(err(&format!("未知参数 {}", a))); }
            }
            Ok(Command::Limits { json })
        }
        "post" => {
            let mut title: Option<String> = None;
            let mut text: Option<String> = None;
            let mut topics: Vec<String> = Vec::new();
            let mut imgs: Vec<std::path::PathBuf> = Vec::new();
            let mut md_file: Option<std::path::PathBuf> = None;
            let mut markdown = false;
            let mut rehost_external = false;
            let mut yes = false;
            let mut json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--title" => { i += 1; title = Some(args.get(i).ok_or_else(|| err("--title 缺少值"))?.clone()); }
                    "--text" => { i += 1; text = Some(args.get(i).ok_or_else(|| err("--text 缺少值"))?.clone()); }
                    "--markdown" => markdown = true,
                    "--rehost-external" => rehost_external = true,
                    "--md-file" => { i += 1; md_file = Some(std::path::PathBuf::from(args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--md-file 缺少值"))?)); }
                    "--topic" => { i += 1; topics.push(args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--topic 缺少值"))?.clone()); }
                    "--img" => { i += 1; imgs.push(std::path::PathBuf::from(args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--img 缺少值"))?)); }
                    "--link-tag" => return Err(err("link_tag 已固定为 27（社区），不支持 --link-tag 自定义")),
                    "--yes" => yes = true,
                    "--json" => json = true,
                    other => return Err(err(&format!("未知参数 {}", other))),
                }
                i += 1;
            }
            let title = title.ok_or_else(|| err("post 需要 --title"))?;
            if text.is_some() == md_file.is_some() {
                return Err(err("--text 与 --md-file 必须且只能提供一个"));
            }
            Ok(Command::Post { title, text, md_file, markdown, rehost_external, topics, imgs, yes, json })
        }
        "vote" => {
            let mut link_id: Option<String> = None;
            let mut options: Option<String> = None;
            let mut yes = false;
            let mut json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--options" => { i += 1; options = Some(args.get(i).filter(|v| !v.starts_with("--")).ok_or_else(|| err("--options 缺少值"))?.clone()); }
                    "--yes" => yes = true,
                    "--json" => json = true,
                    other if other.starts_with("--") => return Err(err(&format!("未知参数 {}", other))),
                    p => { if link_id.is_none() { link_id = Some(p.to_string()); } else { return Err(err("多余参数")); } }
                }
                i += 1;
            }
            let link_id = link_id.ok_or_else(|| err("vote 需要 <link_id>"))?;
            let options = options.ok_or_else(|| err("vote 需要 --options"))?;
            Ok(Command::Vote { link_id, options, yes, json })
        }
        "coin" => {
            let mut link_id: Option<String> = None;
            let mut undo = false;
            let mut yes = false;
            let mut json = false;
            for a in &args[1..] {
                match a.as_str() {
                    "--undo" => undo = true,
                    "--yes" => yes = true,
                    "--json" => json = true,
                    other if other.starts_with("--") => return Err(err(&format!("未知参数 {}", other))),
                    p => { if link_id.is_none() { link_id = Some(p.to_string()); } else { return Err(err("多余参数")); } }
                }
            }
            let link_id = link_id.ok_or_else(|| err("coin 需要 <link_id>"))?;
            Ok(Command::Coin { link_id, undo, yes, json })
        }
        other => Err(err(&format!("未知命令 {}，运行 --help 查看用法", other))),
    }
}