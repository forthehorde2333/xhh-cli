use std::path::PathBuf;
use xiaoheihe_search::cookie::{
    clear_login, cookie_store_path, load_store, redact_secrets, save_store, CookieJar, LOGIN_COOKIE_NAMES,
};

fn tmp_home(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xhh-cookie-test-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn parse_and_to_header_roundtrip_preserves_equals_in_values() {
    let raw = " user_pkey=abc=def== ; x_xhh_tokenid=TOK1; empty_ignored= ; broken ";
    let jar = CookieJar::parse(raw);
    assert_eq!(jar.get("user_pkey"), Some("abc=def=="));
    assert_eq!(jar.get("x_xhh_tokenid"), Some("TOK1"));
    assert_eq!(jar.get("broken"), None);
    assert_eq!(jar.get("empty_ignored"), None);
    let rt = CookieJar::parse(&jar.to_header());
    assert_eq!(rt.get("user_pkey"), Some("abc=def=="));
    assert_eq!(rt.get("x_xhh_tokenid"), Some("TOK1"));
}

#[test]
fn set_overwrites_in_place_and_empty_deletes() {
    let mut jar = CookieJar::parse("a=1; b=2; c=3");
    jar.set("b", "9");
    assert_eq!(jar.to_header(), "a=1; b=9; c=3");
    jar.set("b", "");
    assert_eq!(jar.to_header(), "a=1; c=3");
}

#[test]
fn absorb_set_cookie_handles_comma_expires_and_max_age() {
    let mut jar = CookieJar::parse("x_xhh_tokenid=OLD");
    jar.absorb_set_cookie("x_xhh_tokenid=TOK123; Path=/; Expires=Thu, 01-Jan-2099 00:00:00 GMT; HttpOnly");
    assert_eq!(jar.get("x_xhh_tokenid"), Some("TOK123"));
    let mut j2 = CookieJar::parse("user_pkey=KEEP; other=x");
    j2.absorb_set_cookie("user_pkey=; Max-Age=0; Path=/");
    assert_eq!(j2.get("user_pkey"), None);
    assert_eq!(j2.get("other"), Some("x"));
}

#[test]
fn merge_from_keeps_existing_non_empty_and_does_not_overwrite_login_with_anonymous() {
    let mut local = CookieJar::parse("user_pkey=REAL_PK; a=1");
    let other = CookieJar::parse("x_xhh_tokenid=T2; user_pkey=ANON");
    let mut filtered = other.clone();
    for name in ["user_pkey", "pkey"] {
        filtered.remove(name);
    }
    local.merge_from(&filtered);
    assert_eq!(local.get("user_pkey"), Some("REAL_PK"));
    assert_eq!(local.get("x_xhh_tokenid"), Some("T2"));
    assert_eq!(local.get("a"), Some("1"));
}

#[test]
fn save_and_load_store_completes_user_pkey_from_json_pkey() {
    let home = tmp_home("store");
    let mut jar = CookieJar::parse("user_pkey=PK111; x_xhh_tokenid=TOK999; heybox_id=12345");
    save_store(&home, &jar, None).unwrap();
    let path = cookie_store_path(&home);
    assert_eq!(path, home.join("bin").join("cookies.json"));
    let mut val: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(val.get("cookies").is_none(), "must not store duplicate cookies map");
    // Simulate upstream file that only has pkey + cookie string without user_pkey
    val["cookie"] = serde_json::Value::String("x_xhh_tokenid=TOK999; heybox_id=12345".into());
    std::fs::write(&path, serde_json::to_string(&val).unwrap()).unwrap();
    let loaded = load_store(&home);
    assert_eq!(loaded.get("user_pkey"), Some("PK111"));
    assert!(loaded.has_user_pkey());
    jar.set("extra", "1");
    save_store(&home, &jar, None).unwrap();
    assert_eq!(load_store(&home).get("extra"), Some("1"));
    assert!(load_store(&home).has_user_pkey());
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn clear_login_preserves_token_unless_all() {
    let mut jar = CookieJar::parse("user_pkey=PK; pkey=PK; heybox_id=1; nickname=nn; x_xhh_tokenid=TOK");
    clear_login(&mut jar, false);
    assert!(!jar.has_user_pkey());
    assert_eq!(jar.get("pkey"), None);
    assert_eq!(jar.get("heybox_id"), None);
    assert_eq!(jar.get("x_xhh_tokenid"), Some("TOK"));
    assert!(LOGIN_COOKIE_NAMES.contains(&"user_pkey"));
    clear_login(&mut jar, true);
    assert_eq!(jar.to_header(), "");
}

#[test]
fn redact_secrets_masks_keys_json_and_phone() {
    let s1 = redact_secrets("Cookie: user_pkey=SECRET123; x_xhh_tokenid=TOKEN456");
    assert!(!s1.contains("SECRET123"), "{}", s1);
    assert!(!s1.contains("TOKEN456"), "{}", s1);
    assert!(s1.contains("<redacted>"));

    let s2 = redact_secrets("{\"pkey\":\"PKEY789\",\"msg\":\"failed\"}");
    assert!(!s2.contains("PKEY789"), "{}", s2);

    let s3 = redact_secrets("POST ?code=654321&phone_num=abc 手机号 13800138000");
    assert!(!s3.contains("654321"), "{}", s3);
    assert!(!s3.contains("phone_num=abc"), "{}", s3);
    assert!(!s3.contains("00138000"), "{}", s3);
    assert!(s3.contains("138****8000"), "{}", s3);
}

#[test]
fn to_header_percent_encodes_non_ascii_cookie_values() {
    let mut jar = CookieJar::default();
    jar.set("nickname", "测试昵称");
    jar.set("pkey", "abc123");
    let h = jar.to_header();
    assert!(h.is_ascii(), "cookie header must be pure ASCII, got {}", h);
    assert!(h.contains("nickname=%E6%B5%8B%E8%AF%95%E6%98%B5%E7%A7%B0"));
    assert!(h.contains("pkey=abc123"));
}
