#![forbid(unsafe_code)]
//! Linux procfs memory telemetry (`smaps_rollup` + `status` `VmHWM`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;

/// Point-in-time process memory snapshot read from Linux `/proc/self/*`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcMemSnapshot {
    pub label: String,
    pub rss_kib: u64,
    pub pss_kib: u64,
    pub private_dirty_kib: u64,
    pub vm_hwm_kib: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct SmapsRollup {
    rss_kib: u64,
    pss_kib: u64,
    private_dirty_kib: u64,
}

fn parse_kib_value(line: &str) -> Option<u64> {
    let mut parts = line.split_whitespace();
    let _key = parts.next()?;
    parts.next()?.parse::<u64>().ok()
}

fn parse_smaps_rollup(content: &str) -> SmapsRollup {
    let mut rollup = SmapsRollup::default();
    for line in content.lines() {
        if line.starts_with("Rss:") {
            if let Some(val) = parse_kib_value(line) {
                rollup.rss_kib = val;
            }
        } else if line.starts_with("Pss:") {
            if let Some(val) = parse_kib_value(line) {
                rollup.pss_kib = val;
            }
        } else if line.starts_with("Private_Dirty:") {
            if let Some(val) = parse_kib_value(line) {
                rollup.private_dirty_kib = val;
            }
        }
    }
    rollup
}

fn parse_status_vm_hwm(content: &str) -> u64 {
    for line in content.lines() {
        if line.starts_with("VmHWM:") {
            if let Some(val) = parse_kib_value(line) {
                return val;
            }
        }
    }
    0
}

/// Read current process memory usage from `/proc/self/smaps_rollup` and `/proc/self/status`.
pub fn read_self_mem(label: impl Into<String>) -> io::Result<ProcMemSnapshot> {
    let smaps_raw = fs::read_to_string("/proc/self/smaps_rollup")?;
    let status_raw = fs::read_to_string("/proc/self/status")?;

    let rollup = parse_smaps_rollup(&smaps_raw);
    let vm_hwm_kib = parse_status_vm_hwm(&status_raw);

    Ok(ProcMemSnapshot {
        label: label.into(),
        rss_kib: rollup.rss_kib,
        pss_kib: rollup.pss_kib,
        private_dirty_kib: rollup.private_dirty_kib,
        vm_hwm_kib,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_smaps_rollup_and_status_fields() {
        let smaps = "\
55a8f0000000-7ffc00000000 ---p 00000000 00:00 0                          [rollup]
Rss:                4096 kB
Pss:                2500 kB
Pss_Dirty:          1200 kB
Private_Dirty:      1180 kB
";
        let status = "\
Name:\tdoc_worker
VmPeak:\t   20480 kB
VmHWM:\t    4608 kB
VmRSS:\t    4096 kB
";
        let rollup = parse_smaps_rollup(smaps);
        assert_eq!(rollup.rss_kib, 4096);
        assert_eq!(rollup.pss_kib, 2500);
        assert_eq!(rollup.private_dirty_kib, 1180);
        assert_eq!(parse_status_vm_hwm(status), 4608);
    }

    #[test]
    fn read_self_mem_returns_nonzero_metrics_on_linux() {
        let snap = read_self_mem("test").expect("should read /proc/self memory files");
        assert_eq!(snap.label, "test");
        assert!(snap.rss_kib > 0, "expected non-zero RSS KiB");
        assert!(snap.pss_kib > 0, "expected non-zero PSS KiB");
        assert!(snap.vm_hwm_kib > 0, "expected non-zero VmHWM KiB");
    }
}
