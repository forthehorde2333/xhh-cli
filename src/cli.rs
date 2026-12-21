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
    Check,
    Selftest,
    Help,
}

/// Exit code for a completed search: 4 when there are zero results, otherwise 0.
pub fn search_exit_code(total: usize) -> u8 {
    if total == 0 { 4 } else { 0 }
}

pub const USAGE: &str = "用法:\n  xhh-search search <关键词> [--type link|game|user|general] [--limit N] [--offset N] [--sort-filter S] [--time-range S] [--json]\n  xhh-search comments <link_id> [--page N] [--limit N] [--sort hot|new] [--json]\n  xhh-search check\n  xhh-search --selftest\n";

fn err(msg: &str) -> ArgError {
    ArgError { code: 2, message: msg.to_string() }
}

fn parse_u32(flag: &str, v: Option<&String>) -> Result<u32, ArgError> {
    let s = v.ok_or_else(|| err(&format!("{} 缺少参数值", flag)))?;
    s.parse::<u32>().map_err(|_| err(&format!("{} 需要非负整数，收到 {}", flag, s)))
}

pub fn parse_args(args: &[String]) -> Result<Command, ArgError> {
    if args.is_empty() {
        return Ok(Command::Help);
    }
    match args[0].as_str() {
        "--selftest" => return Ok(Command::Selftest),
        "check" => return Ok(Command::Check),
        "--help" | "-h" | "help" => return Ok(Command::Help),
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