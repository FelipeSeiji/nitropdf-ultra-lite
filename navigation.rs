// SPDX-License-Identifier: AGPL-3.0-or-later
use std::time::Instant;
#[derive(Default)]
pub struct Navigation {
    previous: Option<Instant>,
}
impl Navigation {
    pub fn batch(&mut self, key: i32, limit: i32) -> i32 {
        extern "C" {
            fn repeat_input(key: i32, timeout: i32) -> i32;
        }
        let now = Instant::now();
        let rapid = self
            .previous
            .is_some_and(|t| now.duration_since(t).as_millis() < 140);
        self.previous = Some(now);
        let budget = 24;
        let mut count = 1;
        while count < limit.min(64) {
            let remain = budget - now.elapsed().as_millis() as i32;
            if remain <= 0 {
                break;
            }
            let wait = if rapid || count > 1 {
                remain.min(12)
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
