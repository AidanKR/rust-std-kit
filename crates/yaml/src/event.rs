//! Parser events.

/// How a scalar was written.
///
/// ```
/// use stdkit_yaml::{parse_events, Event, ScalarStyle};
/// let ev = parse_events("'a'").unwrap();
/// assert!(matches!(&ev[2], Event::Scalar { style: ScalarStyle::SingleQuoted, .. }));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarStyle {
    /// `plain`
    Plain,
    /// `'single'`
    SingleQuoted,
    /// `"double"`
    DoubleQuoted,
    /// `|` block
    Literal,
    /// `>` block
    Folded,
}

/// One parser event, as defined by the YAML 1.2 spec's serialization model.
///
/// ```
/// use stdkit_yaml::{parse_events, Event};
/// let ev = parse_events("- a").unwrap();
/// assert_eq!(ev.first(), Some(&Event::StreamStart));
/// assert_eq!(ev.last(), Some(&Event::StreamEnd));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Start of input.
    StreamStart,
    /// End of input.
    StreamEnd,
    /// Start of a document; `explicit` if it began with `---`.
    DocumentStart {
        /// Began with `---`.
        explicit: bool,
    },
    /// End of a document; `explicit` if it ended with `...`.
    DocumentEnd {
        /// Ended with `...`.
        explicit: bool,
    },
    /// Start of a sequence.
    SequenceStart {
        /// `&anchor`, if any.
        anchor: Option<String>,
        /// Resolved tag, if any.
        tag: Option<String>,
        /// Written as `[...]`.
        flow: bool,
    },
    /// End of a sequence.
    SequenceEnd,
    /// Start of a mapping.
    MappingStart {
        /// `&anchor`, if any.
        anchor: Option<String>,
        /// Resolved tag, if any.
        tag: Option<String>,
        /// Written as `{...}`.
        flow: bool,
    },
    /// End of a mapping.
    MappingEnd,
    /// A scalar.
    Scalar {
        /// `&anchor`, if any.
        anchor: Option<String>,
        /// Resolved tag, if any (`!` for the non-specific tag).
        tag: Option<String>,
        /// The scalar content after escapes, folding and chomping.
        value: String,
        /// Presentation style.
        style: ScalarStyle,
    },
    /// `*alias`.
    Alias(String),
}

impl Event {
    /// The event in yaml-test-suite `test.event` notation.
    ///
    /// ```
    /// use stdkit_yaml::parse_events;
    /// let lines: Vec<String> = parse_events("--- &a [x, \"y\\tz\"]")
    ///     .unwrap().iter().map(|e| e.to_test_event()).collect();
    /// assert_eq!(lines, ["+STR", "+DOC ---", "+SEQ [] &a", "=VAL :x", "=VAL \"y\\tz", "-SEQ", "-DOC", "-STR"]);
    /// ```
    pub fn to_test_event(&self) -> String {
        fn props(out: &mut String, anchor: &Option<String>, tag: &Option<String>) {
            if let Some(a) = anchor {
                out.push_str(" &");
                out.push_str(a);
            }
            if let Some(t) = tag {
                out.push_str(" <");
                out.push_str(t);
                out.push('>');
            }
        }
        match self {
            Event::StreamStart => "+STR".into(),
            Event::StreamEnd => "-STR".into(),
            Event::DocumentStart { explicit } => if *explicit { "+DOC ---" } else { "+DOC" }.into(),
            Event::DocumentEnd { explicit } => if *explicit { "-DOC ..." } else { "-DOC" }.into(),
            Event::SequenceStart { anchor, tag, flow } => {
                let mut s = String::from(if *flow { "+SEQ []" } else { "+SEQ" });
                props(&mut s, anchor, tag);
                s
            }
            Event::SequenceEnd => "-SEQ".into(),
            Event::MappingStart { anchor, tag, flow } => {
                let mut s = String::from(if *flow { "+MAP {}" } else { "+MAP" });
                props(&mut s, anchor, tag);
                s
            }
            Event::MappingEnd => "-MAP".into(),
            Event::Scalar { anchor, tag, value, style } => {
                let mut s = String::from("=VAL");
                props(&mut s, anchor, tag);
                s.push(' ');
                s.push(match style {
                    ScalarStyle::Plain => ':',
                    ScalarStyle::SingleQuoted => '\'',
                    ScalarStyle::DoubleQuoted => '"',
                    ScalarStyle::Literal => '|',
                    ScalarStyle::Folded => '>',
                });
                for c in value.chars() {
                    match c {
                        '\\' => s.push_str("\\\\"),
                        '\n' => s.push_str("\\n"),
                        '\t' => s.push_str("\\t"),
                        '\r' => s.push_str("\\r"),
                        '\u{8}' => s.push_str("\\b"),
                        _ => s.push(c),
                    }
                }
                s
            }
            Event::Alias(name) => format!("=ALI *{name}"),
        }
    }
}
