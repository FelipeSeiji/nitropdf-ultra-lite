// SPDX-License-Identifier: AGPL-3.0-or-later
use std::time::{Duration, Instant};
pub fn battery() -> bool {
    if let Ok(v) = std::env::var("NITRO_ECO") {
        match v.as_str() {
            "1" => return true,
            "0" => return false,
            _ => {}
        }
    }
    std::fs::read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let p = entry.path();
            std::fs::read_to_string(p.join("type")).is_ok_and(|s| s.trim() == "Battery")
                && std::fs::read_to_string(p.join("status"))
                    .is_ok_and(|s| s.trim() == "Discharging")
        })
}
pub struct Policy {
    pub eco: bool,
    checked: Instant,
    previous: Option<Instant>,
}
impl Policy {
    pub fn new() -> Self {
        Self {
            eco: battery(),
            checked: Instant::now(),
            previous: None,
        }
    }
    pub fn update(&mut self) -> bool {
        if self.checked.elapsed() < Duration::from_secs(3) {
            return false;
        }
        self.checked = Instant::now();
        let old = self.eco;
        self.eco = battery();
        old != self.eco
    }
    pub fn batch(&mut self, key: i32, limit: i32) -> i32 {
        extern "C" {
            fn repeat_input(key: i32, timeout: i32) -> i32;
        }
        let now = Instant::now();
        let rapid = self
            .previous
            .is_some_and(|t| now.duration_since(t).as_millis() < 140);
        self.previous = Some(now);
        let budget = if self.eco { 48 } else { 24 };
        let mut count = 1;
        while count < limit.min(64) {
            let remain = budget - now.elapsed().as_millis() as i32;
            if remain <= 0 {
                break;
            }
            let wait = if rapid || count > 1 {
                remain.min(if self.eco { 22 } else { 12 })
            } else if self.eco {
                10
            } else {
                4
            };
            if unsafe { repeat_input(key, wait) } == 0 {
                break;
            }
            count += 1;
        }
        count
    }
}
