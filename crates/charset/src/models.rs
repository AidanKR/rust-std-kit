//! chardet 7.7.0's byte-bigram models (0BSD) and its cosine score: the input's bigram counts,
//! weighted by IDF, against each (language, encoding) model.

use std::sync::OnceLock;

static MODELS_BIN: &[u8] = include_bytes!("../data/models.bin");
static IDF: &[u8; 65536] = include_bytes!("../data/idf.bin");

pub(crate) struct Model {
    pub(crate) language: &'static str,
    pub(crate) encoding: &'static str,
    norm: f64,
    cells: Vec<(u16, u8)>,
    /// The cells as a 65,536-entry table, built the first time the model is scored.
    dense: OnceLock<Box<[u8]>>,
}

impl Model {
    fn table(&self) -> &[u8] {
        self.dense.get_or_init(|| {
            let mut t = vec![0u8; 65536].into_boxed_slice();
            for &(i, w) in &self.cells {
                t[i as usize] = w;
            }
            t
        })
    }
}

fn parse() -> Vec<Model> {
    let b = MODELS_BIN;
    let u32_at = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
    let count = u32_at(0);
    let mut i = 4;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let n = b[i] as usize;
        let name = std::str::from_utf8(&b[i + 1..i + 1 + n]).expect("ASCII name");
        i += 1 + n;
        let norm = f64::from_be_bytes(b[i..i + 8].try_into().expect("8 bytes"));
        i += 8;
        let nnz = u32_at(i);
        i += 4;
        let mut cells = Vec::with_capacity(nnz);
        let mut idx: i64 = -1;
        for _ in 0..nnz {
            let (mut gap, mut shift) = (0i64, 0);
            loop {
                let v = b[i];
                i += 1;
                gap |= ((v & 0x7F) as i64) << shift;
                shift += 7;
                if v & 0x80 == 0 {
                    break;
                }
            }
            idx += gap + 1;
            cells.push((idx as u16, b[i]));
            i += 1;
        }
        let (language, encoding) = name.split_once('/').expect("lang/encoding");
        out.push(Model { language, encoding, norm, cells, dense: OnceLock::new() });
    }
    out
}

pub(crate) fn models() -> &'static [Model] {
    static M: OnceLock<Vec<Model>> = OnceLock::new();
    M.get_or_init(parse)
}

/// chardet `BigramProfile`: IDF-weighted bigram counts (pairs of the same ASCII whitespace
/// byte skipped), as sorted (bigram, weight) pairs, and their Euclidean norm.
pub(crate) struct Profile {
    cells: Vec<(u16, u32)>,
    norm: f64,
}

impl Profile {
    pub(crate) fn new(data: &[u8]) -> Profile {
        let ws = |b: u8| matches!(b, 0x20 | 0x09 | 0x0A | 0x0B | 0x0C | 0x0D | 0xA0);
        let mut idx: Vec<u16> = data.windows(2).filter(|w| !(w[0] == w[1] && ws(w[0]))).map(|w| (w[0] as u16) << 8 | w[1] as u16).collect();
        idx.sort_unstable();
        let mut cells: Vec<(u16, u32)> = Vec::new();
        for i in idx {
            let w = IDF[i as usize] as u32;
            match cells.last_mut() {
                Some(c) if c.0 == i => c.1 += w,
                _ => cells.push((i, w)),
            }
        }
        let norm = cells.iter().map(|&(_, v)| (v as f64) * (v as f64)).sum::<f64>().sqrt();
        Profile { cells, norm }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.norm == 0.0
    }

    /// Cosine similarity with a model.
    pub(crate) fn score(&self, m: &Model) -> f64 {
        if self.norm == 0.0 || m.norm == 0.0 {
            return 0.0;
        }
        let t = m.table();
        let dot: u64 = self.cells.iter().map(|&(i, v)| v as u64 * t[i as usize] as u64).sum();
        dot as f64 / (m.norm * self.norm)
    }
}
