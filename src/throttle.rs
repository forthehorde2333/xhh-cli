use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RateState {
    #[serde(default)]
    pub next_write_ts: i64,
    #[serde(default)]
    pub next_write_post_ts: i64,
}

pub fn rate_state_path(home: &Path) -> PathBuf {
    home.join("bin").join(".rate-state.json")
}

pub fn load_rate_state(home: &Path) -> RateState {
    std::fs::read_to_string(rate_state_path(home))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_rate_state(home: &Path, state: &RateState) -> Result<(), String> {
    let dir = home.join("bin");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建冷却状态目录失败: {}", e))?;
    let path = rate_state_path(home);
    let tmp = dir.join(format!(".rate-state.json.tmp-{}", std::process::id()));
    let text = serde_json::to_string(state).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).map_err(|e| format!("写入冷却状态失败: {}", e))?;
    let mut last_err = None;
    for attempt in 0..20 {
        match std::fs::rename(&tmp, &path) {
            Ok(()) => { last_err = None; break; }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && attempt < 19 => {
                last_err = Some(e);
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => { last_err = Some(e); break; }
        }
    }
    if let Some(e) = last_err {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("替换冷却状态文件失败: {}", e));
    }
    Ok(())
}

pub const WRITE_COOLDOWN_ENDPOINTS: [&str; 6] = [
    "/bbs/app/comment/create",
    "/bbs/app/link/favour",
    "/bbs/app/link/vote",
    "/bbs/app/profile/award/link",
    "/bbs/app/comment/support",
    "/bbs/app/api/link/post",
];

pub fn is_write_cooldown_endpoint(endpoint: &str) -> bool {
    WRITE_COOLDOWN_ENDPOINTS.contains(&endpoint)
}

pub fn write_interval_secs(env: Option<&str>) -> u64 {
    let raw = env.and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(8);
    raw.max(2)
}

/// 检查写冷却；返回 Err(剩余秒数) 表示拦截。异常的未来超 24h 时间戳视为无记录。
pub fn check_write_cooldown(state: &RateState, endpoint: &str, now: i64, _min_interval_secs: u64) -> Result<(), i64> {
    if !is_write_cooldown_endpoint(endpoint) {
        return Ok(());
    }
    let deadline = if endpoint == "/bbs/app/api/link/post" { state.next_write_post_ts } else { state.next_write_ts };
    if deadline <= now || deadline > now + 86400 {
        return Ok(());
    }
    Err(deadline - now)
}

pub fn record_write_sent_to(state: &mut RateState, endpoint: &str, now: i64, interval_secs: u64) {
    if !is_write_cooldown_endpoint(endpoint) { return; }
    let next = now + interval_secs as i64;
    if endpoint == "/bbs/app/api/link/post" { state.next_write_post_ts = next; } else { state.next_write_ts = next; }
}

pub fn is_loopback_url(base_url: &str) -> bool {
    base_url.starts_with("http://127.0.0.1:") || base_url.starts_with("http://localhost:")
}

pub fn min_interval_for_endpoint(endpoint: &str) -> u64 {
    if endpoint == "/bbs/app/link/tree" || endpoint.contains("/general/search/") {
        1000
    } else {
        400
    }
}

fn group_key(endpoint: &str) -> &'static str {
    if min_interval_for_endpoint(endpoint) >= 1000 { "high_risk_read" } else { "normal" }
}

/// 进程内最小请求间隔节流：在短锁内更新上次请求时间，释放锁后 sleep 差额。
pub async fn throttle_request(endpoint: &str) {
    static LAST_REQ: OnceLock<Mutex<std::collections::HashMap<&'static str, Instant>>> = OnceLock::new();
    let map = LAST_REQ.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let min_ms = min_interval_for_endpoint(endpoint);
    let now = Instant::now();
    let wait_ms = {
        let mut g = match map.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let mut wait = 0;
        if let Some(prev) = g.get(group_key(endpoint)) {
            let elapsed = now.saturating_duration_since(*prev).as_millis() as u64;
            if elapsed < min_ms { wait = min_ms - elapsed; }
        }
        g.insert(group_key(endpoint), now + Duration::from_millis(wait));
        wait
    };
    if wait_ms > 0 {
        tokio::time::sleep(Duration::from_millis(wait_ms)).await;
    }
}
