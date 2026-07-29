use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use crate::canonical::to_canonical_line;

pub const UNAVAILABLE: &str = "unavailable";

pub struct LogSink {
    path: PathBuf,
    gate: Mutex<()>,
}

pub fn new_log_sink(path: &Path) -> LogSink {
    LogSink {
        path: path.to_path_buf(),
        gate: Mutex::new(()),
    }
}

pub fn sink_path(sink: &LogSink) -> &Path {
    &sink.path
}

pub fn append_line(sink: &LogSink, line: &str) {
    let mut bytes = String::with_capacity(line.len() + 1);
    bytes.push_str(line);
    bytes.push('\n');
    let Ok(_held) = sink.gate.lock() else {
        return;
    };
    let opened = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&sink.path);
    if let Ok(mut file) = opened {
        let _ = file.write_all(bytes.as_bytes());
    }
}

pub fn usage_line(
    timestamp: &str,
    session: Option<&str>,
    model: Option<&str>,
    request_id: Option<&str>,
    endpoint: &str,
    status: u16,
    usage: Option<Value>,
) -> String {
    let mut fields = Map::new();
    fields.insert(
        "timestamp".to_string(),
        Value::String(timestamp.to_string()),
    );
    fields.insert("session".to_string(), reported(session));
    fields.insert("model".to_string(), reported(model));
    fields.insert("requestId".to_string(), reported(request_id));
    fields.insert("endpoint".to_string(), Value::String(endpoint.to_string()));
    fields.insert("status".to_string(), Value::Number(status.into()));
    fields.insert(
        "usage".to_string(),
        match usage {
            Some(value) => value,
            None => Value::String(UNAVAILABLE.to_string()),
        },
    );
    to_canonical_line(&Value::Object(fields))
}

fn reported(value: Option<&str>) -> Value {
    match value {
        Some(text) if !text.is_empty() => Value::String(text.to_string()),
        _ => Value::String(UNAVAILABLE.to_string()),
    }
}

pub fn rfc3339_utc(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default();
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = rest / 3_600;
    let minute = (rest % 3_600) / 60;
    let second = rest % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    } as u32;
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}
