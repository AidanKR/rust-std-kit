//! Insertion-ordered JSON object.

use std::collections::HashMap;

use crate::Value;

/// A JSON object that keeps keys in insertion order (like Python's `dict`).
///
/// Lookups are O(1) through a side index. Re-inserting an existing key keeps
/// its original position and replaces the value, which is also how duplicate
/// keys in parsed input behave (`{"a":1,"a":2}` → `{"a":2}`), matching Python.
///
/// Equality ignores order, like Python `dict` equality.
///
/// ```
/// use stdkit_json::Map;
/// let mut m = Map::new();
/// m.insert("b", 1);
/// m.insert("a", 2);
/// assert_eq!(m.keys().collect::<Vec<_>>(), ["b", "a"]);
/// ```
#[derive(Clone, Debug, Default)]
pub struct Map {
    entries: Vec<(String, Value)>,
    index: HashMap<String, usize>,
}

impl Map {
    /// Empty map.
    ///
    /// ```
    /// assert!(stdkit_json::Map::new().is_empty());
    /// ```
    pub fn new() -> Map {
        Map::default()
    }

    /// Number of entries.
    ///
    /// ```
    /// let m: stdkit_json::Map = [("a", 1), ("b", 2)].into_iter().collect();
    /// assert_eq!(m.len(), 2);
    /// ```
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when there are no entries.
    ///
    /// ```
    /// assert!(stdkit_json::Map::new().is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Value for `key`.
    ///
    /// ```
    /// let m: stdkit_json::Map = [("a", 1)].into_iter().collect();
    /// assert_eq!(m.get("a").and_then(|v| v.as_i64()), Some(1));
    /// assert!(m.get("z").is_none());
    /// ```
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.index.get(key).map(|&i| &self.entries[i].1)
    }

    /// Mutable value for `key`.
    ///
    /// ```
    /// let mut m: stdkit_json::Map = [("a", 1)].into_iter().collect();
    /// *m.get_mut("a").unwrap() = 5.into();
    /// assert_eq!(m["a"], 5);
    /// ```
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.index.get(key).map(|&i| &mut self.entries[i].1)
    }

    /// True if `key` is present.
    ///
    /// ```
    /// let m: stdkit_json::Map = [("a", 1)].into_iter().collect();
    /// assert!(m.contains_key("a"));
    /// ```
    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    /// Inserts or replaces; returns the previous value. A replaced key keeps its position.
    ///
    /// ```
    /// let mut m = stdkit_json::Map::new();
    /// assert_eq!(m.insert("a", 1), None);
    /// m.insert("b", 2);
    /// assert_eq!(m.insert("a", 3), Some(1.into()));
    /// assert_eq!(m.keys().collect::<Vec<_>>(), ["a", "b"]);
    /// ```
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<Value>) -> Option<Value> {
        let key = key.into();
        let value = value.into();
        if let Some(&i) = self.index.get(&key) {
            return Some(std::mem::replace(&mut self.entries[i].1, value));
        }
        self.index.insert(key.clone(), self.entries.len());
        self.entries.push((key, value));
        None
    }

    /// Removes `key`, keeping the order of the rest. O(n).
    ///
    /// ```
    /// let mut m: stdkit_json::Map = [("a", 1), ("b", 2), ("c", 3)].into_iter().collect();
    /// assert_eq!(m.remove("b"), Some(2.into()));
    /// assert_eq!(m.keys().collect::<Vec<_>>(), ["a", "c"]);
    /// assert_eq!(m["c"], 3);
    /// ```
    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let i = self.index.remove(key)?;
        let (_, v) = self.entries.remove(i);
        for (k, _) in &self.entries[i..] {
            *self.index.get_mut(k).expect("index covers every entry") -= 1;
        }
        Some(v)
    }

    /// Sorts entries by key (Unicode code point order, same as Python `sort_keys`).
    ///
    /// ```
    /// let mut m: stdkit_json::Map = [("b", 1), ("a", 2)].into_iter().collect();
    /// m.sort_keys();
    /// assert_eq!(m.keys().collect::<Vec<_>>(), ["a", "b"]);
    /// ```
    pub fn sort_keys(&mut self) {
        self.entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (i, (k, _)) in self.entries.iter().enumerate() {
            *self.index.get_mut(k).expect("index covers every entry") = i;
        }
    }

    /// Iterates `(key, value)` in order.
    ///
    /// ```
    /// let m: stdkit_json::Map = [("a", 1)].into_iter().collect();
    /// for (k, v) in m.iter() {
    ///     assert_eq!((k, v.as_i64()), ("a", Some(1)));
    /// }
    /// ```
    pub fn iter(&self) -> Iter<'_> {
        Iter(self.entries.iter())
    }

    /// Iterates keys in order.
    ///
    /// ```
    /// let m: stdkit_json::Map = [("x", 1), ("y", 2)].into_iter().collect();
    /// assert_eq!(m.keys().collect::<Vec<_>>(), ["x", "y"]);
    /// ```
    pub fn keys(&self) -> impl Iterator<Item = &str> + '_ {
        self.entries.iter().map(|(k, _)| k.as_str())
    }

    /// Iterates values in order.
    ///
    /// ```
    /// let m: stdkit_json::Map = [("x", 1), ("y", 2)].into_iter().collect();
    /// let sum: i64 = m.values().filter_map(|v| v.as_i64()).sum();
    /// assert_eq!(sum, 3);
    /// ```
    pub fn values(&self) -> impl Iterator<Item = &Value> + '_ {
        self.entries.iter().map(|(_, v)| v)
    }
}

impl PartialEq for Map {
    fn eq(&self, other: &Map) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

impl std::ops::Index<&str> for Map {
    type Output = Value;
    /// Panics if `key` is missing.
    fn index(&self, key: &str) -> &Value {
        self.get(key).unwrap_or_else(|| panic!("key {key:?} not in map"))
    }
}

impl<K: Into<String>, V: Into<Value>> FromIterator<(K, V)> for Map {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Map {
        let mut m = Map::new();
        m.extend(iter);
        m
    }
}

impl<K: Into<String>, V: Into<Value>> Extend<(K, V)> for Map {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        for (k, v) in iter {
            self.insert(k, v);
        }
    }
}

/// Borrowing iterator over a [`Map`], created by [`Map::iter`].
///
/// ```
/// let m: stdkit_json::Map = [("a", 1), ("b", 2)].into_iter().collect();
/// let it: stdkit_json::map::Iter<'_> = m.iter();
/// assert_eq!(it.len(), 2);
/// ```
#[derive(Clone, Debug)]
pub struct Iter<'a>(std::slice::Iter<'a, (String, Value)>);

impl<'a> Iterator for Iter<'a> {
    type Item = (&'a str, &'a Value);
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(k, v)| (k.as_str(), v))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for Iter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back().map(|(k, v)| (k.as_str(), v))
    }
}

impl ExactSizeIterator for Iter<'_> {}

impl<'a> IntoIterator for &'a Map {
    type Item = (&'a str, &'a Value);
    type IntoIter = Iter<'a>;
    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

/// Owning iterator over a [`Map`].
///
/// ```
/// let m: stdkit_json::Map = [("a", 1)].into_iter().collect();
/// let pairs: Vec<(String, stdkit_json::Value)> = m.into_iter().collect();
/// assert_eq!(pairs[0].0, "a");
/// ```
#[derive(Debug)]
pub struct IntoIter(std::vec::IntoIter<(String, Value)>);

impl Iterator for IntoIter {
    type Item = (String, Value);
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for IntoIter {}

impl IntoIterator for Map {
    type Item = (String, Value);
    type IntoIter = IntoIter;
    fn into_iter(self) -> IntoIter {
        IntoIter(self.entries.into_iter())
    }
}
