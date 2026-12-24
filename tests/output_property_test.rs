use serde_json::{json, Value};
use xhh_cli::output::{parse_comments_value, parse_search_value};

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

fn rand_value(rng: &mut XorShift, depth: u32) -> Value {
    if depth == 0 { return rand_scalar(rng); }
    match rng.next() % 8 {
        0 => rand_scalar(rng),
        1 | 2 => {
            let n = (rng.next() % 4) as usize;
            let mut v = Vec::new();
            for _ in 0..n { v.push(rand_value(rng, depth - 1)); }
            Value::Array(v)
        }
        _ => {
            let n = (rng.next() % 4) as usize;
            let keys = ["status", "result", "items", "info", "linkid", "title", "text", "user", "username", "comment", "comments", "sub_comments", "userid", "link", "total", "total_floor_num", "total_page", "msg", "error"];
            let mut m = serde_json::Map::new();
            for _ in 0..n {
                let k = keys[(rng.next() as usize) % keys.len()];
                m.insert(k.to_string(), rand_value(rng, depth - 1));
            }
            Value::Object(m)
        }
    }
}

#[test]
fn parse_search_and_comments_on_random_nested_values_never_panic() {
    let mut rng = XorShift(0x0bad_c0de_1234_5678);
    let types = ["link", "game", "user", "general", "unknown"];
    for i in 0..20 {
        let v = rand_value(&mut rng, 4);
        let st = types[i % types.len()];
        let r1 = parse_search_value(&v, st);
        let r2 = parse_search_value(&v, st);
        assert_eq!(r1.is_ok(), r2.is_ok(), "search parse must be deterministic for value {}", v);
        if let (Ok(a), Ok(b)) = (&r1, &r2) {
            assert_eq!(serde_json::to_value(a).unwrap(), serde_json::to_value(b).unwrap());
        }
        let c1 = parse_comments_value(&v);
        let c2 = parse_comments_value(&v);
        assert_eq!(c1.is_ok(), c2.is_ok(), "comments parse must be deterministic for value {}", v);
        if let (Ok(a), Ok(b)) = (&c1, &c2) {
            assert_eq!(serde_json::to_value(a).unwrap(), serde_json::to_value(b).unwrap());
        }
    }
}

#[test]
fn parse_ok_envelope_with_random_result_never_panics() {
    let mut rng = XorShift(0xdead_beef_4242_4242);
    let types = ["link", "game", "user", "general"];
    for i in 0..20 {
        let inner = rand_value(&mut rng, 4);
        let env = json!({"status": "ok", "result": inner});
        let _ = parse_search_value(&env, types[i % types.len()]);
        let _ = parse_comments_value(&env);
    }
}
