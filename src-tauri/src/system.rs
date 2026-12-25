//! System resource reporting. Uses `sysinfo`; refreshed on demand so idle CPU
//! stays at zero when the UI is not asking.

use crate::error::{AppError, AppResult};
use crate::models::SystemStats;
use crate::state::AppState;
use std::sync::{Mutex, OnceLock};
use sysinfo::{Disks, Pid, ProcessesToUpdate, System};

fn sys() -> AppResult<&'static Mutex<System>> {
    static SYS: OnceLock<Mutex<System>> = OnceLock::new();
    if let Some(system) = SYS.get() {
        return Ok(system);
    }
    let system = System::new()
        .map_err(|e| AppError::internal(format!("System monitor unavailable: {e}")))?;
    let _ = SYS.set(Mutex::new(system));
    SYS.get()
        .ok_or_else(|| AppError::internal("System monitor unavailable"))
}

fn disks() -> Option<Disks> {
    Disks::new_with_refreshed_list().ok()
}

pub fn stats(state: &AppState) -> AppResult<SystemStats> {
    let mut system = sys()?
        .lock()
        .map_err(|_| AppError::internal("System monitor lock poisoned"))?;
    system.refresh_cpu_usage();
    system.refresh_memory();
    system.refresh_processes(ProcessesToUpdate::All, true);

    let cpu = system.global_cpu_usage() as f64;
    let mem_total = system.total_memory();
    let mem_used = system.used_memory();
    let process_count = system.processes().len();
    let uptime = System::uptime().unwrap_or(0);
    let app_mem = system
        .process(Pid::from_u32(std::process::id()))
        .map(|process| process.memory())
        .unwrap_or(0);

    let mut disk_total = 0u64;
    let mut disk_free = 0u64;
    let data = &state.paths.data;
    let mut best: Option<(usize, u64, u64)> = None;
    if let Some(disks) = disks() {
        for disk in &disks {
            let mount = disk.mount_point();
            if data.starts_with(mount) {
                let score = mount.components().count();
                let entry = (score, disk.total_space(), disk.available_space());
                if best.map(|(current, _, _)| score > current).unwrap_or(true) {
                    best = Some(entry);
                }
            }
        }
        match best {
            Some((_, total, free)) => {
                disk_total = total;
                disk_free = free;
            }
            None => {
                for disk in &disks {
                    disk_total += disk.total_space();
                    disk_free += disk.available_space();
                }
            }
        }
    }

    Ok(SystemStats {
        cpu_percent: (cpu * 10.0).round() / 10.0,
        mem_used_bytes: mem_used,
        mem_total_bytes: mem_total,
        disk_free_bytes: disk_free,
        disk_total_bytes: disk_total,
        app_mem_bytes: app_mem,
        process_count,
        uptime_secs: uptime,
    })
}

pub fn dir_size(path: &std::path::Path) -> u64 {
    walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state() -> AppState {
        let dir = std::env::temp_dir().join(format!("novamind-sys-{}", std::process::id()));
        let paths = crate::db::AppPaths::new(dir).unwrap();
        let conn = crate::db::open_in_memory().unwrap();
        AppState::new(paths, conn, crate::settings::Settings::default()).unwrap()
    }

    #[test]
    fn reported_memory_is_plausible() {
        let state = test_state();
        let stats = stats(&state).unwrap();
        println!(
            "total={} used={} app={} disk_total={} disk_free={}",
            stats.mem_total_bytes,
            stats.mem_used_bytes,
            stats.app_mem_bytes,
            stats.disk_total_bytes,
            stats.disk_free_bytes
        );
        assert!(stats.mem_total_bytes > 0, "total memory should be known");
        assert!(
            stats.mem_used_bytes <= stats.mem_total_bytes,
            "used memory ({}) must not exceed total ({})",
            stats.mem_used_bytes,
            stats.mem_total_bytes
        );
        assert!(stats.disk_free_bytes <= stats.disk_total_bytes);
    }
}
