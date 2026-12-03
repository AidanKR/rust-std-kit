//! Pratt parser, rule for rule as jmespath.py 1.1.0's `Parser`.

use stdkit_json::Value;

use super::lexer::Tok;
use super::{Error, ErrorKind};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone)]
pub(crate) enum Ast {
    Identity,
    Current,
    Field(String),
    Literal(Value),
    Subexpr(Vec<Ast>),
    IndexExpr(Vec<Ast>),
    Index(i64),
    Slice(Option<i64>, Option<i64>, Option<i64>),
    Projection(Box<Ast>, Box<Ast>),
    ValueProjection(Box<Ast>, Box<Ast>),
    FilterProjection(Box<Ast>, Box<Ast>, Box<Ast>),
    Flatten(Box<Ast>),
    Pipe(Box<Ast>, Box<Ast>),
    Or(Box<Ast>, Box<Ast>),
    And(Box<Ast>, Box<Ast>),
    Not(Box<Ast>),
    Compare(Cmp, Box<Ast>, Box<Ast>),
    MultiList(Vec<Ast>),
    MultiHash(Vec<(String, Ast)>),
    Function(String, Vec<Ast>),
    Expref(Box<Ast>),
}

const PROJECTION_STOP: u8 = 10;

/// Deepest syntax tree the parser builds; deeper expressions are refused. Bounds the
/// recursion of parsing, evaluation and drop so they stay inside a 2 MiB thread stack.
const MAX_DEPTH: usize = 256;

pub(crate) struct Parser {
    toks: Vec<Tok>,
    i: usize,
    depth: usize,
}

type R<T> = Result<T, Error>;

fn syntax<T>(msg: &str) -> R<T> {
    Err(Error { kind: ErrorKind::Syntax, message: msg.to_string() })
}

impl Parser {
    pub(crate) fn parse(toks: Vec<Tok>) -> R<Ast> {
        let mut p = Parser { toks, i: 0, depth: 0 };
        let ast = p.expression(0)?;
        if p.cur() != &Tok::Eof {
            return syntax(&format!("unexpected token {:?}", p.cur()));
        }
        Ok(ast)
    }

    fn cur(&self) -> &Tok {
        &self.toks[self.i.min(self.toks.len() - 1)]
    }

    fn ahead(&self, n: usize) -> &Tok {
        &self.toks[(self.i + n).min(self.toks.len() - 1)]
    }

    fn advance(&mut self) -> Tok {
        let t = self.cur().clone();
        self.i += 1;
        t
    }

    fn expect(&mut self, t: &Tok) -> R<()> {
        if std::mem::discriminant(self.cur()) != std::mem::discriminant(t) {
            return syntax(&format!("expected {t:?}, got {:?}", self.cur()));
        }
        self.i += 1;
        Ok(())
    }

    /// One more level of nesting; every nested call and every operator applied to a
    /// left-hand side counts, so the depth is an upper bound on the tree depth.
    fn deeper(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH { syntax("expression nested too deeply") } else { Ok(()) }
    }

    fn expression(&mut self, bp: u8) -> R<Ast> {
        let start = self.depth;
        self.deeper()?;
        let tok = self.advance();
        let mut left = self.nud(tok)?;
        while bp < self.cur().bp() {
            self.deeper()?;
            let tok = self.advance();
            left = self.led(tok, left)?;
        }
        self.depth = start;
        Ok(left)
    }

    fn nud(&mut self, tok: Tok) -> R<Ast> {
        Ok(match tok {
            Tok::Literal(v) => Ast::Literal(v),
            Tok::Ident(s) => Ast::Field(s),
            Tok::Quoted(s) => {
                if self.cur() == &Tok::LParen {
                    return syntax("quoted identifier not allowed for function names");
                }
                Ast::Field(s)
            }
            Tok::Star => {
                let right = if self.cur() == &Tok::RBracket { Ast::Identity } else { self.projection_rhs(Tok::Star.bp())? };
                Ast::ValueProjection(Box::new(Ast::Identity), Box::new(right))
            }
            Tok::Filter => self.led_filter(Ast::Identity)?,
            Tok::LBrace => self.multi_hash()?,
            Tok::LParen => {
                let e = self.expression(0)?;
                self.expect(&Tok::RParen)?;
                e
            }
            Tok::Flatten => {
                let right = self.projection_rhs(Tok::Flatten.bp())?;
                Ast::Projection(Box::new(Ast::Flatten(Box::new(Ast::Identity))), Box::new(right))
            }
            Tok::Not => {
                // `!` evaluates with a larger frame; count it twice (measured: a 2 MiB
                // debug-build stack holds 138 nested `!` but 251 nested `[`).
                self.deeper()?;
                Ast::Not(Box::new(self.expression(Tok::Not.bp())?))
            }
            Tok::LBracket => {
                if matches!(self.cur(), Tok::Number(_) | Tok::Colon) {
                    let right = self.index_expression()?;
                    self.project_if_slice(Ast::Identity, right)?
                } else if self.cur() == &Tok::Star && self.ahead(1) == &Tok::RBracket {
                    self.i += 2;
                    let right = self.projection_rhs(Tok::Star.bp())?;
                    Ast::Projection(Box::new(Ast::Identity), Box::new(right))
                } else {
                    self.deeper()?; // larger frame, counted twice like `!`
                    self.multi_list()?
                }
            }
            Tok::Current => Ast::Current,
            Tok::Expref => Ast::Expref(Box::new(self.expression(0)?)),
            Tok::Eof => return syntax("incomplete expression"),
            t => return syntax(&format!("unexpected token {t:?}")),
        })
    }

    fn led(&mut self, tok: Tok, left: Ast) -> R<Ast> {
        Ok(match tok {
            Tok::Dot => {
                if self.cur() == &Tok::Star {
                    self.i += 1;
                    let right = self.projection_rhs(Tok::Dot.bp())?;
                    Ast::ValueProjection(Box::new(left), Box::new(right))
                } else {
                    let right = self.dot_rhs(Tok::Dot.bp())?;
                    match left {
                        Ast::Subexpr(mut v) => {
                            v.push(right);
                            Ast::Subexpr(v)
                        }
                        l => Ast::Subexpr(vec![l, right]),
                    }
                }
            }
            Tok::Pipe => Ast::Pipe(Box::new(left), Box::new(self.expression(Tok::Pipe.bp())?)),
            Tok::Or => Ast::Or(Box::new(left), Box::new(self.expression(Tok::Or.bp())?)),
            Tok::And => Ast::And(Box::new(left), Box::new(self.expression(Tok::And.bp())?)),
            Tok::LParen => {
                let Ast::Field(name) = left else { return syntax("invalid function name") };
                let mut args = Vec::new();
                while self.cur() != &Tok::RParen {
                    let e = self.expression(0)?;
                    if self.cur() == &Tok::Comma {
                        self.i += 1;
                    }
                    args.push(e);
                }
                self.expect(&Tok::RParen)?;
                Ast::Function(name, args)
            }
            Tok::Filter => self.led_filter(left)?,
            Tok::Eq | Tok::Ne | Tok::Lt | Tok::Le | Tok::Gt | Tok::Ge => {
                let op = match tok {
                    Tok::Eq => Cmp::Eq,
                    Tok::Ne => Cmp::Ne,
                    Tok::Lt => Cmp::Lt,
                    Tok::Le => Cmp::Le,
                    Tok::Gt => Cmp::Gt,
                    _ => Cmp::Ge,
                };
                let right = self.expression(tok.bp())?;
                Ast::Compare(op, Box::new(left), Box::new(right))
            }
            Tok::Flatten => {
                let right = self.projection_rhs(Tok::Flatten.bp())?;
                Ast::Projection(Box::new(Ast::Flatten(Box::new(left))), Box::new(right))
            }
            Tok::LBracket => {
                if matches!(self.cur(), Tok::Number(_) | Tok::Colon) {
                    let right = self.index_expression()?;
                    match left {
                        Ast::IndexExpr(mut v) => {
                            v.push(right);
                            Ast::IndexExpr(v)
                        }
                        l => self.project_if_slice(l, right)?,
                    }
                } else {
                    self.expect(&Tok::Star)?;
                    self.expect(&Tok::RBracket)?;
                    let right = self.projection_rhs(Tok::Star.bp())?;
                    Ast::Projection(Box::new(left), Box::new(right))
                }
            }
            t => return syntax(&format!("unexpected token {t:?}")),
        })
    }

    fn led_filter(&mut self, left: Ast) -> R<Ast> {
        self.deeper()?; // larger frame, counted twice like `!`
        let cond = self.expression(0)?;
        self.expect(&Tok::RBracket)?;
        let right = if self.cur() == &Tok::Flatten { Ast::Identity } else { self.projection_rhs(Tok::Filter.bp())? };
        Ok(Ast::FilterProjection(Box::new(left), Box::new(right), Box::new(cond)))
    }

    fn index_expression(&mut self) -> R<Ast> {
        if self.cur() == &Tok::Colon || self.ahead(1) == &Tok::Colon {
            return self.slice();
        }
        let Tok::Number(n) = self.advance() else { return syntax("expected a number") };
        self.expect(&Tok::RBracket)?;
        Ok(Ast::Index(n))
    }

    fn slice(&mut self) -> R<Ast> {
        let mut parts = [None, None, None];
        let mut k = 0;
        while self.cur() != &Tok::RBracket && k < 3 {
            match self.cur().clone() {
                Tok::Colon => {
                    k += 1;
                    if k == 3 {
                        return syntax("syntax error");
                    }
                    self.i += 1;
                }
                Tok::Number(n) => {
                    parts[k] = Some(n);
                    self.i += 1;
                }
                _ => return syntax("syntax error"),
            }
        }
        self.expect(&Tok::RBracket)?;
        Ok(Ast::Slice(parts[0], parts[1], parts[2]))
    }

    fn project_if_slice(&mut self, left: Ast, right: Ast) -> R<Ast> {
        let is_slice = matches!(right, Ast::Slice(..));
        let idx = Ast::IndexExpr(vec![left, right]);
        if is_slice {
            let rhs = self.projection_rhs(Tok::Star.bp())?;
            return Ok(Ast::Projection(Box::new(idx), Box::new(rhs)));
        }
        Ok(idx)
    }

    fn multi_list(&mut self) -> R<Ast> {
        let mut v = Vec::new();
        loop {
            v.push(self.expression(0)?);
            if self.cur() == &Tok::RBracket {
                break;
            }
            self.expect(&Tok::Comma)?;
        }
        self.expect(&Tok::RBracket)?;
        Ok(Ast::MultiList(v))
    }

    fn multi_hash(&mut self) -> R<Ast> {
        self.deeper()?; // larger frame, counted twice like `!`
        let mut pairs = Vec::new();
        loop {
            let key = match self.advance() {
                Tok::Ident(s) | Tok::Quoted(s) => s,
                t => return syntax(&format!("expected a key, got {t:?}")),
            };
            self.expect(&Tok::Colon)?;
            let value = self.expression(0)?;
            pairs.push((key, value));
            if self.cur() == &Tok::Comma {
                self.i += 1;
            } else if self.cur() == &Tok::RBrace {
                self.i += 1;
                break;
            }
        }
        Ok(Ast::MultiHash(pairs))
    }

    fn projection_rhs(&mut self, bp: u8) -> R<Ast> {
        if self.cur().bp() < PROJECTION_STOP {
            return Ok(Ast::Identity);
        }
        match self.cur() {
            Tok::LBracket | Tok::Filter => self.expression(bp),
            Tok::Dot => {
                self.i += 1;
                self.dot_rhs(bp)
            }
            t => syntax(&format!("syntax error at {t:?}")),
        }
    }

    fn dot_rhs(&mut self, bp: u8) -> R<Ast> {
        match self.cur() {
            Tok::Ident(_) | Tok::Quoted(_) | Tok::Star => self.expression(bp),
            Tok::LBracket => {
                self.i += 1;
                self.multi_list()
            }
            Tok::LBrace => {
                self.i += 1;
                self.multi_hash()
            }
            t => syntax(&format!("expecting an identifier, '[' or '{{', got {t:?}")),
        }
    }
}
