#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use tauri::Manager;

struct ApiProcess(Mutex<Option<Child>>);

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
