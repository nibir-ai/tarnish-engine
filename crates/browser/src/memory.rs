//! Browser process tree resident memory and conservative admission estimates.
//! A renderer can allocate between samples. This is not an OS memory quota.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

pub const MIB: u64 = 1 << 20;
// The loader can retain 40 MiB of assets and the renderer can decode 24M
// RGBA pixels. Leave room for fonts, DOM and the first frame as well.
pub const PAGE: u64 = 192 * MIB;
pub const WINDOW: u64 = 256 * MIB;
pub const DOWNLOAD: u64 = 8 * MIB;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Limit {
    Two,
    Four,
    #[default]
    Unlimited,
}
impl Limit {
    pub const ALL: [Self; 3] = [Self::Two, Self::Four, Self::Unlimited];
    pub fn bytes(self) -> Option<u64> {
        match self {
            Self::Two => Some(2 << 30),
            Self::Four => Some(4 << 30),
            Self::Unlimited => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Two => "2 GiB",
            Self::Four => "4 GiB",
            Self::Unlimited => "Unlimited",
        }
    }
}

#[derive(Default)]
pub struct Monitor {
    system: System,
    sampled: Option<Instant>,
    pub used: Option<u64>,
    pub warning: Option<String>,
    pub over: bool,
    pub reserved: u64,
}

impl Monitor {
    #[cfg(test)]
    pub fn simulate(&mut self, used: u64) {
        self.used = Some(used);
        self.sampled = Some(Instant::now());
    }
    pub fn refresh(&mut self) -> bool {
        if self
            .sampled
            .is_some_and(|at| at.elapsed() < Duration::from_millis(350))
        {
            return false;
        }
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_memory().without_tasks(),
        );
        let root = Pid::from_u32(std::process::id());
        let mut children = HashMap::<Pid, Vec<Pid>>::new();
        for (pid, p) in self.system.processes() {
            if let Some(parent) = p.parent() {
                children.entry(parent).or_default().push(*pid);
            }
        }
        let mut stack = vec![root];
        let mut total = 0;
        while let Some(pid) = stack.pop() {
            if let Some(p) = self.system.process(pid) {
                total += p.memory();
            }
            if let Some(kids) = children.remove(&pid) {
                stack.extend(kids);
            }
        }
        self.used = (total != 0).then_some(total);
        self.sampled = Some(Instant::now());
        true
    }
    pub fn permit(&mut self, limit: Limit, extra: u64, action: &str) -> bool {
        let Some(max) = limit.bytes() else {
            return true;
        };
        self.refresh();
        let Some(used) = self.used else {
            self.warning = Some(
                "RAM usage is unavailable. Cancel this action or choose Unlimited in Settings."
                    .into(),
            );
            return false;
        };
        let extra = extra.saturating_add(self.reserved);
        if used.saturating_add(extra) <= max {
            return true;
        }
        self.warning = Some(format!(
            "{action} would exceed the {} RAM budget. Tarnished is using {} MiB and estimates another {} MiB including pending work.",
            limit.label(),
            used / MIB,
            extra.div_ceil(MIB)
        ));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn admission_and_unlimited() {
        let mut m = Monitor {
            used: Some((2 << 30) - PAGE),
            sampled: Some(Instant::now()),
            ..Default::default()
        };
        assert!(m.permit(Limit::Two, PAGE, "Load"));
        assert!(!m.permit(Limit::Two, PAGE + 1, "Load"));
        assert!(m.warning.as_ref().unwrap().contains("2 GiB"));
        m.reserved = PAGE;
        assert!(!m.permit(Limit::Two, 1, "Another window"));
        assert!(m.permit(Limit::Four, PAGE + 1, "Load"));
        assert!(m.permit(Limit::Unlimited, u64::MAX, "Load"));
    }
    #[test]
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    fn measures_browser_process() {
        let mut m = Monitor::default();
        m.refresh();
        assert!(m.used.unwrap() > 0);
    }
}
