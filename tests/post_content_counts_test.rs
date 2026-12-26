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

#[test]
fn strip_html_keeps_literal_less_than_and_uppercase_br_newlines() {
    let basic = strip_html_basic("公式 3 < 5 且 2 < 3 结尾");
    assert!(basic.contains("3 < 5"), "literal '<' swallowed: {}", basic);
    assert!(basic.contains("结尾"), "tail swallowed: {}", basic);
    let plain = html_to_plain_text("a<br class=\"x\">b<BR>c</P>d");
    let lines: Vec<&str> = plain.lines().filter(|l| !l.trim().is_empty()).collect();
    assert!(lines.len() >= 3, "expected >=3 lines, got {:?}", lines);
}

#[test]
fn extract_html_images_ignores_data_src_and_reads_width() {
    let html = r#"<img data-src="https://cdn/t.jpg" data-original="https://cdn/orig.jpg" src="https://cdn/full.jpg" width="640" height="360">"#;
    let imgs = extract_html_images(html);
    assert_eq!(imgs.len(), 1);
    assert_eq!(imgs[0].0, "https://cdn/orig.jpg");
    assert_eq!(imgs[0].1, Some(640));
    assert_eq!(imgs[0].2, Some(360));

    let html2 = r#"<img data-src="https://cdn/t.jpg" src="https://cdn/full.jpg">"#;
    let imgs2 = extract_html_images(html2);
    assert_eq!(imgs2.len(), 1);
    assert_eq!(imgs2[0].0, "https://cdn/full.jpg", "must read src not data-src");
}

#[test]
fn percent_decode_urlencode_roundtrip_and_cookie_header_idempotent() {
    use xhh_cli::auth::percent_decode;
    use xhh_cli::client::urlencode;
    use xhh_cli::cookie::CookieJar;
    let pool = ['中', '文', 'a', 'B', '9', '+', '%', '=', '~', ' ', ';', '/'];
    let mut seed: u64 = 0x9e3779b97f4a7c15;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..200 {
        let len = (next() % 10) as usize;
        let mut s = String::new();
        for _ in 0..len {
            s.push(pool[(next() as usize) % pool.len()]);
        }
        assert_eq!(percent_decode(&urlencode(&s)), s, "roundtrip failed for {:?}", s);
    }
    let mut jar = CookieJar::default();
    jar.set("nickname", "中文昵称");
    jar.set("user_pkey", "PK_X");
    let h = jar.to_header();
    assert_eq!(CookieJar::parse(&h).to_header(), h, "cookie header not idempotent: {}", h);
}
