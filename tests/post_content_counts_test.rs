use xhh_cli::post_content::*;

#[test]
fn read_counts_and_description_fallback_from_real_payload_shape() {
    let link = serde_json::json!({
        "title": "DSH更新",
        "description": "经过几个版本的小修小补，终于来到了新的alpha版本",
        "link_award_num": 30,
        "up": 0,
        "click": 512,
        "comment_num": 17
    });
    let p = parse_post_content(&link, "200783719");
    assert_eq!(p.like_num, 30, "like_num must come from link_award_num, not 0-valued up");
    assert_eq!(p.view_num, 512, "view_num must come from click");
    assert!(p.text.contains("alpha"), "fallback to description summary when text missing: {}", p.text);
}