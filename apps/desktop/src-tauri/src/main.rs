#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use tauri::{Manager, State};
use uuid::Uuid;

struct ApiProcess(Mutex<Option<Child>>);
struct OfflineDb(Mutex<Connection>);

impl OfflineDb {
    fn conn(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.0
            .lock()
            .map_err(|_| "offline db lock poisoned".to_owned())
    }
}

fn init_offline_db(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS outbox (id TEXT PRIMARY KEY, op TEXT NOT NULL);",
    )
}

#[tauri::command]
fn offline_snapshot_get(state: State<OfflineDb>) -> Result<Option<Value>, String> {
    let conn = state.conn()?;
    let raw: Option<String> = conn
        .query_row("SELECT value FROM kv WHERE key = 'snapshot'", [], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|error| error.to_string())?;
    match raw {
        Some(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|error| error.to_string()),
        None => Ok(None),
    }
}

#[tauri::command]
fn offline_snapshot_put(state: State<OfflineDb>, snapshot: Value) -> Result<(), String> {
    let text = serde_json::to_string(&snapshot).map_err(|error| error.to_string())?;
    let conn = state.conn()?;
    conn.execute(
        "INSERT INTO kv (key, value) VALUES ('snapshot', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![text],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
fn offline_outbox_put(state: State<OfflineDb>, op: Value) -> Result<(), String> {
    let id = op
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "outbox op has no id".to_owned())?;
    let text = serde_json::to_string(&op).map_err(|error| error.to_string())?;
    let conn = state.conn()?;
    conn.execute(
        "INSERT INTO outbox (id, op) VALUES (?1, ?2)
         ON CONFLICT(id) DO UPDATE SET op = excluded.op",
        params![id, text],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
fn offline_outbox_list(state: State<OfflineDb>) -> Result<Vec<Value>, String> {
    let conn = state.conn()?;
    let mut stmt = conn
        .prepare("SELECT op FROM outbox")
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    let mut ops = Vec::new();
    for row in rows {
        let text = row.map_err(|error| error.to_string())?;
        let value: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        ops.push(value);
    }
    Ok(ops)
}

#[tauri::command]
fn offline_outbox_delete(state: State<OfflineDb>, id: String) -> Result<(), String> {
    let conn = state.conn()?;
    conn.execute("DELETE FROM outbox WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
fn offline_next_sequence(state: State<OfflineDb>) -> Result<i64, String> {
    let conn = state.conn()?;
    let current: Option<String> = conn
        .query_row("SELECT value FROM kv WHERE key = 'sequence'", [], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|error| error.to_string())?;
    let next = current
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(0)
        + 1;
    conn.execute(
        "INSERT INTO kv (key, value) VALUES ('sequence', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![next.to_string()],
    )
    .map_err(|error| error.to_string())?;
    Ok(next)
}

#[tauri::command]
fn offline_device_id(state: State<OfflineDb>) -> Result<String, String> {
    let conn = state.conn()?;
    let existing: Option<String> = conn
        .query_row("SELECT value FROM kv WHERE key = 'device_id'", [], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|error| error.to_string())?;
    if let Some(value) = existing {
        return Ok(value);
    }
    let value = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO kv (key, value) VALUES ('device_id', ?1)",
        params![value],
    )
    .map_err(|error| error.to_string())?;
    Ok(value)
}

fn api_reachable() -> bool {
    let addr: SocketAddr = "127.0.0.1:18090".parse().expect("valid address");
    TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

fn start_local_api() -> Option<Child> {
    if api_reachable() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    for name in ["sklad", "sklad-server"] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Command::new(&candidate)
                .current_dir(dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok();
        }
    }
    None
}

fn main() {
    let child = start_local_api();
    if child.is_some() {
        for _ in 0..60 {
            if api_reachable() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    let app = tauri::Builder::default()
        .manage(ApiProcess(Mutex::new(child)))
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let conn = Connection::open(data_dir.join("offline.sqlite3"))?;
            init_offline_db(&conn)?;
            app.manage(OfflineDb(Mutex::new(conn)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            offline_snapshot_get,
            offline_snapshot_put,
            offline_outbox_put,
            offline_outbox_list,
            offline_outbox_delete,
            offline_next_sequence,
            offline_device_id
        ])
        .build(tauri::generate_context!())
        .expect("failed to build SKLAD desktop application");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            if let Some(state) = app_handle.try_state::<ApiProcess>() {
                if let Ok(mut guard) = state.0.lock() {
                    if let Some(mut child) = guard.take() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_sqlite_roundtrip() {
        let conn = Connection::open_in_memory().expect("memory db");
        init_offline_db(&conn).expect("schema");
        conn.execute(
            "INSERT INTO kv (key, value) VALUES ('snapshot', '{\"products\":[]}')",
            [],
        )
        .unwrap();
        let raw: String = conn
            .query_row("SELECT value FROM kv WHERE key = 'snapshot'", [], |row| {
                row.get(0)
            })
            .unwrap();
        let parsed: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["products"].as_array().unwrap().len(), 0);

        conn.execute(
            "INSERT INTO outbox (id, op) VALUES ('op-1', '{\"id\":\"op-1\",\"sequence\":1}')",
            [],
        )
        .unwrap();
        let count: i64 = conn
            .query_row("SELECT count(*) FROM outbox", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }
}
