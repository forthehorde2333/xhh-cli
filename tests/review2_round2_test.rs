use xhh_cli::post_content::*;
use xhh_cli::md_post::*;

#[test]
fn video_object_normalized_to_five_contract_keys() {
    let link = serde_json::json!({
        "title": "视频帖",
        "text": "<p>看视频</p>",
        "video": {"play_url": "https://v.example/1.mp4", "pic": "https://i.example/t.jpg"},
        "video_url": "https://v.example/1.mp4",
        "video_thumb": "https://i.example/t.jpg",
        "video_duration": 45,
        "video_width": 1280,
        "video_height": 720
    });
    let p = parse_post_content(&link, "123");
    let v = p.video.unwrap();
    assert_eq!(v.get("url").and_then(|x| x.as_str()), Some("https://v.example/1.mp4"), "video keys: {}", v);
    assert_eq!(v.get("thumb").and_then(|x| x.as_str()), Some("https://i.example/t.jpg"));
    assert!(v.get("duration").is_some() && v.get("width").is_some() && v.get("height").is_some(), "missing keys: {}", v);
    assert!(v.get("raw").is_none() && v.get("play_url").is_none(), "unexpected extra keys: {}", v);
    assert_eq!(p.kind, "video");
}

#[test]
fn code_fence_backticks_skipped_in_protocol_validation() {
    let md = format!("{}{}", "```\n![x](foo://bar)\n```", "\n正文");
    assert!(validate_markdown_image_urls(&md).is_ok(), "backtick fence content must be ignored");
    assert!(validate_markdown_image_urls("~~~\n![x](foo://bar)\n~~~\n").is_ok());
    assert!(validate_markdown_image_urls("![x](foo://bar)").is_err());
}

#[test]
fn markdown_extra_img_dedup_with_inline_images() {
    let rendered = MarkdownRender { html: "<p><img src=\"https://cdn.example/a.jpg\" data-original=\"https://cdn.example/a.jpg\"></p>".into(), plain_text: "图".into(), local_images: vec![], external_images: vec!["https://cdn.example/a.jpg".into()], local_image_errors: vec![] };
    let extra = vec![("https://cdn.example/a.jpg".to_string(), 10, 10), ("https://cdn.example/b.jpg".to_string(), 20, 20)];
    let form = build_markdown_post_form("标题", &rendered, &[], &[], &extra, &[]).unwrap();
    let text = &form.iter().find(|(k, _)| k == "text").unwrap().1;
    let blocks: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(blocks.as_array().unwrap().len(), 2, "duplicate inline image in --img must be skipped: {}", text);
}