//! Keep downloaded files within a byte budget. Drafts live outside this cache.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

struct Entry {
    bytes: Vec<u8>,
    last_used: u64,
}

pub(super) struct Cache {
    entries: HashMap<PathBuf, Entry>,
    used: usize,
    budget: usize,
    clock: u64,
}

impl Cache {
    pub fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            budget,
            used: 0,
            clock: 0,
        }
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.entries.contains_key(path)
    }

    pub fn read(&mut self, path: &Path) -> Option<Vec<u8>> {
        let entry = self.entries.get_mut(path)?;
        self.clock += 1;
        entry.last_used = self.clock;
        Some(entry.bytes.clone())
    }

    pub fn remove(&mut self, path: &Path) {
        if let Some(entry) = self.entries.remove(path) {
            self.used -= entry.bytes.len();
        }
    }

    pub fn insert(&mut self, path: &Path, bytes: &[u8]) {
        self.remove(path);
        if bytes.len() > self.budget {
            return;
        }
        while self.used + bytes.len() > self.budget || self.entries.len() >= 4096 {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone());
            let Some(key) = oldest else { break };
            self.remove(&key);
        }
        self.clock += 1;
        self.used += bytes.len();
        self.entries.insert(
            path.to_owned(),
            Entry {
                bytes: bytes.to_owned(),
                last_used: self.clock,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recency_replacement_and_large_files_respect_the_limit() {
        let mut cache = Cache::new(5);
        let a = Path::new("one");
        let b = Path::new("two");
        let c = Path::new("three");
        cache.insert(a, b"ab");
        cache.insert(b, b"cd");
        assert_eq!(cache.read(a).unwrap(), b"ab");
        cache.insert(c, b"xyz");
        assert!(!cache.contains(b));
        assert!(cache.contains(a));
        cache.insert(c, b"x");
        assert_eq!(cache.used, 3);
        cache.insert(c, b"too large");
        assert_eq!(cache.used, 2);
        assert!(cache.read(c).is_none());
    }
}
