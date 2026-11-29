//! The loaded YAML value type.

use std::ops::Index;

/// A YAML node after core-schema resolution.
///
/// ```
/// use stdkit_yaml::{load, Yaml};
/// let y = load("name: kit\nver: [1, 2.5]\nok: true\nnone: ~\n").unwrap();
/// assert_eq!(y["name"].as_str(), Some("kit"));
/// assert_eq!(y["ver"][0].as_i64(), Some(1));
/// assert_eq!(y["ver"][1].as_f64(), Some(2.5));
/// assert_eq!(y["ok"].as_bool(), Some(true));
/// assert!(y["none"].is_null());
/// assert!(y["missing"].is_null()); // indexing never panics
/// assert!(matches!(y, Yaml::Map(_)));
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Yaml {
    /// `null`, `~`, empty node.
    #[default]
    Null,
    /// `true` / `false`.
    Bool(bool),
    /// Integer (`12`, `0o14`, `0xC`). Values outside `i64` load as [`Yaml::Float`].
    Int(i64),
    /// Float, including `.inf`, `-.inf`, `.nan`.
    Float(f64),
    /// String.
    String(String),
    /// Sequence.
    Seq(Vec<Yaml>),
    /// Mapping in document order. Keys may be any node.
    Map(Vec<(Yaml, Yaml)>),
    /// A node with a tag outside the core schema, e.g. `!point {x: 1}`.
    Tagged(String, Box<Yaml>),
}

static NULL: Yaml = Yaml::Null;

impl Yaml {
    /// True for `null`.
    ///
    /// ```
    /// assert!(stdkit_yaml::load("~").unwrap().is_null());
    /// ```
    pub fn is_null(&self) -> bool {
        matches!(self, Yaml::Null)
    }

    /// The bool, if this is a bool.
    ///
    /// ```
    /// assert_eq!(stdkit_yaml::load("false").unwrap().as_bool(), Some(false));
    /// ```
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Yaml::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The integer, if this is an integer.
    ///
    /// ```
    /// assert_eq!(stdkit_yaml::load("0x1F").unwrap().as_i64(), Some(31));
    /// ```
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Yaml::Int(i) => Some(*i),
            _ => None,
        }
    }

    /// Any number as `f64`.
    ///
    /// ```
    /// assert_eq!(stdkit_yaml::load("3").unwrap().as_f64(), Some(3.0));
    /// assert_eq!(stdkit_yaml::load("-.inf").unwrap().as_f64(), Some(f64::NEG_INFINITY));
    /// ```
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Yaml::Int(i) => Some(*i as f64),
            Yaml::Float(f) => Some(*f),
            _ => None,
        }
    }

    /// The string, if this is a string.
    ///
    /// ```
    /// assert_eq!(stdkit_yaml::load("'007'").unwrap().as_str(), Some("007"));
    /// ```
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Yaml::String(s) => Some(s),
            _ => None,
        }
    }

    /// The items, if this is a sequence.
    ///
    /// ```
    /// assert_eq!(stdkit_yaml::load("- a\n- b").unwrap().as_seq().map(Vec::len), Some(2));
    /// ```
    pub fn as_seq(&self) -> Option<&Vec<Yaml>> {
        match self {
            Yaml::Seq(s) => Some(s),
            _ => None,
        }
    }

    /// The entries, if this is a mapping.
    ///
    /// ```
    /// let y = stdkit_yaml::load("{a: 1}").unwrap();
    /// assert_eq!(y.as_map().unwrap()[0].0.as_str(), Some("a"));
    /// ```
    pub fn as_map(&self) -> Option<&Vec<(Yaml, Yaml)>> {
        match self {
            Yaml::Map(m) => Some(m),
            _ => None,
        }
    }

    /// Mapping lookup by string key; `None` if missing or not a mapping.
    ///
    /// ```
    /// let y = stdkit_yaml::load("a: 1").unwrap();
    /// assert!(y.get("a").is_some());
    /// assert!(y.get("b").is_none());
    /// ```
    pub fn get(&self, key: &str) -> Option<&Yaml> {
        self.as_map()?.iter().find(|(k, _)| k.as_str() == Some(key)).map(|(_, v)| v)
    }

    /// The tag of a [`Yaml::Tagged`] node.
    ///
    /// ```
    /// let y = stdkit_yaml::load("!point {x: 1}").unwrap();
    /// assert_eq!(y.tag(), Some("!point"));
    /// ```
    pub fn tag(&self) -> Option<&str> {
        match self {
            Yaml::Tagged(t, _) => Some(t),
            _ => None,
        }
    }

    /// The node without a non-core tag (returns `self` for untagged nodes).
    ///
    /// ```
    /// let y = stdkit_yaml::load("!point {x: 1}").unwrap();
    /// assert_eq!(y.untagged()["x"].as_i64(), Some(1));
    /// ```
    pub fn untagged(&self) -> &Yaml {
        match self {
            Yaml::Tagged(_, inner) => inner.untagged(),
            other => other,
        }
    }
}

impl Index<&str> for Yaml {
    type Output = Yaml;
    /// Mapping value for a string key, or `Null`. Looks through non-core tags.
    fn index(&self, key: &str) -> &Yaml {
        self.untagged().get(key).unwrap_or(&NULL)
    }
}

impl Index<usize> for Yaml {
    type Output = Yaml;
    /// Sequence item, or `Null`. Looks through non-core tags.
    fn index(&self, i: usize) -> &Yaml {
        self.untagged().as_seq().and_then(|s| s.get(i)).unwrap_or(&NULL)
    }
}
