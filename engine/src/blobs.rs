//! Append-only table of binary blobs (vector networks, outlines) that records refer to by index.
//! Indexes never move, so untouched records stay valid for the life of the document.

use rustc_hash::FxHashMap;
use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};

#[derive(Debug, Default, Clone)]
pub struct Blobs {
    list: Vec<Arc<[u8]>>,
    by_hash: FxHashMap<u64, u32>,
    /// How many of the list `by_hash` knows. Loaded ones are added when they are first needed.
    known: usize,
    /// How many came with the file.
    loaded: usize,
}

fn hash_of(bytes: &[u8]) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    bytes.hash(&mut hasher);
    hasher.finish()
}

impl Blobs {
    pub fn new(list: Vec<Vec<u8>>) -> Self {
        Self { loaded: list.len(), list: list.into_iter().map(Arc::from).collect(), ..Self::default() }
    }

    pub fn get(&self, index: u32) -> Option<&Arc<[u8]>> {
        self.list.get(index as usize)
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether some were added here. Edits leave behind the ones they replace.
    pub fn has_new(&self) -> bool {
        self.list.len() > self.loaded
    }

    pub fn is_new(&self, index: u32) -> bool {
        index as usize >= self.loaded
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<[u8]>> {
        self.list.iter()
    }

    /// Store `bytes` once.
    pub fn put(&mut self, bytes: &[u8]) -> u32 {
        for (at, old) in self.list.iter().enumerate().skip(self.known) {
            self.by_hash.entry(hash_of(old)).or_insert(at as u32);
        }
        self.known = self.list.len();
        let hash = hash_of(bytes);
        if let Some(&at) = self.by_hash.get(&hash)
            && self.list[at as usize].as_ref() == bytes
        {
            return at;
        }
        let at = self.list.len() as u32;
        self.list.push(bytes.into());
        self.by_hash.insert(hash, at);
        self.known += 1;
        at
    }
}
