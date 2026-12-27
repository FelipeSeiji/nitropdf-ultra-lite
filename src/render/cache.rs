// SPDX-License-Identifier: AGPL-3.0-or-later
use std::{collections::VecDeque, rc::Rc};
pub struct Cache<K, V> {
    limit: usize,
    used: usize,
    items: VecDeque<(K, Rc<V>, usize)>,
}
impl<K: Eq, V> Cache<K, V> {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            used: 0,
            items: VecDeque::new(),
        }
    }
    pub fn clear(&mut self) {
        self.items = VecDeque::new();
        self.used = 0;
    }
    pub fn limit(&self) -> usize {
        self.limit
    }
    pub fn get(&mut self, key: &K) -> Option<Rc<V>> {
        let i = self.items.iter().position(|v| &v.0 == key)?;
        let item = self.items.remove(i)?;
        let val = item.1.clone();
        self.items.push_front(item);
        Some(val)
    }
    pub fn insert(&mut self, key: K, value: Rc<V>, bytes: usize) {
        if bytes > self.limit || bytes == 0 {
            return;
        }
        if let Some(i) = self.items.iter().position(|v| v.0 == key) {
            self.used -= self.items.remove(i).unwrap().2;
        }
        while self.used + bytes > self.limit || self.items.len() >= 128 {
            self.used -= self.items.pop_back().unwrap().2;
        }
        self.used += bytes;
        self.items.push_front((key, value, bytes));
    }
}
pub type Images = std::cell::RefCell<Cache<(lopdf::ObjectId, usize, usize), Vec<u8>>>;
// Sample only on cache demand, never from a background timer.
pub fn low_memory() -> bool {
    use std::time::{Duration, Instant};
    thread_local! {
        static SAMPLE: std::cell::Cell<Option<(Instant, bool)>> = const { std::cell::Cell::new(None) };
    }
    SAMPLE.with(|slot| {
        if let Some((at, low)) = slot.get() {
            if at.elapsed() < Duration::from_secs(5) {
                return low;
            }
        }
        let low = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| {
                s.lines().find_map(|line| {
                    line.strip_prefix("MemAvailable:")?
                        .split_whitespace()
                        .next()?
                        .parse::<usize>()
                        .ok()
                })
            })
            .is_some_and(|kb| kb < 256 * 1024);
        slot.set(Some((Instant::now(), low)));
        low
    })
}
pub fn images() -> Images {
    let bytes = match std::env::var("NITRO_CACHE_MB").as_deref() {
        Ok("0") => 0,
        Ok("4") => 4 << 20,
        Ok("8") => 8 << 20,
        Ok("16") => 16 << 20,
        _ if low_memory() => 128 << 10,
        _ => 512 << 10,
    };
    Cache::new(bytes).into()
}
