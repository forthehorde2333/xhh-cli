use xiaoheihe_search::output::{clean_title, parse_comments_response, parse_search_response};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/{}", env!("CARGO_MANIFEST_DIR"), name)).unwrap()
}

#[test]
fn clean_title_strips_em_tags() {
    assert_eq!(clean_title("72块钱的<em>法环</em>"), "72块钱的法环");
    assert_eq!(clean_title("普通标题"), "普通标题");
}

#[test]
fn parse_link_search() {
    let r = parse_search_response(&fixture("search_link.json"), "link").unwrap();
    assert_eq!(r.r#type, "link");
    assert_eq!(r.total, 1);
    assert_eq!(r.items[0].title, "72块钱的法环");
    assert_eq!(r.items[0].linkid, 198769120);
    assert_eq!(r.items[0].author, "哈哈恒0101");
    assert_eq!(r.items[0].comment_num, 99);
    assert_eq!(r.items[0].award_num, 121);
    assert_eq!(r.items[0].down, 15);
    assert_eq!(r.items[0].hashtags, vec!["艾尔登法环", "steam"]);
}

#[test]
fn parse_game_search() {
    let r = parse_search_response(&fixture("search_game.json"), "game").unwrap();
    assert_eq!(r.total, 1);
    let g = &r.games[0];
    assert_eq!(g.steam_appid, 1245620);
    assert_eq!(g.name, "艾尔登法环");
    assert_eq!(g.price, "¥ 298");
}

#[test]
fn parse_failed_status_is_error() {
    let e = parse_search_response(&fixture("failed.json"), "link").unwrap_err();
    assert!(e.contains("x_xhh_tokenid"));
}

#[test]
fn parse_comments() {
    let r = parse_comments_response(&fixture("comments.json")).unwrap();
    assert_eq!(r.link_id, 198769120);
    assert_eq!(r.title, "72块钱的法环");
    assert_eq!(r.total_floor_num, 2);
    assert_eq!(r.comments.len(), 2);
    assert_eq!(r.comments[1].sub_comments.len(), 1);
    assert_eq!(r.comments[1].sub_comments[0].content, "楼中楼");
}

#[test]
fn parse_real_link_search_skips_space_entries() {
    let r = parse_search_response(&fixture("real_search_link.json"), "link").unwrap();
    assert_eq!(r.total, 1);
    assert_eq!(r.items[0].title, "72块钱的法环");
    assert_eq!(r.items[0].hashtags, vec!["艾尔登法环"]);
}

#[test]
fn parse_real_game_search_object_price_and_platform_infos() {
    let r = parse_search_response(&fixture("real_search_game.json"), "game").unwrap();
    assert_eq!(r.total, 1);
    let g = &r.games[0];
    assert_eq!(g.name, "艾尔登法环");
    assert_eq!(g.steam_appid, 1245620);
    assert_eq!(g.price, "193.7");
    assert_eq!(g.platforms, vec!["steam"]);
}

#[test]
fn parse_real_comments_groups() {
    let r = parse_comments_response(&fixture("real_comments.json")).unwrap();
    assert_eq!(r.link_id, 198769120);
    assert_eq!(r.title, "72块钱的法环");
    assert_eq!(r.total_floor_num, 47);
    assert_eq!(r.comments.len(), 2);
    assert_eq!(r.comments[0].id, 1023898009);
    assert_eq!(r.comments[0].content, "主楼评论");
    assert_eq!(r.comments[0].sub_comments.len(), 1);
    assert_eq!(r.comments[0].sub_comments[0].content, "楼中楼回复");
    assert_eq!(r.comments[1].content, "第二条主楼");
}
