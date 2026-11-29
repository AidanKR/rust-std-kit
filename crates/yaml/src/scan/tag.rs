//! Tag, tag-URI and directive scanning.

use crate::error::{Error, Result};
use crate::scanner::{is_blank, is_blankz, is_breakz, is_flow_ind, Scanner, Tok};

impl Scanner {
    /// Scans `!`, `!!suffix`, `!h!suffix`, `!suffix` or `!<verbatim>`; returns (handle, suffix).
    pub(crate) fn scan_tag(&mut self) -> Result<(String, String)> {
        let start = self.mark;
        let result = if self.at(1) == '<' {
            self.advance();
            self.advance();
            let uri = self.scan_uri(true)?;
            if self.ch() != '>' {
                return self.err("did not find the expected '>' after a verbatim tag");
            }
            self.advance();
            if uri.is_empty() {
                return Err(Error::new("verbatim tag must not be empty", start));
            }
            (String::new(), uri)
        } else {
            let handle = self.scan_tag_handle();
            if handle.len() > 1 && handle.ends_with('!') {
                let suffix = self.scan_uri(false)?;
                if suffix.is_empty() {
                    return Err(Error::new("did not find expected tag URI", start));
                }
                (handle, suffix)
            } else {
                let mut suffix = handle[1..].to_string();
                suffix.push_str(&self.scan_uri(false)?);
                if suffix.is_empty() { (String::new(), "!".into()) } else { ("!".into(), suffix) }
            }
        };
        if !is_blankz(self.ch()) && !(self.flow_level > 0 && is_flow_ind(self.ch())) {
            return self.err("did not find expected whitespace or line break after a tag");
        }
        Ok(result)
    }

    fn scan_tag_handle(&mut self) -> String {
        let mut h = String::from("!");
        self.advance();
        while self.ch().is_ascii_alphanumeric() || self.ch() == '-' {
            h.push(self.ch());
            self.advance();
        }
        if self.ch() == '!' {
            h.push('!');
            self.advance();
        }
        h
    }

    /// URI characters with `%XX` decoding. Shorthand suffixes exclude `!` and flow indicators.
    fn scan_uri(&mut self, verbatim: bool) -> Result<String> {
        let mut bytes = Vec::new();
        loop {
            let c = self.ch();
            let ok = c.is_ascii_alphanumeric()
                || "-;/?:@&=+$_.~*'()".contains(c)
                || c == '#'
                || (verbatim && "!,[]".contains(c));
            if c == '%' {
                let hex: String = [self.at(1), self.at(2)].iter().collect();
                let b = u8::from_str_radix(&hex, 16)
                    .map_err(|_| Error::new("did not find URI escaped octet", self.mark))?;
                bytes.push(b);
                for _ in 0..3 {
                    self.advance();
                }
            } else if ok {
                bytes.push(c as u8);
                self.advance();
            } else {
                break;
            }
        }
        String::from_utf8(bytes).map_err(|_| Error::new("tag URI is not valid UTF-8", self.mark))
    }

    pub(crate) fn scan_directive(&mut self) -> Result<Tok> {
        self.advance();
        let mut name = String::new();
        while !is_blankz(self.ch()) {
            name.push(self.ch());
            self.advance();
        }
        let tok = match name.as_str() {
            "YAML" => {
                self.skip_blanks_required()?;
                let major = self.scan_number()?;
                if self.ch() != '.' {
                    return self.err("did not find expected '.' in %YAML directive");
                }
                self.advance();
                let minor = self.scan_number()?;
                Tok::VersionDirective(major, minor)
            }
            "TAG" => {
                self.skip_blanks_required()?;
                if self.ch() != '!' {
                    return self.err("did not find expected tag handle in %TAG directive");
                }
                let handle = self.scan_tag_handle();
                if handle.len() > 1 && !handle.ends_with('!') {
                    return self.err("tag handle must end with '!'");
                }
                self.skip_blanks_required()?;
                let mut prefix = String::new();
                while !is_blankz(self.ch()) {
                    prefix.push(self.ch());
                    self.advance();
                }
                Tok::TagDirective(handle, prefix)
            }
            _ => {
                while !is_breakz(self.ch()) && !(self.ch() == '#' && is_blank(self.buf[self.mark.index - 1])) {
                    self.advance();
                }
                Tok::ReservedDirective
            }
        };
        let mut had_blank = false;
        while is_blank(self.ch()) {
            had_blank = true;
            self.advance();
        }
        if self.ch() == '#' && (had_blank || matches!(tok, Tok::ReservedDirective)) {
            while !is_breakz(self.ch()) {
                self.advance();
            }
        }
        if !is_breakz(self.ch()) {
            return self.err("did not find expected comment or line break after directive");
        }
        Ok(tok)
    }

    fn skip_blanks_required(&mut self) -> Result<()> {
        if !is_blank(self.ch()) {
            return self.err("expected whitespace in directive");
        }
        while is_blank(self.ch()) {
            self.advance();
        }
        Ok(())
    }

    fn scan_number(&mut self) -> Result<u32> {
        let mut v: u32 = 0;
        let mut n = 0;
        while let Some(d) = self.ch().to_digit(10) {
            v = v.saturating_mul(10).saturating_add(d);
            n += 1;
            self.advance();
        }
        if n == 0 {
            return self.err("did not find expected version number");
        }
        Ok(v)
    }
}
