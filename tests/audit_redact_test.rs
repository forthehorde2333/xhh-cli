use xhh_cli::cookie::redact_secrets;

#[test]
fn redact_secrets_covers_leak_vectors() {
    // 1. Bearer token 带空格
    let s1 = redact_secrets("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.secretpart123");
    assert!(!s1.contains("secretpart123"), "bearer leaked: {}", s1);

    // 2. JSON 内含转义引号后接敏感后缀，且输出仍是合法 JSON
    let raw2 = r#"{"pkey":"head_secret\"TAIL_LEAK_999","msg":"ok"}"#;
    let s2 = redact_secrets(raw2);
    assert!(!s2.contains("TAIL_LEAK_999"), "escaped quote leaked: {}", s2);
    assert!(serde_json::from_str::<serde_json::Value>(&s2).is_ok(), "invalid json after redact: {}", s2);

    // 3. JSON 值内字面 \n 后接敏感后缀
    let raw3 = r#"{"pkey":"head\nTAIL_NEWLINE_888","msg":"ok"}"#;
    let s3 = redact_secrets(raw3);
    assert!(!s3.contains("TAIL_NEWLINE_888"), "backslash-n leaked: {}", s3);
    assert!(serde_json::from_str::<serde_json::Value>(&s3).is_ok(), "invalid json: {}", s3);

    // 4. URL 编码 pkey%3D
    let s4 = redact_secrets("pkey%3DENCODED_SECRET_777");
    assert!(!s4.contains("ENCODED_SECRET_777"), "url encoded leaked: {}", s4);

    // 5. XML 变体
    for (xml, secret) in [
        ("<signature>LOWSIG_111</signature>", "LOWSIG_111"),
        (r#"<Signature a="b">ATTRSIG_222</Signature>"#, "ATTRSIG_222"),
        ("<Token>UNCLOSEDTOK_333", "UNCLOSEDTOK_333"),
        ("<SecretKey>MISMATCH_444</secretkey>", "MISMATCH_444"),
        ("<Token>tok_attr_555</token>", "tok_attr_555"),
    ] {
        let out = redact_secrets(xml);
        assert!(!out.contains(secret), "xml leaked for {}: {}", xml, out);
    }

    // 6. 裸 token 与 secretkey 键
    assert!(!redact_secrets("token=BARETOK_666").contains("BARETOK_666"));
    assert!(!redact_secrets("secretkey=SKLEAK_777").contains("SKLEAK_777"));
}

#[test]
fn redact_keeps_json_valid_and_adjacent_keys_intact() {
    let mut state: u64 = 0x123456789abcdef0;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let chunks = ["🎉", "中", "é", "\\", "\"", "'", "\n", " ", "pkey=", "token:", ";", "&", "<Token>", "</token>", "%3D", ":", "{", "}", "SECRETPART"];
    for _ in 0..1000 {
        let mut secret = String::new();
        let n = (next() % 12) + 1;
        for _ in 0..n {
            secret.push_str(chunks[(next() as usize) % chunks.len()]);
        }
        let input = serde_json::json!({"pkey": secret, "keep": 42}).to_string();
        let out = redact_secrets(&input);
        let parsed: serde_json::Value = serde_json::from_str(&out)
            .unwrap_or_else(|e| panic!("redact output must stay valid JSON: {} (input={})", e, input));
        assert_eq!(parsed["keep"], 42, "adjacent key keep must survive redaction: {}", out);
    }
}

#[test]
fn redact_never_leaks_secret_bodies_in_mixed_contexts() {
    let keys = ["pkey", "user_pkey", "x_xhh_tokenid", "authorization", "secretkey", "token", "phone"];
    let seps = ["=", ":", "%3D", "%3d"];
    let mut state: u64 = 0x9e3779b97f4a7c15;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..300 {
        let key = keys[(next() as usize) % keys.len()];
        let sep = seps[(next() as usize) % seps.len()];
        let secret = format!("SECRETPART{}", (next() % 100000) + 10000);
        let quote = match next() % 3 { 0 => "", 1 => "\"", _ => "'" };
        let input = format!("{}{}{}{}{}", quote, key, sep, secret, quote);
        let out = redact_secrets(&input);
        assert!(!out.contains(&secret), "secret body leaked for input {:?}: {}", input, out);
    }
}

#[test]
fn redact_unquoted_value_with_escaped_quote_does_not_leak() {
    // 场景：JSON 字符串字段内包含 token=xxx\"yyy 文本
    let raw = r#"{"msg":"token=SECRET_HEAD_111\"TAIL_SECRET_222","other":1}"#;
    let out = redact_secrets(raw);
    assert!(!out.contains("TAIL_SECRET_222"), "unquoted escaped quote leaked: {}", out);
}

#[test]
fn redact_xml_with_unicode_expanding_chars_does_not_panic() {
    // U+0130 (İ) 小写展开为 i + 组合符，字节长度从 2 变 3，曾导致原串索引越界/非字符边界 panic
    for s in [
        "<Token a=\"İİİ\">İ秘密SECRET</Token>",
        "<signature>İİİLONGSECRETKEYVALUE</signature>",
        "<SecretKey a='é'>中文SECRET123</SECRETKEY>",
    ] {
        let out = redact_secrets(s);
        for leak in ["LONGSECRETKEYVALUE", "SECRET123"] {
            assert!(!out.contains(leak), "xml secret leaked: {}", out);
        }
    }
}

#[test]
fn redact_lowercase_pct3d_and_extra_regressions() {
    let out = redact_secrets("pkey%3dLOWERCASESECRET123");
    assert!(!out.contains("LOWERCASESECRET123"), "lowercase %3d leaked: {}", out);
    let long_pkey = "K".repeat(240);
    assert!(!redact_secrets(&format!("TMPSECRETKEY={}", long_pkey)).contains(&long_pkey));
    assert!(!redact_secrets(&format!("USER_PKEY={}", long_pkey)).contains(&long_pkey));
}

#[test]
fn redact_quoted_complete_property_no_suffix_leak() {
    let vals = [
        format!("abcdefgh ijklmno pqrs{}tuv{}wxyz", "\\\"", "\\"),
        format!("part1\\npart2\\npart3{}part4", "\\\""),
        format!("seg-a seg-b seg-c{}seg-d", "\\\""),
    ];
    for v in vals {
        let json_input = format!("{{\"pkey\":\"{}\",\"other\":42}}", v);
        let out = redact_secrets(&json_input);
        // 验证输出本身是合法 JSON（闭合引号保留完整）
        let parsed: Result<serde_json::Value, _> = serde_json::from_str(&out);
        assert!(parsed.is_ok(), "output must remain valid JSON: {}", out);
        for seg in v.split(|c: char| !c.is_ascii_alphanumeric()).filter(|s| s.len() >= 4) {
            assert!(!out.contains(seg), "quoted suffix {} leaked: {}", seg, out);
        }
    }
}

#[test]
fn redact_property_never_leaks_sensitive_values() {
    let keys = ["pkey", "user_pkey", "x_xhh_tokenid", "authorization", "secretkey", "token", "phone"];
    let seps = ["=", ":", "%3D", "%3d"];
    let mut state: u64 = 0x9e3779b97f4a7c15;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut leaked: Vec<String> = Vec::new();
    for _ in 0..500 {
        let key = keys[(next() as usize) % keys.len()];
        let sep = seps[(next() as usize) % seps.len()];
        let len = 8 + ((next() as usize) % 5);
        let alphabet: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
        let mut secret = String::from("SECRET");
        for _ in 0..len { secret.push(alphabet[(next() as usize) % alphabet.len()] as char); }
        let mode = (next() as usize) % 6;
        let input = match mode {
            0 => format!("{}{}{}", key, sep, secret),
            1 => format!("\"{}{}{}\"", key, sep, secret),
            2 => format!("\x27{}{}{}\x27", key, sep, secret),
            3 => format!("{}{}Bearer {}", key, sep, secret),
            4 => format!("<{}>{}</{}>", key, secret, key),
            _ => format!("{}: \"{}\"", key, secret),
        };
        let out = redact_secrets(&input);
        if out.contains(&secret) { leaked.push(format!("mode={} input={} out={}", mode, input, out)); }
    }
    assert!(leaked.is_empty(), "sensitive values leaked: {:#?}", leaked);
    let phone_out = redact_secrets("手机 13800138000 请联系");
    assert!(!phone_out.contains("13800138000"), "phone leaked: {}", phone_out);
}
