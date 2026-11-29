//! Finding date and time phrases in running text.

use crate::civil::DateTime;
use crate::eval::{resolve, Parsed};
use crate::grammar::{tokenize, Comp, P};

/// A phrase found by [`find`]: its byte range in the text and its value.
///
/// ```
/// let now = stdkit_date::DateTime::new(2026, 11, 30, 9, 0, 0).unwrap();
/// let f = &stdkit_date::find("Let's meet tomorrow at 5pm.", now)[0];
/// assert_eq!((f.start, f.end), (11, 26));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    /// Byte offset of the first char.
    pub start: usize,
    /// Byte offset just past the last char.
    pub end: usize,
    /// The resolved value.
    pub parsed: Parsed,
}

/// A one-word phrase that is usually not a date in running text ("Sat", "Wed", "second",
/// "may"); a month name counts only written in full and capitalized, and never "May".
fn doubtful(words: &[&str], tokens: usize, original: &str) -> bool {
    let sure = ["now", "today", "tonight", "tomorrow", "yesterday", "noon", "midnight", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
    if tokens != 1 || words.len() != 1 || sure.contains(&words[0]) {
        return false;
    }
    let month = crate::grammar::month(words[0]).is_some_and(|m| crate::grammar::MONTHS[m as usize - 1] == words[0]);
    !(month && words[0] != "may" && original.starts_with(|c: char| c.is_uppercase()))
}

/// Every date or time phrase in `text`, longest first at each position, left to right.
///
/// ```
/// let now = stdkit_date::DateTime::new(2026, 11, 30, 9, 0, 0).unwrap();
/// let text = "Due Jan 5, 2027 or the day after tomorrow at noon; you may ask.";
/// let texts: Vec<_> = stdkit_date::find(text, now).iter().map(|f| &text[f.start..f.end]).collect();
/// assert_eq!(texts, ["Jan 5, 2027", "the day after tomorrow at noon"]);
/// ```
pub fn find(text: &str, reference: DateTime) -> Vec<Found> {
    let t = tokenize(text);
    let p = P { t: &t };
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() {
        // grow the phrase part by part (connectors only between parts)
        let mut comps: Vec<Comp> = Vec::new();
        let mut j = i;
        let mut best: Option<(usize, Parsed)> = None;
        loop {
            let mut k = j;
            if !comps.is_empty() {
                while k < t.len() && p.connector(k) {
                    k += 1;
                }
            }
            let Some((c, next)) = p.part(k) else { break };
            comps.extend(c);
            let end = next;
            j = next;
            let words: Vec<&str> = t[i..end].iter().filter_map(|x| if let crate::grammar::K::Word(w) = &x.k { Some(w.as_str()) } else { None }).collect();
            if let Some(v) = resolve(&comps, reference).filter(|_| !doubtful(&words, end - i, &text[t[i].start..t[end - 1].end])) {
                best = Some((end, v));
            }
        }
        match best {
            Some((e, parsed)) => {
                // include a leading "at" / "on" right before the phrase
                let first = if i > 0 && p.lead(i - 1) && out.last().is_none_or(|f: &Found| f.end <= t[i - 1].start) { i - 1 } else { i };
                out.push(Found { start: t[first].start, end: t[e - 1].end, parsed });
                i = e;
            }
            None => i += 1,
        }
    }
    out
}
