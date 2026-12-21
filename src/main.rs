use std::process::ExitCode;

use xiaoheihe_search::api;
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