use serde_json::{json, Value};
use xhh_cli::output::{parse_comments_value, parse_search_value};

struct XorShift(u64);
impl XorShift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13; x ^= x >> 7; x ^= x << 17;
        self.0 = x; x
    }
    fn pick<T: Clone>(&mut self, xs: &[T]) -> T { xs[(self.next() as usize) % xs.len()].clone() }
}

fn rand_scalar(rng: &mut XorShift) -> Value {
    match rng.next() % 6 {
        0 => Value::Null,
        1 => Value::Bool(rng.next().is_multiple_of(2)),
        2 => json!((rng.next() % 1000) as i64),
        3 => json!(-((rng.next() % 1000) as i64)),
        4 => json!(format!("s{}", rng.next() % 100)),
        _ => json!(rng.next() as f64 / 7.0),
    }
}

fn rand_comment_item(rng: &mut XorShift) -> Value {
    let mut m = serde_json::Map::new();
    if rng.next() % 4 != 0 { m.insert("commentid".into(), json!(1000 + (rng.next() % 9000) as i64)); }
    if rng.next() % 4 != 0 { m.insert("text".into(), json!(format!("评论{}", rng.next() % 50))); }
    if rng.next() % 3 != 0 { m.insert("user".into(), json!({"username": format!("u{}", rng.next() % 20), "userid": (rng.next() % 500) as i64})); }
    if rng.next() % 3 == 0 { m.insert("up".into(), json!((rng.next() % 100) as i64)); }
    if rng.next() % 3 == 0 { m.insert("create_at".into(), json!(1700000000 + (rng.next() % 1000) as i64)); }
    if rng.next() % 5 == 0 { m.insert("sub_comments".into(), json!([rand_comment_item(rng)])); }
    Value::Object(m)
}

fn rand_comment_group(rng: &mut XorShift) -> Value {
    match rng.next() % 4 {
        0 => json!({"comment": [rand_comment_item(rng), rand_comment_item(rng)]}),
        1 => json!({"comment": [rand_comment_item(rng)]}),
        2 => rand_comment_item(rng),
        _ => json!({"unexpected": 1}),
    }
}

fn rand_search_item(rng: &mut XorShift, kind: &str) -> Value {
    let info = json!({
        "linkid": (rng.next() % 10000) as i64,
        "title": format!("标题{}", rng.next() % 100),
        "description": "desc",
        "user": {"username": format!("作者{}", rng.next() % 30)},
        "link_award_num": (rng.next() % 50) as i64,
        "comment_num": (rng.next() % 20) as i64,
    });
    json!({"type": kind, "info": info})
}

#[test]
fn parse_search_and_comments_on_random_nested_values_never_panic() {
    let mut rng = XorShift(0x0bad_c0de_1234_5678);
    let types = ["link", "game", "user", "general", "unknown"];
    for i in 0..200 {
        let inner = json!({
            "items": [rand_search_item(&mut rng, "link"), rand_search_item(&mut rng, "game")],
            "total": 2,
        });
        let env = json!({"status": "ok", "result": inner});
        let st = types[i % types.len()];
        let r1 = parse_search_value(&env, st);
        let r2 = parse_search_value(&env, st);
        assert_eq!(r1.is_ok(), r2.is_ok());
        if let (Ok(a), Ok(b)) = (&r1, &r2) {
            assert_eq!(serde_json::to_value(a).unwrap(), serde_json::to_value(b).unwrap());
        }
        let c1 = parse_comments_value(&env);
        let c2 = parse_comments_value(&env);
        assert_eq!(c1.is_ok(), c2.is_ok());
        if let (Ok(a), Ok(b)) = (&c1, &c2) {
            assert_eq!(serde_json::to_value(a).unwrap(), serde_json::to_value(b).unwrap());
        }
    }
}

#[test]
fn parse_comments_groups_preserve_count_invariant() {
    let mut rng = XorShift(0xdead_beef_4242_4242);
    let mut nonempty_hits = 0usize;
    for _ in 0..500 {
        let n = (rng.next() % 6) as usize;
        let mut arr = Vec::new();
        for _ in 0..n { arr.push(rand_comment_group(&mut rng)); }
        let env = json!({"status": "ok", "result": {"link": {"linkid": 1, "title": "t"}, "comments": arr, "total_floor_num": n, "total_page": 1}});
        let c = parse_comments_value(&env).expect("ok envelope must parse");
        assert_eq!(c.comments.len() + c.errors.len(), n, "comments + errors must equal input length");
        if !c.comments.is_empty() { nonempty_hits += 1; }
    }
    assert!(nonempty_hits >= 200, "generator must hit non-empty comments at least 200 times, got {}", nonempty_hits);
}

#[test]
fn parse_search_total_and_items_invariant() {
    let mut rng = XorShift(0x1357_9bdf_2468_ace0);
    let mut nonempty_hits = 0usize;
    for _ in 0..500 {
        let n = 1 + (rng.next() % 5) as usize;
        let mut items = Vec::new();
        for _ in 0..n {
            let kind = if rng.next().is_multiple_of(2) { "link" } else { "game" };
            items.push(rand_search_item(&mut rng, kind));
        }
        let env = json!({"status": "ok", "result": {"items": items, "total": n}});
        let r = parse_search_value(&env, "link").expect("ok envelope must parse");
        let parsed_total = r.items.len() + r.games.len() + r.users.len();
        assert_eq!(parsed_total, n, "items + games + users must equal input count");
        if parsed_total > 0 { nonempty_hits += 1; }
    }
    assert!(nonempty_hits >= 200, "generator must hit nonempty search results, got {}", nonempty_hits);
}
