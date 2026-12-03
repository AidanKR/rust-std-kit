//! semchunk 4.1.1's `chunk` (MIT License), step for step: split at the most meaningful
//! separator present (newline runs, tabs, whitespace runs, whitespace after punctuation,
//! punctuation, then chars), merge pieces by a binary search on token counts, recurse into
//! pieces that are too long. Indices are chars, as in Python.

use crate::pyspace;

const STRUCTURAL: [&str; 25] = [".", "?", "!", ";", ",", "(", ")", "[", "]", "“", "”", "‘", "’", "'", "\"", "`", "*", ":", "—", "…", "/", "\\", "–", "&", "-"];

type Counter<'a> = &'a dyn Fn(&str) -> usize;

fn s(c: &[char]) -> String {
    c.iter().collect()
}

/// Python `text[a:b]` (b may be negative or before a).
fn py_slice(t: &[char], a: i64, b: i64) -> &[char] {
    let n = t.len() as i64;
    let fix = |x: i64| if x < 0 { (x + n).max(0) } else { x.min(n) };
    let (a, b) = (fix(a), fix(b));
    if b <= a { &[] } else { &t[a as usize..b as usize] }
}

fn is_space_str(t: &[char]) -> bool {
    !t.is_empty() && t.iter().all(|&c| pyspace(c))
}

/// Longest run (first of the longest) of chars satisfying `f`, at least `min` long.
fn longest_run(t: &[char], f: impl Fn(char) -> bool, min: usize) -> Option<Vec<char>> {
    let mut best: Option<(usize, usize)> = None;
    let mut i = 0;
    while i < t.len() {
        if f(t[i]) {
            let start = i;
            while i < t.len() && f(t[i]) {
                i += 1;
            }
            if i - start >= min && best.is_none_or(|(a, b)| i - start > b - a) {
                best = Some((start, i));
            }
        } else {
            i += 1;
        }
    }
    best.map(|(a, b)| t[a..b].to_vec())
}

fn split_on(t: &[char], sep: &[char]) -> Vec<Vec<char>> {
    if sep.is_empty() {
        return t.iter().map(|&c| vec![c]).collect();
    }
    let mut out = Vec::new();
    let (mut last, mut i) = (0, 0);
    while i + sep.len() <= t.len() {
        if &t[i..i + sep.len()] == sep {
            out.push(t[last..i].to_vec());
            i += sep.len();
            last = i;
        } else {
            i += 1;
        }
    }
    out.push(t[last..].to_vec());
    out
}

/// semchunk `_split_text`: (splitter, splitter is whitespace, pieces).
fn split_text(t: &[char]) -> (Vec<char>, bool, Vec<Vec<char>>) {
    let nl = |c: char| c == '\n' || c == '\r';
    let splitter: Vec<char> = if t.iter().any(|&c| nl(c)) {
        longest_run(t, nl, 2).unwrap_or_else(|| vec![*t.iter().find(|&&c| nl(c)).expect("present")])
    } else if t.contains(&'\t') {
        longest_run(t, |c| c == '\t', 2).unwrap_or(vec!['\t'])
    } else if let Some(&ws) = t.iter().find(|&&c| pyspace(c)) {
        match longest_run(t, pyspace, 2) {
            Some(run) => run,
            None => {
                // whitespace right after punctuation, splitting only there
                for p in STRUCTURAL {
                    let p: Vec<char> = p.chars().collect();
                    let found = (0..t.len()).find(|&i| t[i..].starts_with(&p) && t.get(i + p.len()).is_some_and(|&c| pyspace(c)));
                    if let Some(i) = found {
                        let sp = t[i + p.len()];
                        let mut out = Vec::new();
                        let mut last = 0;
                        for j in 0..t.len() {
                            if t[j] == sp && j >= p.len() && t[j - p.len()..j] == p[..] {
                                out.push(t[last..j].to_vec());
                                last = j + 1;
                            }
                        }
                        out.push(t[last..].to_vec());
                        return (vec![sp], true, out);
                    }
                }
                vec![ws]
            }
        }
    } else {
        match STRUCTURAL.iter().map(|p| p.chars().collect::<Vec<char>>()).find(|p| t.windows(p.len()).any(|w| w == &p[..])) {
            Some(p) => return (p.clone(), false, split_on(t, &p)),
            None => return (Vec::new(), true, t.iter().map(|&c| vec![c]).collect()),
        }
    };
    let parts = split_on(t, &splitter);
    (splitter, true, parts)
}

/// semchunk `merge_splits`.
fn merge(t: &[char], starts: &[i64], sep_len: i64, chunk_size: usize, counter: Counter, start: usize, high: usize) -> (usize, Vec<char>) {
    let mut average = 0.2f64;
    let (mut low, mut high) = (start, high);
    let offset = starts[start];
    let mut target = offset as f64 + chunk_size as f64 * average;
    while low < high {
        let i = low + starts[low..high].partition_point(|&x| (x as f64) < target);
        let mid = i.min(high - 1);
        let tokens = counter(&s(py_slice(t, starts[start], starts[mid] - sep_len)));
        let local_cum = starts[mid] - offset;
        if local_cum != 0 && tokens > 0 {
            average = local_cum as f64 / tokens as f64;
            target = offset as f64 + chunk_size as f64 * average;
        }
        if tokens > chunk_size {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    let end = low - 1;
    (end, py_slice(t, starts[start], starts[end] - sep_len).to_vec())
}

fn chunk_rec(t: &[char], size: usize, counter: Counter, base: i64) -> (Vec<Vec<char>>, Vec<(i64, i64)>) {
    let (splitter, is_ws, splits) = split_text(t);
    let sep_len = splitter.len() as i64;
    let mut starts = vec![0i64];
    for p in &splits {
        starts.push(starts.last().expect("one") + p.len() as i64 + sep_len);
    }
    let n = splits.len();
    let (mut chunks, mut offsets): (Vec<Vec<char>>, Vec<(i64, i64)>) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < n {
        let split = &splits[i];
        let split_start = starts[i] + base;
        let next = if split.len() <= 1 && counter(&s(split)) > size {
            // One character over the limit cannot be split further. semchunk recurses until
            // Python raises RecursionError; here it becomes a chunk of its own.
            chunks.push(split.clone());
            offsets.push((split_start, split_start + split.len() as i64));
            i + 1
        } else if counter(&s(split)) > size {
            let (c, o) = chunk_rec(split, size, counter, split_start);
            chunks.extend(c);
            offsets.extend(o);
            i + 1
        } else {
            let (next, piece) = merge(t, &starts, sep_len, size, counter, i, n + 1);
            chunks.push(piece);
            offsets.push((split_start, starts[next] + base - sep_len));
            next
        };
        if !is_ws && next < n {
            let mut with: Vec<char> = chunks.last().cloned().unwrap_or_default();
            with.extend(&splitter);
            if !chunks.is_empty() && counter(&s(&with)) <= size {
                *chunks.last_mut().expect("non-empty") = with;
                offsets.last_mut().expect("non-empty").1 += sep_len;
            } else {
                let st = offsets.last().map_or(split_start, |o| o.1);
                chunks.push(splitter.clone());
                offsets.push((st, st + sep_len));
            }
        }
        i = next;
    }
    (chunks, offsets)
}

/// semchunk `chunk(text, chunk_size, token_counter, offsets=True, overlap=overlap)`:
/// the chunks and their char ranges. `overlap` below 1 is a fraction of `chunk_size`,
/// otherwise a token count; 0 for none.
///
/// ```
/// let (chunks, offsets) = stdkit_split::semchunk_offsets("One two. Three four.", 3, &|s: &str| s.split_whitespace().count(), 0.0);
/// assert_eq!(chunks, ["One two.", "Three four."]);
/// assert_eq!(offsets, [(0, 8), (9, 20)]);
/// ```
///
/// # Panics
///
/// If `chunk_size` is 0 (semchunk recurses until Python raises `RecursionError`).
/// A single character whose count is above `chunk_size` becomes a chunk of its own.
pub fn semchunk_offsets(text: &str, chunk_size: usize, counter: Counter, overlap: f64) -> (Vec<String>, Vec<(usize, usize)>) {
    assert!(chunk_size > 0, "chunk_size must be at least 1");
    let t: Vec<char> = text.chars().collect();
    let mut local = chunk_size;
    let mut overlap_tokens = 0usize;
    if overlap > 0.0 {
        overlap_tokens = if overlap < 1.0 { (chunk_size as f64 * overlap).floor() as usize } else { (overlap as usize).min(chunk_size - 1) };
        if overlap_tokens > 0 {
            local = overlap_tokens.min(chunk_size - overlap_tokens);
        }
    }
    let (chunks, offsets) = chunk_rec(&t, local, counter, 0);
    let kept: Vec<(Vec<char>, (i64, i64))> = chunks.into_iter().zip(offsets).filter(|(c, _)| !c.is_empty() && !is_space_str(c)).collect();
    let mut offsets: Vec<(usize, usize)> = kept.iter().map(|(_, o)| (o.0 as usize, o.1 as usize)).collect();
    let mut chunks: Vec<String> = kept.iter().map(|(c, _)| s(c)).collect();
    if overlap_tokens > 0 && !chunks.is_empty() {
        let unoverlapped = chunk_size - overlap_tokens;
        let n = offsets.len();
        let per = chunk_size / local;
        let stride = unoverlapped / local;
        let count = if n > per { (n - per).div_ceil(stride) + 1 } else { 1 }.max(1);
        offsets = (0..count).map(|k| (offsets[k * stride].0, offsets[(k * stride + per).min(n) - 1].1)).collect();
        chunks = offsets.iter().map(|&(a, b)| s(&t[a..b])).collect();
    }
    (chunks, offsets)
}

/// semchunk `chunk(text, chunk_size, token_counter)`.
///
/// ```
/// let words = |s: &str| s.split_whitespace().count();
/// let chunks = stdkit_split::semchunk("The cat sat. The dog ran far away.", 4, &words);
/// assert_eq!(chunks, ["The cat sat.", "The dog ran far", "away."]);
/// ```
///
/// # Panics
///
/// If `chunk_size` is 0; see [`semchunk_offsets`].
pub fn semchunk(text: &str, chunk_size: usize, counter: Counter) -> Vec<String> {
    semchunk_offsets(text, chunk_size, counter, 0.0).0
}
