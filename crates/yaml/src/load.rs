//! Loader: events → [`Yaml`] values with YAML 1.2 core-schema resolution.

use std::collections::HashMap;

use crate::error::{Error, Mark, Result};
use crate::event::{Event, ScalarStyle};
use crate::parser::Parser;
use crate::schema11::{apply_merges, resolve_plain_11, MERGE_TAG};
use crate::value::Yaml;

const CORE: &str = "tag:yaml.org,2002:";

/// How untagged plain scalars are resolved.
///
/// ```
/// use stdkit_yaml::{load_all_with, LoadOptions, Schema, Yaml};
/// let text = "[yes, 0777, 0o17, 1e3, 2001-12-14]";
/// let core = &load_all_with(text, &LoadOptions::default()).unwrap()[0];
/// assert_eq!(core[0], Yaml::String("yes".into()));
/// assert_eq!(core[1], Yaml::Int(777));
/// let y11 = &load_all_with(text, &LoadOptions::default().with_schema(Schema::Yaml11)).unwrap()[0];
/// assert_eq!(y11[0], Yaml::Bool(true));
/// assert_eq!(y11[1], Yaml::Int(511));
/// assert_eq!(y11[2], Yaml::String("0o17".into()));
/// assert_eq!(y11[3], Yaml::String("1e3".into())); // PyYAML needs a '.' in floats
/// assert_eq!(y11[4].tag(), Some("tag:yaml.org,2002:timestamp"));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Schema {
    /// YAML 1.2.2 core schema (npm `yaml`, `serde_yaml`).
    #[default]
    Core,
    /// YAML 1.1 as resolved by PyYAML 6.0.3's SafeLoader: `yes`/`on` bools, `0777` octal,
    /// `0b`, base-60, `_` separators, timestamps (kept as tagged text), `<<` merge keys.
    Yaml11,
}

/// Limits for [`load_all_with`].
///
/// ```
/// use stdkit_yaml::{load_all_with, LoadOptions};
/// let bomb = "a: &a [x, x]\nb: &b [*a, *a]\nc: [*b, *b]\n";
/// let opts = LoadOptions::default().with_max_alias_nodes(10);
/// assert!(load_all_with(bomb, &opts).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct LoadOptions {
    /// Total nodes that alias expansion may copy (guards against "billion laughs"). Default 1,000,000.
    pub max_alias_nodes: usize,
    /// Allow duplicate mapping keys (last value wins, like PyYAML). Default false (error, like npm `yaml`).
    pub allow_duplicate_keys: bool,
    /// Plain-scalar resolution rules. Default [`Schema::Core`].
    pub schema: Schema,
    /// Apply `<<` merge keys. Default false; [`with_schema`](Self::with_schema)`(Schema::Yaml11)` turns it on.
    pub merge_keys: bool,
}

impl Default for LoadOptions {
    fn default() -> LoadOptions {
        LoadOptions { max_alias_nodes: 1_000_000, allow_duplicate_keys: false, schema: Schema::Core, merge_keys: false }
    }
}

impl LoadOptions {
    /// Sets [`max_alias_nodes`](Self::max_alias_nodes).
    ///
    /// ```
    /// assert_eq!(stdkit_yaml::LoadOptions::default().with_max_alias_nodes(5).max_alias_nodes, 5);
    /// ```
    pub fn with_max_alias_nodes(mut self, n: usize) -> LoadOptions {
        self.max_alias_nodes = n;
        self
    }

    /// Sets [`allow_duplicate_keys`](Self::allow_duplicate_keys).
    ///
    /// ```
    /// use stdkit_yaml::{load_all_with, LoadOptions};
    /// assert!(load_all_with("a: 1\na: 2", &LoadOptions::default()).is_err());
    /// let docs = load_all_with("a: 1\na: 2", &LoadOptions::default().with_allow_duplicate_keys(true)).unwrap();
    /// assert_eq!(docs[0]["a"].as_i64(), Some(2));
    /// ```
    pub fn with_allow_duplicate_keys(mut self, on: bool) -> LoadOptions {
        self.allow_duplicate_keys = on;
        self
    }

    /// Sets [`schema`](Self::schema); [`Schema::Yaml11`] also enables merge keys.
    ///
    /// ```
    /// use stdkit_yaml::{LoadOptions, Schema};
    /// let o = LoadOptions::default().with_schema(Schema::Yaml11);
    /// assert!(o.merge_keys);
    /// ```
    pub fn with_schema(mut self, schema: Schema) -> LoadOptions {
        self.schema = schema;
        self.merge_keys = schema == Schema::Yaml11;
        self
    }

    /// Sets [`merge_keys`](Self::merge_keys).
    ///
    /// ```
    /// use stdkit_yaml::{load_all_with, LoadOptions};
    /// let text = "base: &b {x: 1, y: 2}\nitem:\n  <<: *b\n  y: 3\n";
    /// let docs = load_all_with(text, &LoadOptions::default().with_merge_keys(true)).unwrap();
    /// assert_eq!(docs[0]["item"]["x"].as_i64(), Some(1));
    /// assert_eq!(docs[0]["item"]["y"].as_i64(), Some(3));
    /// ```
    pub fn with_merge_keys(mut self, on: bool) -> LoadOptions {
        self.merge_keys = on;
        self
    }
}

/// Loads a single-document stream (Python `yaml.safe_load`). An empty stream is `Null`;
/// more than one document is an error.
///
/// ```
/// let y = stdkit_yaml::load("a: [1, 0o17, 0x1f, 1e3, .nan, 'x', yes]").unwrap();
/// assert_eq!(y["a"][1].as_i64(), Some(15));
/// assert_eq!(y["a"][3].as_f64(), Some(1000.0));
/// assert!(y["a"][4].as_f64().unwrap().is_nan());
/// assert_eq!(y["a"][6].as_str(), Some("yes")); // YAML 1.2: `yes` is a string
/// assert!(stdkit_yaml::load("--- 1\n--- 2").is_err());
/// ```
pub fn load(input: &str) -> Result<Yaml> {
    let mut docs = load_all(input)?;
    match docs.len() {
        0 => Ok(Yaml::Null),
        1 => Ok(docs.pop().expect("one document")),
        n => Err(Error::new(format!("expected a single document, found {n}"), Mark::default())),
    }
}

/// Loads every document (Python `yaml.safe_load_all`).
///
/// ```
/// let docs = stdkit_yaml::load_all("--- a\n--- [b]\n...\n").unwrap();
/// assert_eq!(docs.len(), 2);
/// assert_eq!(docs[1][0].as_str(), Some("b"));
/// ```
pub fn load_all(input: &str) -> Result<Vec<Yaml>> {
    load_all_with(input, &LoadOptions::default())
}

/// [`load_all`] with options.
///
/// ```
/// use stdkit_yaml::{load_all_with, LoadOptions};
/// let docs = load_all_with("x: &a 1\ny: *a", &LoadOptions::default()).unwrap();
/// assert_eq!(docs[0]["y"].as_i64(), Some(1));
/// ```
pub fn load_all_with(input: &str, opts: &LoadOptions) -> Result<Vec<Yaml>> {
    let mut parser = Parser::new(input)?;
    let mut loader = Loader { opts: *opts, anchors: HashMap::new(), stack: Vec::new(), copied: 0, docs: Vec::new() };
    while let Some((ev, mark)) = parser.next_event()? {
        loader.event(ev, mark)?;
    }
    Ok(loader.docs)
}

enum Frame {
    Seq { anchor: Option<String>, tag: Option<String>, items: Vec<Yaml> },
    Map { anchor: Option<String>, tag: Option<String>, entries: Vec<(Yaml, Yaml)>, key: Option<Yaml>, index: KeyIndex },
}

/// Finds an equal key among a mapping's entries without scanning them all: scalar keys by
/// hash, other keys (sequences, mappings, tagged nodes, NaN) by a scan of those only.
#[derive(Default)]
struct KeyIndex {
    scalars: HashMap<u64, Vec<usize>>,
    others: Vec<usize>,
}

fn scalar_hash(k: &Yaml) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match k {
        Yaml::Null => 0u8.hash(&mut h),
        Yaml::Bool(b) => (1u8, b).hash(&mut h),
        Yaml::Int(i) => (2u8, i).hash(&mut h),
        // `==` on floats: 0.0 == -0.0, NaN never equal (so it goes to `others`, and never matches)
        Yaml::Float(f) if f.is_nan() => return None,
        Yaml::Float(f) => (3u8, if *f == 0.0 { 0 } else { f.to_bits() }).hash(&mut h),
        Yaml::String(s) => (4u8, s).hash(&mut h),
        _ => return None,
    }
    Some(h.finish())
}

impl KeyIndex {
    fn find(&self, entries: &[(Yaml, Yaml)], k: &Yaml) -> Option<usize> {
        let cands = match scalar_hash(k) {
            Some(h) => self.scalars.get(&h).map_or(&[][..], Vec::as_slice),
            None => &self.others[..],
        };
        cands.iter().copied().find(|&i| entries[i].0 == *k)
    }

    fn push(&mut self, k: &Yaml, i: usize) {
        match scalar_hash(k) {
            Some(h) => self.scalars.entry(h).or_default().push(i),
            None => self.others.push(i),
        }
    }
}

struct Loader {
    opts: LoadOptions,
    /// Anchored node and its node count.
    anchors: HashMap<String, (Yaml, usize)>,
    stack: Vec<Frame>,
    copied: usize,
    docs: Vec<Yaml>,
}

fn node_count(y: &Yaml) -> usize {
    match y {
        Yaml::Seq(s) => 1 + s.iter().map(node_count).sum::<usize>(),
        Yaml::Map(m) => 1 + m.iter().map(|(k, v)| node_count(k) + node_count(v)).sum::<usize>(),
        Yaml::Tagged(_, inner) => node_count(inner),
        _ => 1,
    }
}

impl Loader {
    fn event(&mut self, ev: Event, mark: Mark) -> Result<()> {
        match ev {
            Event::StreamStart | Event::StreamEnd | Event::DocumentStart { .. } => Ok(()),
            Event::DocumentEnd { .. } => {
                self.anchors.clear();
                Ok(())
            }
            Event::Alias(name) => {
                let (node, count) = self
                    .anchors
                    .get(&name)
                    .ok_or_else(|| Error::new(format!("unknown alias *{name}"), mark))?;
                // Check the budget before copying, so a huge expansion is never built.
                self.copied += *count;
                if self.copied > self.opts.max_alias_nodes {
                    return Err(Error::new("alias expansion exceeds max_alias_nodes", mark));
                }
                let node = node.clone();
                self.add(node, mark)
            }
            Event::Scalar { anchor, tag, value, style } => {
                let node = scalar(tag.as_deref(), value, style, mark, &self.opts)?;
                self.finish(anchor, node, mark)
            }
            Event::SequenceStart { anchor, tag, .. } => {
                self.stack.push(Frame::Seq { anchor, tag, items: Vec::new() });
                Ok(())
            }
            Event::MappingStart { anchor, tag, .. } => {
                self.stack.push(Frame::Map { anchor, tag, entries: Vec::new(), key: None, index: KeyIndex::default() });
                Ok(())
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let (anchor, node) = match self.stack.pop() {
                    Some(Frame::Seq { anchor, tag, items }) => (anchor, collection(tag, Yaml::Seq(items), "seq", mark)?),
                    Some(Frame::Map { anchor, tag, entries, .. }) => {
                        let entries = if self.opts.merge_keys { apply_merges(entries, mark)? } else { entries };
                        (anchor, collection(tag, Yaml::Map(entries), "map", mark)?)
                    }
                    None => return Err(Error::new("unbalanced collection end", mark)),
                };
                self.finish(anchor, node, mark)
            }
        }
    }

    fn finish(&mut self, anchor: Option<String>, node: Yaml, mark: Mark) -> Result<()> {
        if let Some(a) = anchor {
            let count = node_count(&node);
            self.anchors.insert(a, (node.clone(), count));
        }
        self.add(node, mark)
    }

    fn add(&mut self, node: Yaml, mark: Mark) -> Result<()> {
        // A `<<` that is not a mapping key is just the string "<<".
        let plain = |n: Yaml| match n {
            Yaml::Tagged(t, inner) if t == MERGE_TAG => *inner,
            other => other,
        };
        match self.stack.last_mut() {
            None => self.docs.push(plain(node)),
            Some(Frame::Seq { items, .. }) => items.push(plain(node)),
            Some(Frame::Map { entries, key, index, .. }) => match key.take() {
                None => *key = Some(node),
                Some(k) => {
                    let node = plain(node);
                    let is_merge = matches!(&k, Yaml::Tagged(t, _) if t == MERGE_TAG);
                    if let Some(i) = index.find(entries, &k).filter(|_| !is_merge) {
                        if !self.opts.allow_duplicate_keys {
                            return Err(Error::new("duplicate mapping key", mark));
                        }
                        entries[i].1 = node;
                    } else {
                        index.push(&k, entries.len());
                        entries.push((k, node));
                    }
                }
            },
        }
        Ok(())
    }
}

fn collection(tag: Option<String>, node: Yaml, kind: &str, mark: Mark) -> Result<Yaml> {
    match tag.as_deref() {
        None | Some("!") => Ok(node),
        Some(t) if t == format!("{CORE}{kind}") => Ok(node),
        Some(t) if t.starts_with(CORE) && matches!(&t[CORE.len()..], "str" | "int" | "float" | "bool" | "null" | "seq" | "map") => {
            Err(Error::new(format!("tag {t} cannot be applied to a {kind}"), mark))
        }
        Some(t) => Ok(Yaml::Tagged(t.to_string(), Box::new(node))),
    }
}

fn scalar(tag: Option<&str>, value: String, style: ScalarStyle, mark: Mark, opts: &LoadOptions) -> Result<Yaml> {
    let bad = |what: &str| Err(Error::new(format!("{value:?} is not a valid {what}"), mark));
    let resolve_plain = |v: String| match opts.schema {
        Schema::Core if opts.merge_keys && v == "<<" => Yaml::Tagged(MERGE_TAG.into(), Box::new(Yaml::String(v))),
        Schema::Core => resolve_plain(v),
        Schema::Yaml11 => resolve_plain_11(v, opts.merge_keys),
    };
    match tag {
        None if style == ScalarStyle::Plain => Ok(resolve_plain(value)),
        None | Some("!") => Ok(Yaml::String(value)),
        Some(t) if t.starts_with(CORE) => match &t[CORE.len()..] {
            "str" => Ok(Yaml::String(value)),
            "null" => match resolve_plain(value.clone()) {
                Yaml::Null => Ok(Yaml::Null),
                _ => bad("null"),
            },
            "bool" => match resolve_plain(value.clone()) {
                b @ Yaml::Bool(_) => Ok(b),
                _ => bad("bool"),
            },
            "int" => match resolve_plain(value.clone()) {
                i @ Yaml::Int(_) => Ok(i),
                _ => bad("int"),
            },
            "float" => match resolve_plain(value.clone()) {
                Yaml::Int(i) => Ok(Yaml::Float(i as f64)),
                f @ Yaml::Float(_) => Ok(f),
                _ => bad("float"),
            },
            "seq" | "map" => Err(Error::new(format!("tag {t} cannot be applied to a scalar"), mark)),
            _ => Ok(Yaml::Tagged(t.to_string(), Box::new(Yaml::String(value)))),
        },
        Some(t) => Ok(Yaml::Tagged(t.to_string(), Box::new(Yaml::String(value)))),
    }
}

/// YAML 1.2.2 core schema (spec 10.3.2) for an untagged plain scalar.
pub(crate) fn resolve_plain(s: String) -> Yaml {
    match s.as_str() {
        "" | "~" | "null" | "Null" | "NULL" => return Yaml::Null,
        "true" | "True" | "TRUE" => return Yaml::Bool(true),
        "false" | "False" | "FALSE" => return Yaml::Bool(false),
        ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF" => return Yaml::Float(f64::INFINITY),
        "-.inf" | "-.Inf" | "-.INF" => return Yaml::Float(f64::NEG_INFINITY),
        ".nan" | ".NaN" | ".NAN" => return Yaml::Float(f64::NAN),
        _ => {}
    }
    let digits = |t: &str, radix: u32| !t.is_empty() && t.chars().all(|c| c.is_digit(radix));
    if let Some(oct) = s.strip_prefix("0o").filter(|t| digits(t, 8)) {
        return int_or_float(i64::from_str_radix(oct, 8).ok(), &s);
    }
    if let Some(hex) = s.strip_prefix("0x").filter(|t| digits(t, 16)) {
        return int_or_float(i64::from_str_radix(hex, 16).ok(), &s);
    }
    let unsigned = s.strip_prefix(['-', '+']).unwrap_or(&s);
    if digits(unsigned, 10) {
        return int_or_float(s.trim_start_matches('+').parse().ok(), &s);
    }
    if is_core_float(unsigned)
        && let Ok(f) = s.parse::<f64>()
    {
        return Yaml::Float(f);
    }
    Yaml::String(s)
}

/// Integers that overflow `i64` become the nearest `f64`.
fn int_or_float(i: Option<i64>, text: &str) -> Yaml {
    if let Some(i) = i {
        return Yaml::Int(i);
    }
    let (neg, body) = match text.strip_prefix('-') {
        Some(b) => (true, b),
        None => (false, text.trim_start_matches('+')),
    };
    let v = match body.get(..2) {
        Some("0o") => radix_to_f64(&body[2..], 8),
        Some("0x") => radix_to_f64(&body[2..], 16),
        _ => body.parse::<f64>().unwrap_or(f64::INFINITY),
    };
    Yaml::Float(if neg { -v } else { v })
}

/// Correctly rounded while the value fits `u128`; beyond that, float accumulation.
fn radix_to_f64(digits: &str, radix: u32) -> f64 {
    match u128::from_str_radix(digits, radix) {
        Ok(v) => v as f64,
        Err(_) => digits.chars().fold(0.0, |acc, c| acc * f64::from(radix) + f64::from(c.to_digit(radix).unwrap_or(0))),
    }
}

/// `( \.[0-9]+ | [0-9]+ ( \.[0-9]* )? ) ( [eE] [-+]? [0-9]+ )?`
fn is_core_float(t: &str) -> bool {
    let (mant, exp) = match t.find(['e', 'E']) {
        Some(i) => (&t[..i], Some(&t[i + 1..])),
        None => (t, None),
    };
    let mant_ok = match mant.split_once('.') {
        Some((int, frac)) => {
            int.chars().all(|c| c.is_ascii_digit())
                && frac.chars().all(|c| c.is_ascii_digit())
                && (!int.is_empty() || !frac.is_empty())
        }
        None => !mant.is_empty() && mant.chars().all(|c| c.is_ascii_digit()),
    };
    let exp_ok = exp.is_none_or(|e| {
        let e = e.strip_prefix(['-', '+']).unwrap_or(e);
        !e.is_empty() && e.chars().all(|c| c.is_ascii_digit())
    });
    mant_ok && exp_ok
}
