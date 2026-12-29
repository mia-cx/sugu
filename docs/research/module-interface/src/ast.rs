//! Syntax tree and parser for the subset. The same parser reads interface files,
//! where declarations have no bodies and no `export`.

use crate::lexer::{Tok, Token};

pub struct Module<'a> {
    /// Present in interface files only.
    pub path: Option<String>,
    pub imports: Vec<Import<'a>>,
    pub structs: Vec<Struct<'a>>,
    pub fns: Vec<Func<'a>>,
}

pub struct Import<'a> {
    pub path: String,
    pub alias: &'a str,
    pub line: u32,
}

pub struct Struct<'a> {
    pub docs: Vec<&'a str>,
    pub name: &'a str,
    pub line: u32,
    pub doc_line: u32,
    pub exported: bool,
    pub opaque: bool,
    pub move_only: bool,
    pub fields: Vec<Param<'a>>,
}

pub struct Param<'a> {
    pub docs: Vec<&'a str>,
    pub name: &'a str,
    pub ty: Ty<'a>,
    pub default: Option<Default<'a>>,
}

pub struct Default<'a> {
    pub value: Expr<'a>,
    pub text: &'a str,
}

pub struct Func<'a> {
    pub docs: Vec<&'a str>,
    pub name: &'a str,
    pub line: u32,
    pub doc_line: u32,
    pub exported: bool,
    pub params: Vec<Param<'a>>,
    pub ret: Option<Ty<'a>>,
    pub needs: Option<Needs<'a>>,
    pub body: Vec<Stmt<'a>>,
}

#[derive(Clone, Default)]
pub struct Needs<'a> {
    pub services: Vec<&'a str>,
    /// `needs E`, a permission variable.
    pub var: Option<&'a str>,
}

#[derive(Clone)]
pub enum Ty<'a> {
    Named {
        module: Option<&'a str>,
        name: &'a str,
        args: Vec<Ty<'a>>,
    },
    Ref(Box<Ty<'a>>),
    Mut(Box<Ty<'a>>),
    Fn {
        params: Vec<Ty<'a>>,
        ret: Option<Box<Ty<'a>>>,
        needs: Needs<'a>,
    },
}

pub enum Stmt<'a> {
    Let {
        name: &'a str,
        ty: Option<Ty<'a>>,
        value: Expr<'a>,
    },
    Assign {
        place: Expr<'a>,
        value: Expr<'a>,
    },
    If {
        cond: Expr<'a>,
        then: Vec<Stmt<'a>>,
        other: Vec<Stmt<'a>>,
    },
    While {
        cond: Expr<'a>,
        body: Vec<Stmt<'a>>,
    },
    Return {
        value: Option<Expr<'a>>,
        line: u32,
    },
    Expr(Expr<'a>),
}

pub struct Expr<'a> {
    pub kind: Kind<'a>,
    pub line: u32,
}

/// The checker ignores literal values; the interpreter in `eval/modules` reads them.
#[allow(dead_code)]
pub enum Kind<'a> {
    Int(i64),
    Bool(bool),
    /// As written, with quotes and escapes.
    Str(&'a str),
    /// `name`, `module#name`; a call's `module::Name` sets `is_type`.
    Name {
        module: Option<&'a str>,
        name: &'a str,
        is_type: bool,
    },
    Field(Box<Expr<'a>>, &'a str),
    Index(Box<Expr<'a>>, Box<Expr<'a>>),
    Array(Vec<Expr<'a>>),
    Call {
        callee: Box<Expr<'a>>,
        args: Vec<(Option<&'a str>, Expr<'a>)>,
    },
    Borrow {
        mutable: bool,
        place: Box<Expr<'a>>,
    },
    Move(Box<Expr<'a>>),
    Neg(Box<Expr<'a>>),
    Not(Box<Expr<'a>>),
    Binary(&'a str, Box<Expr<'a>>, Box<Expr<'a>>),
}

/// The line of the first syntax error, and what was expected.
pub type PResult<T> = Result<T, (u32, String)>;

pub fn parse<'a>(src: &'a str, tokens: &[Token<'a>], interface: bool) -> PResult<Module<'a>> {
    Parser {
        src,
        tokens,
        pos: 0,
        interface,
    }
    .module()
}

/// Parses statements up to the end of input, for documented examples.
pub fn parse_statements<'a>(src: &'a str, tokens: &[Token<'a>]) -> PResult<Vec<Stmt<'a>>> {
    let mut p = Parser {
        src,
        tokens,
        pos: 0,
        interface: false,
    };
    let mut out = Vec::new();
    loop {
        p.newlines();
        if p.peek() == Tok::Eof {
            return Ok(out);
        }
        out.push(p.stmt()?);
    }
}

struct Parser<'a, 't> {
    src: &'a str,
    tokens: &'t [Token<'a>],
    pos: usize,
    interface: bool,
}

impl<'a> Parser<'a, '_> {
    fn module(&mut self) -> PResult<Module<'a>> {
        let mut m = Module {
            path: None,
            imports: vec![],
            structs: vec![],
            fns: vec![],
        };
        self.newlines();
        if self.interface {
            self.expect(Tok::Key("module"))?;
            m.path = Some(self.path()?.0);
        }
        loop {
            self.newlines();
            let doc_line = self.line();
            let docs = self.docs();
            if self.peek() == Tok::Eof {
                return Ok(m);
            }
            if self.eat(Tok::Key("import")) {
                let line = self.line();
                let (path, last) = self.path()?;
                let alias = if self.eat(Tok::Key("as")) {
                    self.ident()?
                } else {
                    last
                };
                m.imports.push(Import { path, alias, line });
                continue;
            }
            let exported = self.eat(Tok::Key("export")) || self.interface;
            let opaque = self.eat(Tok::Key("opaque"));
            let move_only = self.eat(Tok::Key("move"));
            let line = self.line();
            if self.eat(Tok::Key("struct")) {
                let name = self.ident()?;
                let fields = if self.interface && opaque {
                    vec![]
                } else {
                    self.expect(Tok::P("{"))?;
                    self.params("}")?
                };
                m.structs.push(Struct {
                    docs,
                    name,
                    line,
                    doc_line,
                    exported,
                    opaque,
                    move_only,
                    fields,
                });
                continue;
            }
            self.expect(Tok::Key("fn"))?;
            let name = self.ident()?;
            self.expect(Tok::P("("))?;
            let params = self.params(")")?;
            let ret = if self.eat(Tok::P("->")) {
                Some(self.ty()?)
            } else {
                None
            };
            let needs = self.needs()?;
            let body = if self.interface {
                vec![]
            } else {
                self.block()?
            };
            m.fns.push(Func {
                docs,
                name,
                line,
                doc_line,
                exported,
                params,
                ret,
                needs,
                body,
            });
        }
    }

    fn docs(&mut self) -> Vec<&'a str> {
        let mut docs = vec![];
        while let Tok::Doc(text) = self.peek() {
            docs.push(text);
            self.pos += 1;
        }
        docs
    }

    fn params(&mut self, close: &'static str) -> PResult<Vec<Param<'a>>> {
        let mut out = vec![];
        loop {
            self.newlines();
            if self.eat(Tok::P(close)) {
                return Ok(out);
            }
            let docs = self.docs();
            let name = self.ident()?;
            self.expect(Tok::P(":"))?;
            let ty = self.ty()?;
            let default = if self.eat(Tok::P("=")) {
                let start = self.tokens[self.pos].start;
                let value = self.expr()?;
                let text = &self.src[start..self.tokens[self.pos - 1].end];
                Some(Default { value, text })
            } else {
                None
            };
            out.push(Param {
                docs,
                name,
                ty,
                default,
            });
            self.eat(Tok::P(","));
        }
    }

    fn needs(&mut self) -> PResult<Option<Needs<'a>>> {
        if !self.eat(Tok::Key("needs")) {
            return Ok(None);
        }
        let mut needs = Needs::default();
        if self.eat(Tok::P("{")) {
            while !self.eat(Tok::P("}")) {
                needs.services.push(self.ident()?);
                self.eat(Tok::P(","));
            }
        } else {
            needs.var = Some(self.ident()?);
        }
        Ok(Some(needs))
    }

    fn ty(&mut self) -> PResult<Ty<'a>> {
        if self.eat(Tok::P("&")) {
            let mutable = self.eat(Tok::Key("mut"));
            let inner = Box::new(self.ty()?);
            return Ok(if mutable {
                Ty::Mut(inner)
            } else {
                Ty::Ref(inner)
            });
        }
        if self.eat(Tok::Key("fn")) {
            self.expect(Tok::P("("))?;
            let mut params = vec![];
            while !self.eat(Tok::P(")")) {
                params.push(self.ty()?);
                self.eat(Tok::P(","));
            }
            let ret = if self.eat(Tok::P("->")) {
                Some(Box::new(self.ty()?))
            } else {
                None
            };
            let needs = self.needs()?.unwrap_or_default();
            return Ok(Ty::Fn { params, ret, needs });
        }
        let first = self.ident()?;
        let (module, name) = if self.eat(Tok::P("::")) {
            (Some(first), self.ident()?)
        } else {
            (None, first)
        };
        let mut args = vec![];
        if self.eat(Tok::P("<")) {
            while !self.eat(Tok::P(">")) {
                args.push(self.ty()?);
                self.eat(Tok::P(","));
            }
        }
        Ok(Ty::Named { module, name, args })
    }

    fn block(&mut self) -> PResult<Vec<Stmt<'a>>> {
        self.expect(Tok::P("{"))?;
        let mut out = vec![];
        loop {
            self.newlines();
            if self.eat(Tok::P("}")) {
                return Ok(out);
            }
            out.push(self.stmt()?);
        }
    }

    fn stmt(&mut self) -> PResult<Stmt<'a>> {
        let line = self.line();
        if self.eat(Tok::Key("let")) {
            let name = self.ident()?;
            let ty = if self.eat(Tok::P(":")) {
                Some(self.ty()?)
            } else {
                None
            };
            self.expect(Tok::P("="))?;
            return Ok(Stmt::Let {
                name,
                ty,
                value: self.expr()?,
            });
        }
        if self.eat(Tok::Key("if")) {
            let cond = self.expr()?;
            let then = self.block()?;
            let other = if !self.eat(Tok::Key("else")) {
                vec![]
            } else if self.peek() == Tok::Key("if") {
                vec![self.stmt()?]
            } else {
                self.block()?
            };
            return Ok(Stmt::If { cond, then, other });
        }
        if self.eat(Tok::Key("while")) {
            return Ok(Stmt::While {
                cond: self.expr()?,
                body: self.block()?,
            });
        }
        if self.eat(Tok::Key("return")) {
            let bare = matches!(self.peek(), Tok::Newline | Tok::Eof | Tok::P("}"));
            return Ok(Stmt::Return {
                value: if bare { None } else { Some(self.expr()?) },
                line,
            });
        }
        let expr = self.expr()?;
        if self.eat(Tok::P("=")) {
            return Ok(Stmt::Assign {
                place: expr,
                value: self.expr()?,
            });
        }
        Ok(Stmt::Expr(expr))
    }

    fn expr(&mut self) -> PResult<Expr<'a>> {
        self.binary(0)
    }

    /// Precedence climbing over `or`, `and`, comparison, sum and product.
    fn binary(&mut self, level: usize) -> PResult<Expr<'a>> {
        const LEVELS: [&[&str]; 5] = [
            &["or"],
            &["and"],
            &["==", "!=", "<", "<=", ">", ">="],
            &["+", "-"],
            &["*", "/", "%"],
        ];
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut lhs = self.binary(level + 1)?;
        while let Tok::Key(op) | Tok::P(op) = self.peek()
            && LEVELS[level].contains(&op)
        {
            let line = self.line();
            self.pos += 1;
            let rhs = self.binary(level + 1)?;
            lhs = Expr {
                kind: Kind::Binary(op, Box::new(lhs), Box::new(rhs)),
                line,
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> PResult<Expr<'a>> {
        let line = self.line();
        let kind = if self.eat(Tok::P("-")) {
            Kind::Neg(Box::new(self.unary()?))
        } else if self.eat(Tok::Key("not")) {
            Kind::Not(Box::new(self.unary()?))
        } else if self.eat(Tok::Key("move")) {
            Kind::Move(Box::new(self.unary()?))
        } else if self.eat(Tok::P("&")) {
            let mutable = self.eat(Tok::Key("mut"));
            Kind::Borrow {
                mutable,
                place: Box::new(self.unary()?),
            }
        } else {
            return self.postfix();
        };
        Ok(Expr { kind, line })
    }

    fn postfix(&mut self) -> PResult<Expr<'a>> {
        let mut e = self.primary()?;
        loop {
            let line = self.line();
            let kind = if self.eat(Tok::P(".")) {
                Kind::Field(Box::new(e), self.ident()?)
            } else if self.eat(Tok::P("[")) {
                let index = self.expr()?;
                self.expect(Tok::P("]"))?;
                Kind::Index(Box::new(e), Box::new(index))
            } else if matches!(e.kind, Kind::Name { .. }) && self.eat(Tok::P("(")) {
                let mut args = vec![];
                while !self.eat(Tok::P(")")) {
                    let name = match (self.peek(), self.tokens[self.pos + 1].tok) {
                        (Tok::Ident(name), Tok::P(":")) => {
                            self.pos += 2;
                            Some(name)
                        }
                        _ => None,
                    };
                    args.push((name, self.expr()?));
                    self.eat(Tok::P(","));
                }
                Kind::Call {
                    callee: Box::new(e),
                    args,
                }
            } else {
                return Ok(e);
            };
            e = Expr { kind, line };
        }
    }

    fn primary(&mut self) -> PResult<Expr<'a>> {
        let line = self.line();
        let tok = self.peek();
        self.pos += 1;
        let kind = match tok {
            Tok::Int(value) => Kind::Int(value),
            Tok::Str(text) => Kind::Str(text),
            Tok::Key(word @ ("true" | "false")) => Kind::Bool(word == "true"),
            Tok::Ident(first) => {
                let is_type = self.peek() == Tok::P("::");
                if is_type || self.peek() == Tok::P("#") {
                    self.pos += 1;
                    Kind::Name {
                        module: Some(first),
                        name: self.ident()?,
                        is_type,
                    }
                } else {
                    Kind::Name {
                        module: None,
                        name: first,
                        is_type,
                    }
                }
            }
            Tok::P("(") => {
                let inner = self.expr()?;
                self.expect(Tok::P(")"))?;
                return Ok(inner);
            }
            Tok::P("[") => {
                let mut items = vec![];
                while !self.eat(Tok::P("]")) {
                    items.push(self.expr()?);
                    self.eat(Tok::P(","));
                }
                Kind::Array(items)
            }
            _ => return Err((line, format!("expected an expression, found {tok:?}"))),
        };
        Ok(Expr { kind, line })
    }

    fn path(&mut self) -> PResult<(String, &'a str)> {
        let mut last = self.ident()?;
        let mut path = last.to_string();
        while self.eat(Tok::P("::")) {
            last = self.ident()?;
            path.push_str("::");
            path.push_str(last);
        }
        Ok((path, last))
    }

    fn ident(&mut self) -> PResult<&'a str> {
        match self.peek() {
            Tok::Ident(name) => {
                self.pos += 1;
                Ok(name)
            }
            other => Err((self.line(), format!("expected a name, found {other:?}"))),
        }
    }

    fn newlines(&mut self) {
        while self.eat(Tok::Newline) {}
    }

    fn expect(&mut self, tok: Tok<'a>) -> PResult<()> {
        if self.eat(tok) {
            return Ok(());
        }
        Err((
            self.line(),
            format!("expected {tok:?}, found {:?}", self.peek()),
        ))
    }

    fn eat(&mut self, tok: Tok<'a>) -> bool {
        let found = self.peek() == tok;
        self.pos += found as usize;
        found
    }

    fn peek(&self) -> Tok<'a> {
        self.tokens[self.pos.min(self.tokens.len() - 1)].tok
    }

    fn line(&self) -> u32 {
        self.tokens[self.pos.min(self.tokens.len() - 1)].line
    }
}
