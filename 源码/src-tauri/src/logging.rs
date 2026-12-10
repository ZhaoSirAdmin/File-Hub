use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LAST_PRUNE_DAY: Mutex<Option<chrono::NaiveDate>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessEntry {
    pub time: String,
    pub ip: String,
    /// 登录账号的显示名；没开启账号访问或没登录时为 None
    #[serde(default)]
    pub user: Option<String>,
    pub share: String,
    pub action: String,
    pub target: String,
    pub size: Option<u64>,
    pub ok: bool,
    pub note: Option<String>,
}

pub fn app_log(root: &Path, level: &str, msg: &str) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    let path = root.join("log").join(format!("app-{day}.log"));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(f, "[{ts}] [{level}] {msg}");
    }
}

pub fn access_log(root: &Path, entry: &AccessEntry) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    let path = root.join("log").join(format!("access-{day}.log"));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        if let Ok(line) = serde_json::to_string(entry) {
            let _ = writeln!(f, "{line}");
        }
    }
}

pub fn read_access(root: &Path, days: u32) -> Vec<AccessEntry> {
    const MAX_ENTRIES: usize = 2000;
    let mut out = Vec::new();
    let today = chrono::Local::now().date_naive();
    let days = days.clamp(1, 365);
    for i in 0..days {
        let day = today - chrono::Duration::days(i as i64);
        let path = root.join("log").join(format!("access-{}.log", day.format("%Y-%m-%d")));
        let Ok(file) = std::fs::File::open(&path) else {
            continue;
        };
        // 单日日志再大也只保留最后 2000 条，避免一次读进几百兆。
        let mut recent: VecDeque<AccessEntry> = VecDeque::with_capacity(MAX_ENTRIES);
        for line in BufReader::new(file).lines().map_while(Result::ok) {
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(e) = serde_json::from_str::<AccessEntry>(&line) {
                recent.push_back(e);
                if recent.len() > MAX_ENTRIES {
                    recent.pop_front();
                }
            }
        }
        out.extend(recent);
        if out.len() >= MAX_ENTRIES {
            break;
        }
    }
    out.sort_by(|a, b| b.time.cmp(&a.time));
    out.truncate(MAX_ENTRIES);
    out
}

/// 只清理本程序生成的、超过保留天数的日志文件。
pub fn prune_old(root: &Path, keep_days: u32) {
    let dir = root.join("log");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    // 保留天数包含今天：设为 1 天时只留今天的日志。
    let keep = keep_days.clamp(1, 365) as i64;
    let cutoff = chrono::Local::now().date_naive() - chrono::Duration::days(keep - 1);
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        let Some(stem) = name.strip_suffix(".log") else {
            continue;
        };
        let Some(rest) = stem
            .strip_prefix("app-")
            .or_else(|| stem.strip_prefix("access-"))
        else {
            continue;
        };
        if let Ok(date) = chrono::NaiveDate::parse_from_str(rest, "%Y-%m-%d") {
            if date < cutoff {
                let _ = std::fs::remove_file(item.path());
            }
        }
    }
}

/// 每天最多清理一次，避免长期运行时日志无限增长。
pub fn prune_if_needed(root: &Path, keep_days: u32) {
    let today = chrono::Local::now().date_naive();
    {
        let mut last = LAST_PRUNE_DAY
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *last == Some(today) {
            return;
        }
        *last = Some(today);
    }
    prune_old(root, keep_days);
}
