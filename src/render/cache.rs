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
pub fn images() -> Images {
    let mb = match std::env::var("NITRO_CACHE_MB").as_deref() {
        Ok("0") => 0,
        Ok("4") => 4,
        Ok("16") => 16,
        _ => 8,
    };
    Cache::new(mb << 20).into()
}
#[test]
fn eviction() {
    let mut c = Cache::new(2);
    for k in [1, 2] {
        c.insert(k, Rc::new(k), 1)
    }
    c.get(&1);
    c.insert(3, Rc::new(3), 1);
    assert!(c.get(&2).is_none());
    assert!(c.get(&1).is_some());
}
