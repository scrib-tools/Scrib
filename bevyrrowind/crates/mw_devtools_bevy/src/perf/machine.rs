//! What a measurement ran on: the machine's power source, shared by the perf suite's provenance
//! (`apps/bevyrrowind/src/perf/ab.rs`) and the console `ab` / `sweep` ledger line.

use std::process::Command;

/// `Win32_Battery.BatteryStatus` through PowerShell CIM. Outer `None`: the query failed (not
/// Windows, no PowerShell); inner `None`: no battery (a desktop).
pub fn read_battery_status() -> Option<Option<u32>> {
    let out = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", "(Get-CimInstance Win32_Battery).BatteryStatus"]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.trim().parse().ok()))
}

/// On battery from a `BatteryStatus` (1 discharging, 4-5 low/critical); `None` when it is not one of
/// the documented values.
pub fn on_battery(status: Option<u32>) -> Option<bool> {
    match status {
        None | Some(2 | 3 | 6..=9) => Some(false),
        Some(1 | 4 | 5) => Some(true),
        Some(_) => None,
    }
}

/// AC or battery from `Win32_Battery.BatteryStatus` (1 discharging, 2 on AC, 3 full, 4-5 low/critical, 6-9 charging).
pub fn power_source(status: Option<u32>) -> String {
    match status {
        None => "AC (no battery)".to_owned(),
        Some(2 | 3 | 6..=9) => "AC".to_owned(),
        Some(1 | 4 | 5) => "**battery**".to_owned(),
        Some(s) => format!("unknown (battery status {s})"),
    }
}

/// `Some(true)` on battery, `Some(false)` on mains, `None` when unknown.
pub fn read_on_battery() -> Option<bool> {
    on_battery(read_battery_status()?)
}
