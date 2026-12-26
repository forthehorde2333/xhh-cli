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
    static NEXT_TMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let tmp = dir.join(format!(".rate-state.json.tmp-{}-{}", std::process::id(), NEXT_TMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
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
    raw.clamp(2, 86400)
}

/// 检查写冷却；返回 Err(剩余秒数) 表示拦截。异常的未来超 24h 时间戳视为无记录。
pub fn check_write_cooldown(state: &RateState, endpoint: &str, now: i64) -> Result<(), i64> {
    if !is_write_cooldown_endpoint(endpoint) {
        return Ok(());
    }
    let deadline = if endpoint == "/bbs/app/api/link/post" { state.next_write_post_ts } else { state.next_write_ts };
    if deadline <= now || deadline > now.saturating_add(86400) {
        return Ok(());
    }
    Err(deadline - now)
}

pub fn record_write_sent_to(state: &mut RateState, endpoint: &str, now: i64, interval_secs: u64) {
    if !is_write_cooldown_endpoint(endpoint) { return; }
    let next = now.saturating_add((interval_secs.min(86400)) as i64);
    if endpoint == "/bbs/app/api/link/post" { state.next_write_post_ts = next; } else { state.next_write_ts = next; }
}

pub fn is_loopback_url(base_url: &str) -> bool {
    base_url.starts_with("http://127.0.0.1:") || base_url.starts_with("http://localhost:")
}

pub fn min_interval_for_endpoint(endpoint: &str) -> u64 {
    if endpoint.trim_end_matches('/') == "/bbs/app/link/tree" || endpoint.contains("/general/search/") {
        1000
    } else {
        400
    }
}

fn group_key(endpoint: &str) -> &'static str {
    if min_interval_for_endpoint(endpoint) >= 1000 { "high_risk_read" } else { "normal" }
}

/// Compute the next reservation slot for a leaky-bucket limiter.
pub fn compute_next_slot(prev_next: Option<Instant>, now: Instant, min_ms: u64) -> (Instant, u64) {
    let slot = match prev_next {
        Some(p) if p > now => p,
        _ => now,
    };
    let wait_ms = slot.saturating_duration_since(now).as_millis() as u64;
    (slot + Duration::from_millis(min_ms), wait_ms)
}

/// 进程内最小请求间隔节流：在短锁内预留下一个槽位，释放锁后 sleep 差额。
pub async fn throttle_request(endpoint: &str) {
    static NEXT_SLOT: OnceLock<Mutex<std::collections::HashMap<&'static str, Instant>>> = OnceLock::new();
    let map = NEXT_SLOT.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let min_ms = min_interval_for_endpoint(endpoint);
    let wait_ms = {
        let mut g = match map.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let now = Instant::now();
        let (next_slot, wait_ms) = compute_next_slot(g.get(group_key(endpoint)).copied(), now, min_ms);
        g.insert(group_key(endpoint), next_slot);
        wait_ms
    };
    if wait_ms > 0 {
        tokio::time::sleep(Duration::from_millis(wait_ms)).await;
    }
}
