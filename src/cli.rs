//! CLI argument parsing for xhh-search.

#[derive(Debug, Clone, PartialEq)]
pub struct ArgError {
    pub code: i32,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Search {
        q: String,
        search_type: String,
        limit: u32,
        offset: u32,
        sort_filter: String,
        time_range: String,
        json: bool,
    },
    Comments {
        link_id: String,
        page: u32,
        limit: u32,
        sort: String,
        json: bool,
    },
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

pub const USAGE: &str = "用法:\n  xhh-search search <关键词> [--type link|game|user|general] [--limit N] [--offset N] [--sort-filter S] [--time-range S] [--json]\n  xhh-search comments <link_id> [--page N] [--limit N] [--sort hot|new] [--json]\n  xhh-search login <qr|send|verify|sms|2fa|status|import-cookie>（见 xhh-search login --help）\n  xhh-search logout [--all] [--json]\n  xhh-search check\n  xhh-search --selftest\n";

pub const LOGIN_USAGE: &str = "登录与凭据命令:\n  xhh-search login qr [--timeout <秒>] [--json]              扫码登录（终端二维码 + 链接）\n  xhh-search login send <手机号> [--json]                     发送短信验证码\n  xhh-search login verify <手机号> <验证码> [--json]          短信验证码登录\n  xhh-search login sms [--json]                               交互式短信登录（隐藏输入验证码）\n  xhh-search login 2fa <验证码> [--json]                      两步验证（need_google_check 后继续）\n  xhh-search login token [--json]                             用本机 Chrome/Edge 补风控 cookie x_xhh_tokenid\n  xhh-search login status [--json]                            查看当前登录状态\n  xhh-search login import-cookie [--stdin] [cookie串] [--json] 导入 cookie 字符串\n  xhh-search logout [--all] [--json]                          清除本机登录 cookie（默认保留风控 token，--all 全清）\n";

fn err(msg: &str) -> ArgError {
    ArgError { code: 2, message: msg.to_string() }
}

fn parse_u32(flag: &str, v: Option<&String>) -> Result<u32, ArgError> {
    let s = v.ok_or_else(|| err(&format!("{} 缺少参数值", flag)))?;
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
        other => Err(err(&format!("未知 login 子命令 {}，运行 xhh-search login --help 查看用法", other))),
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
        "search" => {
            let mut q: Option<String> = None;
            let mut search_type = "link".to_string();
            let mut limit: u32 = 20;
            let mut offset: u32 = 0;
            let mut sort_filter = String::new();
            let mut time_range = String::new();
            let mut json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--type" => {
                        i += 1;
                        let v = args.get(i).ok_or_else(|| err("--type 缺少参数值"))?;
                        if !matches!(v.as_str(), "link" | "game" | "user" | "general") {
                            return Err(err(&format!("--type 只能是 link|game|user|general，收到 {}", v)));
                        }
                        search_type = v.clone();
                    }
                    "--limit" => { i += 1; limit = parse_u32("--limit", args.get(i))?; }
                    "--offset" => { i += 1; offset = parse_u32("--offset", args.get(i))?; }
                    "--sort-filter" => {
                        i += 1;
                        let v = args.get(i).ok_or_else(|| err("--sort-filter 缺少参数值"))?;
                        sort_filter = v.clone();
                    }
                    "--time-range" => {
                        i += 1;
                        let v = args.get(i).ok_or_else(|| err("--time-range 缺少参数值"))?;
                        time_range = v.clone();
                    }
                    "--json" => json = true,
                    other if other.starts_with("--") => return Err(err(&format!("未知参数 {}", other))),
                    other => {
                        if q.is_none() { q = Some(other.to_string()); }
                        else { return Err(err(&format!("多余参数 {}", other))); }
                    }
                }
                i += 1;
            }
            let q = q.ok_or_else(|| err(&format!("search 需要 <关键词>\n\n{}", USAGE)))?;
            Ok(Command::Search { q, search_type, limit, offset, sort_filter, time_range, json })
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
                        let v = args.get(i).ok_or_else(|| err("--sort 缺少参数值"))?;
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
        other => Err(err(&format!("未知命令 {}，运行 --help 查看用法", other))),
    }
}