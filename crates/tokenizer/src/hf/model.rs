//! The BPE model of a Hugging Face `tokenizer.json`.

use std::collections::HashMap;

/// GPT-2's byte → printable char table (`bytes_to_unicode`).
pub(crate) fn byte_to_char() -> [char; 256] {
    let mut table = ['\0'; 256];
    let mut n = 0u32;
    for b in 0..=255u32 {
        let printable = (0x21..=0x7E).contains(&b) || (0xA1..=0xAC).contains(&b) || (0xAE..=0xFF).contains(&b);
        let cp = if printable {
            b
        } else {
            n += 1;
            255 + n
        };
        table[b as usize] = char::from_u32(cp).expect("below 0x200");
    }
    table
}

pub(crate) struct Bpe {
    pub(crate) vocab: HashMap<String, u32>,
    /// (left id, right id) → (merge rank, merged id)
    pub(crate) merges: HashMap<(u32, u32), (u32, u32)>,
    pub(crate) byte_fallback: bool,
    pub(crate) unk: Option<u32>,
    pub(crate) fuse_unk: bool,
    pub(crate) ignore_merges: bool,
}

impl Bpe {
    /// Tokens for one pre-tokenized word (already byte-level mapped when the model is byte-level).
    pub(crate) fn encode_word(&self, word: &str, out: &mut Vec<u32>) {
        if self.ignore_merges
            && let Some(&id) = self.vocab.get(word)
        {
            out.push(id);
            return;
        }
        let mut syms: Vec<u32> = Vec::with_capacity(word.len());
        let mut last_was_unk = false;
        let mut buf = [0u8; 4];
        for c in word.chars() {
            let s = c.encode_utf8(&mut buf);
            if let Some(&id) = self.vocab.get(&*s) {
                syms.push(id);
                last_was_unk = false;
                continue;
            }
            if self.byte_fallback {
                let ids: Option<Vec<u32>> =
                    s.bytes().map(|b| self.vocab.get(&format!("<0x{b:02X}>")).copied()).collect();
                if let Some(ids) = ids {
                    syms.extend(ids);
                    last_was_unk = false;
                    continue;
                }
            }
            if let Some(unk) = self.unk {
                if !(self.fuse_unk && last_was_unk) {
                    syms.push(unk);
                }
                last_was_unk = true;
            }
        }
        // merge the lowest-rank pair first; ties go to the leftmost pair
        // (syms[a] is the id of the part starting at symbol a)
        let merges = &self.merges;
        let rank = |syms: &Vec<u32>, a: usize, m: usize, _: usize| merges.get(&(syms[a], syms[m])).map(|&(r, _)| r);
        let apply = |syms: &mut Vec<u32>, a: usize, m: usize, _: usize| syms[a] = merges[&(syms[a], syms[m])].1;
        let bounds = crate::merge::merge(syms.len(), &mut syms, rank, apply);
        out.extend(bounds[..bounds.len() - 1].iter().map(|&a| syms[a]));
    }
}
