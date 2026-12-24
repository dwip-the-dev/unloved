//! Per-object state registry.
//!
//! Objective-C objects handed out by [`unloved_objc::objc_alloc_instance`] only
//! contain their `isa` pointer.  The Metal subsystem therefore keeps the
//! backing state of each object (layer, texture, buffer, encoder, ...) in a
//! typed side table keyed by the object address.
//!
//! `Store<T>` wraps the `OnceLock<Mutex<HashMap<..>>>` pattern once so the
//! individual API modules stay readable and cannot accidentally take two
//! different locks in inconsistent orders: every accessor holds the lock for
//! the shortest possible time and callers are expected to copy out the values
//! they need instead of holding a reference across another store access.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use unloved_objc::Id;

pub(crate) struct Store<T> {
    map: OnceLock<Mutex<HashMap<usize, T>>>,
}

impl<T> Store<T> {
    /// Creates an empty store.  `const` so it can live in a `static`.
    pub(crate) const fn new() -> Self {
        Self {
            map: OnceLock::new(),
        }
    }

    fn map(&self) -> &Mutex<HashMap<usize, T>> {
        self.map.get_or_init(|| Mutex::new(HashMap::new()))
    }

    /// Associates `value` with `obj`, replacing any previous state.
    pub(crate) fn insert(&self, obj: Id, value: T) {
        if obj.is_null() {
            return;
        }
        self.map().lock().unwrap().insert(obj as usize, value);
    }

    /// Runs `f` with shared access to `obj`'s state.
    pub(crate) fn with<R>(&self, obj: Id, f: impl FnOnce(&T) -> R) -> Option<R> {
        if obj.is_null() {
            return None;
        }
        let guard = self.map().lock().unwrap();
        guard.get(&(obj as usize)).map(f)
    }

    /// Runs `f` with mutable access to `obj`'s state.
    pub(crate) fn with_mut<R>(&self, obj: Id, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        if obj.is_null() {
            return None;
        }
        let mut guard = self.map().lock().unwrap();
        guard.get_mut(&(obj as usize)).map(f)
    }

    /// Applies `f` to `obj`'s state, creating it from `T::default()` (and
    /// inserting it) when the object has no state yet (e.g. instances created
    /// through a generic `alloc`/`init` path instead of our factory methods).
    pub(crate) fn with_or_default<R>(&self, obj: Id, f: impl FnOnce(&mut T) -> R) -> R
    where
        T: Default,
    {
        if obj.is_null() {
            return f(&mut T::default());
        }
        let mut guard = self.map().lock().unwrap();
        let entry = guard.entry(obj as usize).or_default();
        f(entry)
    }

    /// Applies `f` to `obj`'s state, creating it with `init` when missing.
    #[allow(dead_code)]
    pub(crate) fn with_or_insert<R>(
        &self,
        obj: Id,
        init: impl FnOnce() -> T,
        f: impl FnOnce(&mut T) -> R,
    ) -> R {
        if obj.is_null() {
            return f(&mut init());
        }
        let mut guard = self.map().lock().unwrap();
        let entry = guard.entry(obj as usize).or_insert_with(init);
        f(entry)
    }

    /// Clones out a copy of `obj`'s state (for `Clone` payloads).
    #[allow(dead_code)]
    pub(crate) fn get_cloned(&self, obj: Id) -> Option<T>
    where
        T: Clone,
    {
        self.with(obj, Clone::clone)
    }

    /// Removes and returns `obj`'s state.
    pub(crate) fn remove(&self, obj: Id) -> Option<T> {
        if obj.is_null() {
            return None;
        }
        self.map().lock().unwrap().remove(&(obj as usize))
    }

    /// Returns whether `obj` currently has state.
    #[allow(dead_code)]
    pub(crate) fn contains(&self, obj: Id) -> bool {
        !obj.is_null() && self.map().lock().unwrap().contains_key(&(obj as usize))
    }

    /// Runs `f` for every entry in the store (used for end-of-frame syncs).
    pub(crate) fn for_each(&self, mut f: impl FnMut(usize, &mut T)) {
        let mut guard = self.map().lock().unwrap();
        for (&key, value) in guard.iter_mut() {
            f(key, value);
        }
    }
}
