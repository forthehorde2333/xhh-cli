use std::path::Path;
use xhh_cli::md_post::{render_markdown, validate_markdown_image_urls};

struct XorShift(u64);
impl XorShift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

const FENCE_TICKS: &str = "```";
const FENCE_TILDES: &str = "~~~";

fn is_fence_line(line: &str) -> bool {
    let lt = line.trim_start();
    lt.starts_with(FENCE_TICKS) || lt.starts_with(FENCE_TILDES)
}

#[test]
fn fenced_images_never_render_and_outside_unsupported_protocol_rejected() {
    // 每个 token 单独一行：围栏标记在行首，模型与实现一致
    let tokens = [FENCE_TICKS, FENCE_TILDES, "```rust", "![x](foo://bar)", "![x](a.png)", "`code`", "text"];
    let mut rng = XorShift(0x1234_5678_9abc_def1);
    for _ in 0..200 {
        let n = (rng.next() % 8 + 1) as usize;
        let mut lines: Vec<&str> = Vec::new();
        for _ in 0..n {
            lines.push(tokens[(rng.next() as usize) % tokens.len()]);
        }
        let doc = lines.join("\n");
        let mut in_fence = false;
        let mut a_png_outside = false;
        let mut unsupported_outside = false;
        for line in doc.lines() {
            if is_fence_line(line) {
                in_fence = !in_fence;
                continue;
            }
            if !in_fence {
                if line.contains("a.png") { a_png_outside = true; }
                if line.contains("foo://bar") { unsupported_outside = true; }
            }
        }
        let r = render_markdown(&doc, Path::new("."));
        let has_local = !r.local_images.is_empty();
        if a_png_outside {
            assert!(has_local, "a.png outside fence must render: doc={:?}", doc);
        } else {
            assert!(!has_local, "no local image when a.png only inside fence: {:?} doc={:?}", r.local_images, doc);
        }
        if unsupported_outside {
            assert!(validate_markdown_image_urls(&doc).is_err(), "unsupported outside fence must be rejected: {:?}", doc);
            assert!(!r.local_images.iter().any(|li| li.path.to_string_lossy().contains("foo://bar")), "unsupported must not become placeholder: {:?}", r.local_images);
        } else {
            assert!(validate_markdown_image_urls(&doc).is_ok(), "fenced/inline unsupported should be skipped: {:?}", doc);
        }
    }
}
