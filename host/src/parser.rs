//! Recursive-descent parser. Stops at the first syntax error.

use crate::ast::{
    Arg, Arm, BinOp, Callee, Expr, ExprKind, File, FnDecl, Holes, Import, Instead, Jump, Over,
    Param, Stmt, TypeDecl, TypeName,
};
use crate::diag::{Code, Diagnostic, Span};
use crate::gather::Gather;
use crate::ir::Mode;
use crate::lexer::{EXPORT, MAX_LITERAL_MAGNITUDE, MAX_NESTING, Tok, Token};

/// Boxed, because every nested expression keeps room for one on the stack.
type PResult<T> = Result<T, Box<Diagnostic>>;

pub fn parse(tokens: Vec<Token>) -> PResult<File> {
    Parser::new(tokens).file(false)
}

/// Parses the declarations in a published interface, without function bodies.
pub fn parse_interface(tokens: Vec<Token>) -> PResult<File> {
    Parser::new(tokens).file(true)
}

/// Parses a program or a published interface, for tools that only care about the text.
/// A mistake is described as one in a program.
pub fn parse_either(source: &str) -> PResult<File> {
    let tokens = || crate::lexer::lex(source);
    parse(tokens()).or_else(|error| parse_interface(tokens()).map_err(|_| error))
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: u32,
    in_while_condition: bool,
    /// Complete before the first function, so every later name can be checked
    /// against it.
    imports: Vec<Import>,
    /// A declaration can follow a use of its constructors.
    enums: std::collections::BTreeSet<String>,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        let enums = tokens
            .windows(2)
            .filter_map(|pair| match (&pair[0].tok, &pair[1].tok) {
                (Tok::Enum, Tok::Ident(name)) => Some(name.clone()),
                _ => None,
            })
            .gather();
        Parser {
            enums,
            tokens,
            pos: 0,
            depth: 0,
            in_while_condition: false,
            imports: Vec::new(),
        }
    }

    fn file(mut self, interface: bool) -> PResult<File> {
        let mut functions = Vec::new();
        let mut types = Vec::new();
        let mut tests = Vec::new();
        loop {
            self.skip_newlines();
            let docs = self.docs(false)?;
            if *self.peek() == Tok::Eof {
                return Ok(File {
                    imports: self.imports,
                    types,
                    functions,
                    tests,
                });
            }
            if *self.peek() == Tok::Import {
                if !functions.is_empty() || !types.is_empty() || !tests.is_empty() {
                    return Err(self.error(
                        Code::LateImport,
                        "imports go at the top of the file, before any declaration",
                    ));
                }
                let import = self.import()?;
                self.imports.push(import);
                self.end_of("import")?;
                continue;
            }
            // Interface text omits the export keyword. All its declarations are public.
            let export = if interface {
                Some(self.span())
            } else if *self.peek() == Tok::Export {
                let span = self.span();
                self.bump();
                Some(span)
            } else {
                None
            };
            match self.peek() {
                Tok::Struct | Tok::Enum | Tok::Move => {
                    types.push(self.type_decl(docs, export, interface)?);
                    self.end_of("type declaration")?;
                }
                Tok::Fn => {
                    let start = self.pos;
                    let mut decl = self.fn_header(docs)?;
                    decl.export = export;
                    if !interface {
                        decl.body = self.block()?;
                        decl.tokens = self.tokens[start..self.pos]
                            .iter()
                            .filter(|t| t.tok != Tok::Newline)
                            .count();
                    }
                    functions.push(decl);
                    self.end_of("function")?;
                }
                // Only a string after it makes `test` special, so it stays an
                // ordinary name everywhere else.
                Tok::Ident(word)
                    if word == "test"
                        && !interface
                        && export.is_none()
                        && matches!(self.peek_at(1), Tok::Str(_)) =>
                {
                    tests.push(self.test()?);
                    self.end_of("test")?;
                }
                Tok::Ident(word) if word == "test" && matches!(self.peek_at(1), Tok::Holes(..)) => {
                    self.bump();
                    let message = "the name of a test is fixed, so it can't hold a value";
                    return Err(self.error(Code::UnexpectedToken, message));
                }
                _ if export.is_some() => {
                    return Err(
                        self.unexpected(&format!("`fn`, `struct` or `enum` after `{EXPORT}`"))
                    );
                }
                Tok::Let => {
                    return Err(self.error(
                        Code::UnsupportedFeature,
                        "module-level `let` is not supported in this alpha",
                    ));
                }
                _ => return Err(self.unexpected("`fn`, `struct` or `enum`")),
            }
        }
    }

    fn test(&mut self) -> PResult<FnDecl> {
        self.bump();
        let span = self.span();
        let Tok::Str(name) = self.peek().clone() else {
            unreachable!("a string makes it a test");
        };
        self.bump();
        Ok(FnDecl {
            tokens: 0,
            export: None,
            docs: None,
            name,
            span,
            params: Vec::new(),
            ret: None,
            needs: None,
            body: self.block()?,
        })
    }

    fn type_decl(
        &mut self,
        docs: Option<String>,
        export: Option<Span>,
        interface: bool,
    ) -> PResult<TypeDecl> {
        let move_only = self.eat(&Tok::Move);
        let keyword_byte = self.tokens[self.pos].byte;
        let is_enum = self.eat(&Tok::Enum);
        if !is_enum {
            self.expect(Tok::Struct, "`struct` or `enum`")?;
        }
        let (name, span) = self.new_name("a type name")?;
        let ends = matches!(self.peek(), Tok::Newline | Tok::Eof);
        let has_body = !(interface && move_only && !is_enum && ends);
        if has_body {
            self.expect(Tok::LBrace, "`{`")?;
        }
        let mut members = Vec::new();
        while has_body && !self.eat(&Tok::RBrace) {
            let docs = self.docs(true)?;
            let (name, span) = self.ident(if is_enum {
                "a case name"
            } else {
                "a field name"
            })?;
            let ty = if !is_enum {
                self.expect(Tok::Colon, "`:` and a field type")?;
                Some(self.type_name()?)
            } else if self.eat(&Tok::LParen) {
                let payload = self.type_name()?;
                self.eat(&Tok::Comma);
                self.expect(Tok::RParen, "`)` after the payload type")?;
                Some(payload)
            } else {
                None
            };
            members.push(crate::ast::Member {
                name,
                span,
                docs,
                ty,
            });
            if !self.eat(&Tok::Newline) && *self.peek() != Tok::RBrace {
                return Err(self.unexpected("a newline or `}` after a field or case"));
            }
        }
        Ok(TypeDecl {
            move_only,
            keyword_byte,
            name,
            span,
            export,
            docs,
            is_enum,
            has_body,
            members,
        })
    }

    fn end_of(&self, declaration: &str) -> PResult<()> {
        if matches!(self.peek(), Tok::Newline | Tok::Eof) {
            return Ok(());
        }
        Err(self.unexpected(&format!("a newline after the {declaration}")))
    }

    /// Reads the `///` lines above a declaration.
    fn docs(&mut self, member: bool) -> PResult<Option<String>> {
        let start = self.span();
        let mut lines = Vec::new();
        while let Tok::Doc(line) = self.peek() {
            lines.push(line.clone());
            self.bump();
        }
        if lines.is_empty() {
            return Ok(None);
        }
        // Text the lexer rejected gets its own, more useful message.
        let follows = match self.peek() {
            Tok::Invalid(_) => true,
            Tok::Ident(_) => member,
            Tok::Fn | Tok::Move | Tok::Struct | Tok::Enum | Tok::Export => !member,
            _ => false,
        };
        if !follows {
            let message = "`///` documents the declaration below it, and there is none; use `//` for other comments";
            return Err(error_at(Code::StrayDocs, start, message));
        }
        Ok(Some(lines.join("\n")))
    }

    /// Reads `a::b::c`. Also returns the last segment's position.
    fn path(&mut self) -> PResult<(Vec<String>, Span)> {
        let (first, mut span) = self.ident("a module path")?;
        let mut path = vec![first];
        while self.eat(&Tok::ColonColon) {
            let segment;
            (segment, span) = self.ident("a module name after `::`")?;
            path.push(segment);
        }
        Ok((path, span))
    }

    fn import(&mut self) -> PResult<Import> {
        self.bump();
        let span = self.span();
        let (path, mut name_span) = self.path()?;
        let mut name = path.last().expect("a path has a segment").clone();
        // `as` means something only here, so it stays an ordinary name elsewhere.
        if *self.peek() == Tok::Ident("as".into()) {
            self.bump();
            (name, name_span) = self.ident("a name after `as`")?;
        }
        if matches!(name.as_str(), "Array" | "Map" | "String" | "Float") {
            return Err(error_at(
                Code::DuplicateName,
                name_span,
                format!("`{name}` names built-in functions. Choose another import name with `as`"),
            ));
        }
        if let Some(earlier) = self.imports.iter().find(|import| import.name == name) {
            let message = format!(
                "`{name}` already names the import on line {}; choose another name with `as`",
                earlier.name_span.line
            );
            return Err(error_at(Code::DuplicateName, name_span, message));
        }
        Ok(Import {
            path,
            span,
            name,
            name_span,
        })
    }

    fn imported(&self, name: &str) -> bool {
        self.imports.iter().any(|import| import.name == name)
    }

    /// Reads the name of a function or struct, which no import may have. A variable may,
    /// because `name#` and `name::` never mean a variable.
    fn new_name(&mut self, expected: &str) -> PResult<(String, Span)> {
        let (name, span) = self.ident(expected)?;
        if self.imported(&name) {
            let message =
                format!("`{name}` is an imported module; rename this, or the import with `as`");
            return Err(error_at(Code::DuplicateName, span, message));
        }
        Ok((name, span))
    }

    /// Reads a function up to its body.
    fn fn_header(&mut self, docs: Option<String>) -> PResult<FnDecl> {
        self.bump();
        let (name, span) = self.new_name("a function name")?;
        self.expect(Tok::LParen, "`(`")?;
        let mut params = Vec::new();
        while *self.peek() != Tok::RParen {
            let (name, span) = self.ident("a parameter name or `)`")?;
            self.expect(Tok::Colon, "`:` and a parameter type")?;
            let mode = self.mode();
            let ty = self.type_name()?;
            if *self.peek() == Tok::Assign {
                return Err(self.error(
                    Code::UnsupportedFeature,
                    "default parameter values are not supported in this alpha",
                ));
            }
            params.push(Param {
                name,
                span,
                ty,
                mode,
            });
            if !self.eat(&Tok::Comma) && *self.peek() != Tok::RParen {
                return Err(self.unexpected("`,` or `)`"));
            }
        }
        self.bump();
        let ret = if self.eat(&Tok::Arrow) {
            Some(self.type_name()?)
        } else {
            None
        };
        let needs = if self.names_block("needs") {
            Some(self.services()?)
        } else {
            None
        };
        Ok(FnDecl {
            tokens: 0,
            export: None,
            docs,
            name,
            span,
            params,
            ret,
            needs,
            body: Vec::new(),
        })
    }

    /// Whether this word stands before `{`. Only then is it special, so it stays an
    /// ordinary name everywhere else.
    fn names_block(&self, word: &str) -> bool {
        matches!(self.peek(), Tok::Ident(name) if name == word) && *self.peek_at(1) == Tok::LBrace
    }

    /// Reads `needs {A, B}`.
    fn services(&mut self) -> PResult<Vec<(String, Span)>> {
        self.bump();
        self.bump();
        let mut services = Vec::new();
        loop {
            services.push(self.ident("a service, such as `Input`")?);
            if !self.eat(&Tok::Comma) || *self.peek() == Tok::RBrace {
                break;
            }
        }
        self.eat(&Tok::Newline);
        self.expect(Tok::RBrace, "`,` or `}`")?;
        Ok(services)
    }

    /// Reads `provide {Input = text, FileRead = &files} { ... }`.
    fn provide_stmt(&mut self) -> PResult<Stmt> {
        self.bump();
        self.bump();
        let mut services = Vec::new();
        loop {
            let service = self.ident("a service, such as `Input`")?;
            self.expect(Tok::Assign, "`=`")?;
            let mode = self.mode();
            let value = self.expr()?;
            let given = Arg {
                mode,
                name: None,
                value,
            };
            services.push((service, given));
            if !self.eat(&Tok::Comma) || *self.peek() == Tok::RBrace {
                break;
            }
        }
        self.eat(&Tok::Newline);
        self.expect(Tok::RBrace, "`,` or `}`")?;
        let body = self.block()?;
        Ok(Stmt::Provide { services, body })
    }

    fn mode(&mut self) -> Mode {
        if !self.eat(&Tok::Amp) {
            Mode::Value
        } else if self.eat(&Tok::Mut) {
            Mode::Mut
        } else {
            Mode::Read
        }
    }

    fn type_name(&mut self) -> PResult<TypeName> {
        if *self.peek() == Tok::Amp {
            return Err(self.error(
                Code::InvalidBorrow,
                "only parameters can have a borrowed type",
            ));
        }
        let (mut name, mut span) = self.ident("a type")?;
        if self.eat(&Tok::TypeOpen) {
            self.enter()?;
            let first = self.type_name()?;
            let ty = if name == "Map" {
                self.expect(Tok::Comma, "`,` and a value type")?;
                TypeName::Map(Box::new([first, self.type_name()?]), span)
            } else if name == "Result" {
                self.expect(Tok::Comma, "`,` and an error type")?;
                TypeName::Result(Box::new([first, self.type_name()?]), span)
            } else if name == "Option" {
                TypeName::Option(Box::new(first), span)
            } else {
                TypeName::Array(Box::new(first))
            };
            self.expect(Tok::TypeClose, "`>`")?;
            self.depth -= 1;
            return Ok(ty);
        }
        if *self.peek() == Tok::Hash
            && let Tok::Ident(ty) = self.peek_at(1)
            && self.imported(&name)
        {
            return Err(self.error(
                Code::UnexpectedToken,
                format!("for an imported type, write `{name}::{ty}`"),
            ));
        }
        let mut qualifier = None;
        if self.eat(&Tok::ColonColon) {
            qualifier = Some((name, span));
            (name, span) = self.ident("a type name after `::`")?;
        }
        Ok(TypeName::Named(Callee {
            name,
            span,
            qualifier,
            is_type: true,
        }))
    }

    fn block(&mut self) -> PResult<Vec<Stmt>> {
        self.expect(Tok::LBrace, "`{`")?;
        self.enter()?;
        let mut stmts = Vec::new();
        loop {
            self.skip_newlines();
            if self.eat(&Tok::RBrace) {
                break;
            }
            stmts.push(self.stmt()?);
            match self.peek() {
                Tok::Newline => self.bump(),
                Tok::RBrace => {}
                _ => return Err(self.unexpected("a newline or `}` after the statement")),
            }
        }
        self.depth -= 1;
        Ok(stmts)
    }

    /// Blocks nest through here, so each statement has a function of its own.
    fn stmt(&mut self) -> PResult<Stmt> {
        match self.peek() {
            Tok::Let => self.let_stmt(),
            Tok::If => self.if_stmt(),
            Tok::Match => self.match_stmt(),
            Tok::Ident(_) if self.names_block("provide") => self.provide_stmt(),
            Tok::While => self.while_stmt(),
            Tok::For => self.for_stmt(),
            Tok::Break | Tok::Continue => Ok(Stmt::Jump(self.jump())),
            Tok::Return => self.return_stmt(),
            Tok::Else => Err(self.error(
                Code::MisplacedElse,
                "`else` must be on the same line as the `}` that closes the `if` block, or as the `try` before it",
            )),
            _ => self.assign_or_call(),
        }
    }

    fn let_stmt(&mut self) -> PResult<Stmt> {
        self.bump();
        let (name, span) = self.ident("a variable name")?;
        let ty = if self.eat(&Tok::Colon) {
            Some(self.type_name()?)
        } else {
            None
        };
        self.expect(Tok::Assign, "`=`")?;
        let value = self.expr()?;
        Ok(Stmt::Let {
            name,
            span,
            ty,
            value,
        })
    }

    fn while_stmt(&mut self) -> PResult<Stmt> {
        self.bump();
        self.in_while_condition = true;
        let cond = self.expr()?;
        self.in_while_condition = false;
        let body = self.block()?;
        Ok(Stmt::While { cond, body })
    }

    fn for_stmt(&mut self) -> PResult<Stmt> {
        self.bump();
        let (name, span) = self.ident("a variable name")?;
        let second = if self.eat(&Tok::Comma) {
            Some(self.ident("a name for the map value")?)
        } else {
            None
        };
        self.expect(Tok::In, "`in`")?;
        let mode = self.mode();
        let value = self.expr()?;
        // The checker knows whether a name on its own is already borrowed.
        let bare = mode == Mode::Value
            && matches!(value.kind, ExprKind::Var(..))
            && *self.peek() == Tok::LBrace;
        if second.is_some() && mode != Mode::Read && !bare {
            let code = if mode == Mode::Mut {
                Code::ReadOnly
            } else {
                Code::InvalidBorrow
            };
            return Err(self.error(code, "use `for key, value in &map` to read entries"));
        }
        let over = if mode == Mode::Value && !bare {
            let or = "`..`, as in `0..10`, or `&` before an array, as in `for x in &xs`";
            self.expect(Tok::DotDot, or)?;
            Over::Range(value, self.expr()?)
        } else {
            let collection = Arg {
                name: None,
                value,
                mode,
            };
            Over::Each(collection, second)
        };
        Ok(Stmt::For {
            name,
            span,
            over,
            body: self.block()?,
        })
    }

    fn return_stmt(&mut self) -> PResult<Stmt> {
        let span = self.span();
        self.bump();
        let value = match self.peek() {
            Tok::Newline | Tok::RBrace | Tok::Eof => None,
            _ => Some(self.expr()?),
        };
        Ok(Stmt::Return { span, value })
    }

    /// A statement that starts with an expression.
    fn assign_or_call(&mut self) -> PResult<Stmt> {
        let start = self.pos;
        let target = self.expr()?;
        let update = match *self.peek() {
            Tok::Assign => None,
            Tok::Update(op) => Some((op, self.span())),
            _ if matches!(target.kind, ExprKind::Call { .. } | ExprKind::Try(..)) => {
                return Ok(Stmt::Expr(target));
            }
            _ => {
                let first = &self.tokens[start];
                let mut message = crate::diag::ALONE.to_string();
                if first.tok == Tok::Minus {
                    message += ". To continue an expression, put `-` at the end of the line before";
                }
                return Err(error_at(Code::UnusedValue, first.span, message));
            }
        };
        self.bump();
        // Parentheses disappear from the expression tree.
        let first = &self.tokens[start];
        let mut base = &target;
        while let ExprKind::Field(inner, _) | ExprKind::Index(inner, _) = &base.kind {
            base = inner;
        }
        if !matches!(first.tok, Tok::Ident(_)) || !matches!(base.kind, ExprKind::Var(..)) {
            return Err(error_at(
                Code::UnexpectedToken,
                first.span,
                "assign to a variable or one of its fields, as in `line.to.x = 2`",
            ));
        }
        Ok(Stmt::Assign {
            target: Box::new(target),
            update,
            value: self.expr()?,
        })
    }

    /// What a `match` or `if let` looks at.
    fn matched(&mut self) -> PResult<Arg> {
        let mode = if self.eat(&Tok::Amp) {
            Mode::Read
        } else {
            Mode::Value
        };
        Ok(Arg {
            mode,
            name: None,
            value: self.expr()?,
        })
    }

    /// The name for what is in a case, or `_`, up to the closing parenthesis.
    fn payload(&mut self) -> PResult<(String, Span)> {
        let named = self.ident("a payload name or `_`")?;
        self.expect(Tok::RParen, "`)`")?;
        Ok(named)
    }

    fn match_stmt(&mut self) -> PResult<Stmt> {
        self.bump();
        let input = self.matched()?;
        self.expect(Tok::LBrace, "`{`")?;
        self.enter()?;
        let mut arms = Vec::new();
        self.skip_newlines();
        while !self.eat(&Tok::RBrace) {
            let span = self.span();
            let name = match self.peek() {
                Tok::None => "None".to_owned(),
                Tok::Else => "else".to_owned(),
                Tok::Ident(name) => name.clone(),
                _ => return Err(self.unexpected("a case name")),
            };
            self.bump();
            if matches!(self.peek(), Tok::Hash | Tok::ColonColon) {
                return Err(self.error(
                    Code::UnexpectedToken,
                    "in a match arm, omit the module and type before the case name",
                ));
            }
            let binding = if self.eat(&Tok::LParen) {
                Some(self.payload()?)
            } else {
                None
            };
            self.expect(Tok::FatArrow, "`=>`")?;
            let body = if self.peek() == &Tok::LBrace {
                self.block()?
            } else {
                vec![self.stmt()?]
            };
            arms.push(Arm {
                name,
                span,
                binding,
                body,
            });
            if !matches!(self.peek(), Tok::Newline | Tok::RBrace) {
                return Err(self.unexpected("a newline or `}` after a match arm"));
            }
            self.skip_newlines();
        }
        self.depth -= 1;
        Ok(Stmt::Match { input, arms })
    }

    fn if_stmt(&mut self) -> PResult<Stmt> {
        let start = self.span();
        self.bump();
        if self.eat(&Tok::Let) {
            return self.if_let(start);
        }
        let cond = self.expr()?;
        let then_body = self.block()?;
        let else_body = self.else_body()?;
        Ok(Stmt::If {
            cond,
            then_body,
            else_body,
        })
    }

    /// `if let Some(x) = y { ... }` is a `match` whose `None` arm is the `else`.
    fn if_let(&mut self, start: Span) -> PResult<Stmt> {
        let span = self.span();
        if !matches!(self.peek(), Tok::Ident(name) if name == "Some") {
            return Err(error_at(
                Code::UnexpectedToken,
                span,
                "`if let` looks for the value of an option, as in `if let Some(x) = y`. For a result, use `match`, or `try` with `else`",
            ));
        }
        self.bump();
        self.expect(Tok::LParen, "`(` and a name for the value")?;
        let binding = Some(self.payload()?);
        self.expect(Tok::Assign, "`=`")?;
        let input = self.matched()?;
        let some = Arm {
            name: "Some".into(),
            span,
            binding,
            body: self.block()?,
        };
        let none = Arm {
            name: "None".into(),
            span: start,
            binding: None,
            body: self.else_body()?,
        };
        Ok(Stmt::Match {
            input,
            arms: vec![some, none],
        })
    }

    /// The statements after `else`, or none without it.
    fn else_body(&mut self) -> PResult<Vec<Stmt>> {
        Ok(if !self.eat(&Tok::Else) {
            Vec::new()
        } else if *self.peek() == Tok::If {
            // Each `else if` nests one level deeper in the tree.
            self.enter()?;
            let nested = self.if_stmt()?;
            self.depth -= 1;
            vec![nested]
        } else {
            self.block()?
        })
    }

    fn expr(&mut self) -> PResult<Expr> {
        self.enter()?;
        let tries = *self.peek() == Tok::Try;
        let mut expr = self.or();
        if *self.peek() == Tok::Fallback && expr.is_ok() {
            expr = self.fallback(expr);
        }
        if *self.peek() == Tok::Else && expr.is_ok() {
            expr = self.or_else(expr, tries);
        }
        self.depth -= 1;
        expr
    }

    /// `a ?? b`. In `a ?? b ?? c` the right side is `b ?? c`.
    fn fallback(&mut self, value: PResult<Expr>) -> PResult<Expr> {
        self.binary(value?, BinOp::Fallback, Self::expr)
    }

    /// Apart from `expr`, so that deep nesting pays no stack for it.
    #[inline(never)]
    fn or_else(&mut self, expr: PResult<Expr>, tries: bool) -> PResult<Expr> {
        let mut expr = expr?;
        let ExprKind::Try(_, instead) = &mut expr.kind else {
            return Err(self.error(
                Code::MisplacedElse,
                "`else` belongs to a `try`. Inside a larger expression, put both in parentheses, as in `1 + (try f() else None)`",
            ));
        };
        if !tries || instead.is_some() {
            return Err(self.error(
                Code::MisplacedElse,
                "put `else` right after what the `try` stands for, inside the same parentheses",
            ));
        }
        *instead = Some(Box::new(self.instead()?));
        self.node(expr.kind, expr.span)
    }

    fn jump(&mut self) -> Jump {
        let span = self.span();
        let jump = match self.peek() {
            Tok::Break => Jump::Break(span),
            Tok::Continue => Jump::Continue(span),
            _ => unreachable!(),
        };
        self.bump();
        jump
    }

    /// What to do if a `try` fails.
    fn instead(&mut self) -> PResult<Instead> {
        self.bump();
        let reason = match (self.peek().clone(), self.peek_at(1)) {
            (Tok::Ident(name), Tok::FatArrow) => {
                let span = self.span();
                self.bump();
                self.bump();
                Some((name, span))
            }
            _ => None,
        };
        if matches!(self.peek(), Tok::Break | Tok::Continue) {
            if self.in_while_condition {
                return Err(self.error(
                    Code::MisplacedElse,
                    "a `while` condition cannot jump. Take the value in the loop body and use `break` or `continue` there",
                ));
            }
            if reason.is_some() {
                return Err(self.error(
                    Code::MisplacedElse,
                    "write `else break` or `else continue` without an error name. Use `match` to handle the error",
                ));
            }
            return Ok(Instead::Jump(self.jump()));
        }
        let at = self.span();
        if self.eat(&Tok::Return) {
            let value = match self.peek() {
                Tok::Newline
                | Tok::RBrace
                | Tok::RParen
                | Tok::RBracket
                | Tok::Comma
                // What follows a condition and the start of a range.
                | Tok::LBrace
                | Tok::DotDot
                | Tok::Eof => None,
                _ => Some(self.expr()?),
            };
            return Ok(Instead::Return { reason, value });
        }
        let value = self.expr()?;
        let fails = match &value.kind {
            ExprKind::None => true,
            ExprKind::Call { callee, .. } => callee.qualifier.is_none() && callee.name == "Err",
            _ => false,
        };
        if fails {
            return Ok(Instead::Fail { reason, value });
        }
        Err(error_at(
            Code::MisplacedElse,
            at,
            "`else` after a `try` leaves: write `else return` with a value, `Err(...)` or `None`. To go on with another value, write `option ?? value`, or use `match` on a result",
        ))
    }

    fn or(&mut self) -> PResult<Expr> {
        let mut lhs = self.and()?;
        while *self.peek() == Tok::Or {
            lhs = self.binary(lhs, BinOp::Or, Self::and)?;
        }
        Ok(lhs)
    }

    fn and(&mut self) -> PResult<Expr> {
        let mut lhs = self.not()?;
        while *self.peek() == Tok::And {
            lhs = self.binary(lhs, BinOp::And, Self::not)?;
        }
        Ok(lhs)
    }

    fn not(&mut self) -> PResult<Expr> {
        if *self.peek() != Tok::Not {
            return self.compare();
        }
        let span = self.span();
        self.bump();
        self.enter()?;
        let operand = self.not()?;
        self.depth -= 1;
        self.node(ExprKind::Not(Box::new(operand)), span)
    }

    fn compare(&mut self) -> PResult<Expr> {
        let lhs = self.sum()?;
        let Some(op) = comparison(self.peek()) else {
            return Ok(lhs);
        };
        let expr = self.binary(lhs, op, Self::sum)?;
        if comparison(self.peek()).is_some() {
            return Err(self.error(
                Code::ChainedComparison,
                "comparisons cannot be chained; combine them with `and`",
            ));
        }
        Ok(expr)
    }

    fn sum(&mut self) -> PResult<Expr> {
        let mut lhs = self.product()?;
        loop {
            let op = match self.peek() {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => break,
            };
            lhs = self.binary(lhs, op, Self::product)?;
        }
        Ok(lhs)
    }

    fn product(&mut self) -> PResult<Expr> {
        let mut lhs = self.unary()?;
        loop {
            let op = match self.peek() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Percent => BinOp::Rem,
                _ => break,
            };
            lhs = self.binary(lhs, op, Self::unary)?;
        }
        Ok(lhs)
    }

    /// Consumes the operator at the cursor and parses its right operand.
    fn binary(
        &mut self,
        lhs: Expr,
        op: BinOp,
        rhs: fn(&mut Self) -> PResult<Expr>,
    ) -> PResult<Expr> {
        let span = self.span();
        self.bump();
        let rhs = rhs(self)?;
        self.node(ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)), span)
    }

    /// Every nested expression comes through here, so each prefix has a function of its own.
    fn unary(&mut self) -> PResult<Expr> {
        match self.peek() {
            Tok::Try => self.tried(),
            Tok::Move => self.moved(),
            Tok::Minus => self.negative(),
            _ => self.postfix(),
        }
    }

    fn tried(&mut self) -> PResult<Expr> {
        let span = self.span();
        self.bump();
        self.enter()?;
        let operand = self.unary()?;
        self.depth -= 1;
        self.node(ExprKind::Try(Box::new(operand), None), span)
    }

    fn moved(&mut self) -> PResult<Expr> {
        let at = self.span();
        self.bump();
        let (name, _) = self.ident("the variable to move")?;
        if matches!(
            self.peek(),
            Tok::Dot | Tok::LParen | Tok::LBracket | Tok::Hash | Tok::ColonColon
        ) {
            return Err(error_at(
                Code::InvalidMove,
                at,
                "move a whole variable, as in `move tile`",
            ));
        }
        self.node(ExprKind::Move(name), at)
    }

    fn negative(&mut self) -> PResult<Expr> {
        let span = self.span();
        self.bump();
        // A minus applied to a literal is part of the literal, so the most
        // negative Int is writable.
        if let Tok::Int(magnitude) = *self.peek() {
            self.bump();
            let value =
                i32::try_from(-i64::from(magnitude)).expect("lexer caps literal magnitude at 2^31");
            return self.node(ExprKind::Int(value), span);
        }
        if let Tok::Float(bits) = *self.peek() {
            self.bump();
            let value = -f64::from_bits(bits);
            return self.node(ExprKind::Float(value.to_bits()), span);
        }
        self.enter()?;
        let operand = self.unary()?;
        self.depth -= 1;
        self.node(ExprKind::Neg(Box::new(operand)), span)
    }

    /// A value and the fields and elements taken from it.
    fn postfix(&mut self) -> PResult<Expr> {
        let mut expr = self.primary()?;
        loop {
            let at = self.span();
            if self.eat(&Tok::Dot) {
                let (name, span) = self.ident("a field name")?;
                expr = self.node(ExprKind::Field(Box::new(expr), name), span)?;
            } else if self.eat(&Tok::LBracket) {
                let index = self.expr()?;
                self.expect(Tok::RBracket, "`]`")?;
                expr = self.node(ExprKind::Index(Box::new(expr), Box::new(index)), at)?;
            } else {
                return Ok(expr);
            }
        }
    }

    /// A string with values in it. The tokens of each value stand apart, up to its `)`.
    #[inline(never)]
    fn holes(&mut self, holes: Holes<Vec<Token>>) -> PResult<Expr> {
        let span = self.span();
        self.bump();
        self.enter()?;
        let mut values = Vec::new();
        for (before, tokens) in holes.values {
            let outer = std::mem::replace(&mut self.tokens, tokens);
            let pos = std::mem::take(&mut self.pos);
            if *self.peek() == Tok::Eof {
                let message = "put a value between `\\(` and `)`";
                return Err(self.error(Code::UnexpectedToken, message));
            }
            values.push((before, self.expr()?));
            if *self.peek() != Tok::Eof {
                return Err(self.unexpected("`)` after the value in this string"));
            }
            self.tokens = outer;
            self.pos = pos;
        }
        self.depth -= 1;
        let last = holes.last;
        self.node(ExprKind::Holes(Box::new(Holes { values, last })), span)
    }

    fn primary(&mut self) -> PResult<Expr> {
        let span = self.span();
        let kind = match self.peek().clone() {
            Tok::Match => {
                return Err(self.error(
                    Code::UnexpectedToken,
                    "`match` is a statement. Use `return` in each arm, or initialize a variable before `match` (e.g. `let x = 0`) and assign to it in each arm",
                ));
            }
            Tok::Amp => {
                return Err(self.error(
                    Code::InvalidBorrow,
                    "borrows are only allowed as call arguments",
                ));
            }
            Tok::Int(magnitude) => {
                if magnitude == MAX_LITERAL_MAGNITUDE {
                    return Err(self.error(
                        Code::IntegerRange,
                        format!("integer literal `{magnitude}` is out of range for Int"),
                    ));
                }
                ExprKind::Int(magnitude.try_into().expect("checked against 2^31"))
            }
            Tok::Float(bits) => ExprKind::Float(bits),
            Tok::True => ExprKind::Bool(true),
            Tok::False => ExprKind::Bool(false),
            Tok::None => ExprKind::None,
            Tok::Str(text) => ExprKind::Str(text),
            Tok::Holes(holes) => return self.holes(*holes),
            Tok::Ident(_)
                if matches!(self.peek_at(1), Tok::LParen | Tok::Hash | Tok::ColonColon) =>
            {
                return if self.is_case() {
                    self.case()
                } else {
                    self.call()
                };
            }
            Tok::Ident(name) => ExprKind::Var(name, self.tokens[self.pos].byte),
            Tok::LBracket => {
                self.bump();
                let mut values = Vec::new();
                while !self.eat(&Tok::RBracket) {
                    values.push(self.expr()?);
                    if !self.eat(&Tok::Comma) {
                        self.expect(Tok::RBracket, "`]`")?;
                        break;
                    }
                }
                return self.node(ExprKind::Array(values), span);
            }
            Tok::LParen => {
                self.bump();
                let mut inner = self.expr()?;
                self.expect(Tok::RParen, "`)`")?;
                // Parentheses leave no node, but they still count as a level.
                inner.height += 1;
                return Ok(inner);
            }
            _ => return Err(self.no_expression()),
        };
        self.bump();
        self.node(kind, span)
    }

    // An import and a local type cannot share a name.
    fn is_case(&self) -> bool {
        let Tok::Ident(first) = self.peek() else {
            return false;
        };
        match self.peek_at(1) {
            Tok::Hash => self.enums.contains(first),
            Tok::ColonColon => self.peek_at(3) == &Tok::Hash && self.imported(first),
            _ => false,
        }
    }

    fn case(&mut self) -> PResult<Expr> {
        let span = self.span();
        let TypeName::Named(ty) = self.type_name()? else {
            unreachable!()
        };
        self.expect(Tok::Hash, "`#`")?;
        let case = self.ident("an enum case")?;
        let value = if self.eat(&Tok::LParen) {
            if self.peek() == &Tok::RParen {
                return Err(error_at(
                    Code::UnexpectedToken,
                    case.1,
                    format!(
                        "give `{}` a value or omit the parentheses for a case without a payload",
                        case.0
                    ),
                ));
            }
            let value = self.expr()?;
            self.eat(&Tok::Comma);
            self.expect(Tok::RParen, "`)` after the payload")?;
            Some(Box::new(value))
        } else {
            None
        };
        self.node(
            ExprKind::Case {
                ty: Box::new(ty),
                case: Box::new(case),
                value,
            },
            span,
        )
    }

    fn call(&mut self) -> PResult<Expr> {
        let span = self.span();
        let callee = Box::new(self.callee()?);
        if self.peek() == &Tok::Lt
            && callee.name == "decode"
            && let Some((alias, _)) = &callee.qualifier
            && self
                .imports
                .iter()
                .any(|import| import.name == *alias && import.path == ["std", "json"])
        {
            return Err(self.error(Code::TypeMismatch, crate::diag::JSON_TARGET));
        }
        self.expect(Tok::LParen, "`(`")?;
        let mut args: Vec<Arg> = Vec::new();
        while *self.peek() != Tok::RParen {
            if matches!(self.peek(), Tok::Invalid(_)) {
                return Err(self.unexpected("an argument"));
            }
            let name = match self.peek() {
                Tok::Ident(name) if self.peek_at(1) == &Tok::Colon => {
                    let name = (name.clone(), self.span());
                    self.bump();
                    self.bump();
                    Some(name)
                }
                _ => None,
            };
            if name.is_none() && args.iter().any(|a| a.name.is_some()) {
                return Err(self.error(
                    Code::PositionalAfterNamed,
                    "positional arguments must come before named arguments",
                ));
            }
            let mode = self.mode();
            let value = match self.peek() {
                Tok::Dot => self.selector()?,
                _ => self.expr()?,
            };
            args.push(Arg { name, value, mode });
            if !self.eat(&Tok::Comma) && *self.peek() != Tok::RParen {
                return Err(self.unexpected("`,` or `)`"));
            }
        }
        self.bump();
        self.node(ExprKind::Call { callee, args }, span)
    }

    fn selector(&mut self) -> PResult<Expr> {
        let span = self.span();
        let mut fields = Vec::new();
        while self.eat(&Tok::Dot) {
            fields.push(self.ident("a field name after `.`")?);
        }
        self.node(ExprKind::Selector(fields), span)
    }

    fn callee(&mut self) -> PResult<Callee> {
        let (first, first_span) = self.ident("a function name")?;
        if matches!(self.peek(), Tok::Hash | Tok::ColonColon)
            && *self.peek_at(2) == Tok::ColonColon
            && !matches!(self.peek_at(4), Tok::Hash | Tok::ColonColon)
            && let (Tok::Ident(ty), Tok::Ident(case)) = (self.peek_at(1), self.peek_at(3))
            && self.imported(&first)
        {
            let separator = if *self.peek() == Tok::Hash { 0 } else { 2 };
            return Err(error_at(
                Code::UnexpectedToken,
                self.tokens[self.pos + separator].span,
                format!("for an enum case, write `{first}::{ty}#{case}`"),
            ));
        }
        if *self.peek() == Tok::ColonColon && self.peek_at(2) == &Tok::LParen {
            self.bump();
            let (name, span) = self.ident("a type name after `::`")?;
            return Ok(Callee {
                is_type: true,
                qualifier: Some((first, first_span)),
                name,
                span,
            });
        }
        if *self.peek() == Tok::ColonColon {
            return Err(self.error(
                Code::UnimportedModule, "this alpha reaches other modules only through an import; write `import a::b` at the top of the file, then `b#name(...)`",
            ));
        }
        if !self.eat(&Tok::Hash) {
            return Ok(Callee {
                is_type: false,
                qualifier: None,
                name: first,
                span: first_span,
            });
        }
        let (name, span) = self.ident("a function name after `#`")?;
        Ok(Callee {
            is_type: false,
            qualifier: Some((first, first_span)),
            name,
            span,
        })
    }

    fn ident(&mut self, expected: &str) -> PResult<(String, Span)> {
        let Tok::Ident(name) = self.peek().clone() else {
            return Err(self.unexpected(expected));
        };
        let span = self.span();
        self.bump();
        Ok((name, span))
    }

    fn expect(&mut self, tok: Tok, expected: &str) -> PResult<()> {
        if self.eat(&tok) {
            Ok(())
        } else if tok == Tok::LBrace
            && *self.peek() == Tok::Newline
            && let Some(error) = leading_operator(&self.tokens[self.pos + 1])
        {
            // A split condition reaches the newline before we parse the next line.
            Err(error)
        } else {
            Err(self.unexpected(expected))
        }
    }

    fn eat(&mut self, tok: &Tok) -> bool {
        let found = self.peek() == tok;
        if found {
            self.bump();
        }
        found
    }

    /// Opens a level while the parser descends into nested syntax.
    fn enter(&mut self) -> PResult<()> {
        self.depth += 1;
        self.check_nesting(self.depth)
    }

    /// Builds an expression one level above its tallest operand.
    ///
    /// A chain such as `1 + 2 + 3` is built in a loop, and each operator sinks
    /// the tree built so far one level deeper. Descent depth alone misses that,
    /// so every node checks its full height from the current depth.
    fn node(&self, kind: ExprKind, span: Span) -> PResult<Expr> {
        let (height, may_write) = match &kind {
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::None
            | ExprKind::Str(_)
            | ExprKind::Selector(_)
            | ExprKind::Var(..) => (0, false),
            ExprKind::Move(_) => (0, true),
            ExprKind::Case { value, .. } => value
                .as_ref()
                .map_or((0, false), |v| (v.height + 1, v.may_write)),
            ExprKind::Try(operand, instead) => match instead.as_deref() {
                Some(
                    Instead::Fail { value, .. }
                    | Instead::Return {
                        value: Some(value), ..
                    },
                ) => (
                    operand.height.max(value.height) + 1,
                    operand.may_write || value.may_write,
                ),
                _ => (operand.height + 1, operand.may_write),
            },
            ExprKind::Field(operand, _) | ExprKind::Neg(operand) | ExprKind::Not(operand) => {
                (operand.height + 1, operand.may_write)
            }
            ExprKind::Holes(holes) => (
                holes
                    .values
                    .iter()
                    .map(|(_, v)| v.height + 1)
                    .max()
                    .unwrap_or(0),
                holes.values.iter().any(|(_, v)| v.may_write),
            ),
            ExprKind::Array(values) => (
                values.iter().map(|v| v.height + 1).max().unwrap_or(0),
                values.iter().any(|v| v.may_write),
            ),
            ExprKind::Binary(_, lhs, rhs) | ExprKind::Index(lhs, rhs) => (
                lhs.height.max(rhs.height) + 1,
                lhs.may_write || rhs.may_write,
            ),
            ExprKind::Call { args, .. } => (
                args.iter()
                    .map(|arg| arg.value.height + 1)
                    .max()
                    .unwrap_or(0),
                args.iter()
                    .any(|arg| arg.mode == Mode::Mut || arg.value.may_write),
            ),
        };
        self.check_nesting(self.depth + height)?;
        Ok(Expr {
            kind,
            span,
            height,
            may_write,
        })
    }

    fn check_nesting(&self, depth: u32) -> PResult<()> {
        if depth > MAX_NESTING {
            return Err(self.error(
                Code::NestingTooDeep,
                format!("nesting is too deep; the limit is {MAX_NESTING} levels"),
            ));
        }
        Ok(())
    }

    fn skip_newlines(&mut self) {
        while *self.peek() == Tok::Newline {
            self.bump();
        }
    }

    fn peek(&self) -> &Tok {
        self.peek_at(0)
    }

    /// The token `ahead` positions on, clamped to the final `Eof` or `Invalid`.
    fn peek_at(&self, ahead: usize) -> &Tok {
        let last = self.tokens.len() - 1;
        &self.tokens[(self.pos + ahead).min(last)].tok
    }

    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }

    fn bump(&mut self) {
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
    }

    fn error(&self, code: Code, message: impl Into<String>) -> Box<Diagnostic> {
        error_at(code, self.span(), message)
    }

    fn no_expression(&self) -> Box<Diagnostic> {
        if self.pos > 0
            && self.tokens[self.pos - 1].tok == Tok::Newline
            && let Some(error) = leading_operator(&self.tokens[self.pos])
        {
            return error;
        }
        self.unexpected("an expression")
    }

    /// Reports the token at the cursor. An `Invalid` token reports the lexer's
    /// error, since no rule can accept it.
    fn unexpected(&self, expected: &str) -> Box<Diagnostic> {
        let found = match self.peek() {
            Tok::Invalid(error) => return error.clone(),
            Tok::Ident(name) => format!("`{name}`"),
            Tok::Int(n) => format!("`{n}`"),
            Tok::Float(bits) => format!("`{}`", crate::float::text(f64::from_bits(*bits))),
            Tok::Str(_) => "a string literal".into(),
            Tok::Holes(..) => "a string with a value in it".into(),
            Tok::Doc(_) => "a `///` comment".into(),
            Tok::Newline => "the end of the line".into(),
            Tok::Eof => "the end of the file".into(),
            tok => format!("`{}`", keyword_or_symbol(tok)),
        };
        self.error(
            Code::UnexpectedToken,
            format!("expected {expected}, found {found}"),
        )
    }
}

fn error_at(code: Code, span: Span, message: impl Into<String>) -> Box<Diagnostic> {
    Box::new(Diagnostic::new(code, span, message))
}

/// An operator at the start of a line usually continues the expression above.
fn leading_operator(token: &Token) -> Option<Box<Diagnostic>> {
    let op = &token.tok;
    let binary = matches!(op, Tok::Fallback | Tok::Or | Tok::And)
        || matches!(
            op,
            Tok::Plus | Tok::Minus | Tok::Star | Tok::Slash | Tok::Percent
        )
        || comparison(op).is_some();
    if !binary {
        return None;
    }
    let name = keyword_or_symbol(op);
    Some(error_at(
        Code::UnexpectedToken,
        token.span,
        format!("put `{name}` at the end of the line before"),
    ))
}

fn comparison(tok: &Tok) -> Option<BinOp> {
    match tok {
        Tok::EqEq => Some(BinOp::Eq),
        Tok::NotEq => Some(BinOp::Ne),
        Tok::Lt => Some(BinOp::Lt),
        Tok::Le => Some(BinOp::Le),
        Tok::Gt => Some(BinOp::Gt),
        Tok::Ge => Some(BinOp::Ge),
        _ => None,
    }
}

fn keyword_or_symbol(tok: &Tok) -> &'static str {
    match tok {
        Tok::Import => "import",
        Tok::Export => EXPORT,
        Tok::Struct => "struct",
        Tok::Enum => "enum",
        Tok::Move => "move",
        Tok::Try => "try",
        Tok::Match => "match",
        Tok::FatArrow => "=>",
        Tok::Dot => ".",
        Tok::DotDot => "..",
        Tok::For => "for",
        Tok::In => "in",
        Tok::Fn => "fn",
        Tok::Let => "let",
        Tok::If => "if",
        Tok::Else => "else",
        Tok::While => "while",
        Tok::Return => "return",
        Tok::Break => "break",
        Tok::Continue => "continue",
        Tok::True => "true",
        Tok::False => "false",
        Tok::None => "None",
        Tok::And => "and",
        Tok::Or => "or",
        Tok::Fallback => "??",
        Tok::Not => "not",
        Tok::Amp => "&",
        Tok::Mut => "mut",
        Tok::LParen => "(",
        Tok::RParen => ")",
        Tok::LBracket => "[",
        Tok::RBracket => "]",
        Tok::TypeOpen => "<",
        Tok::TypeClose => ">",
        Tok::LBrace => "{",
        Tok::RBrace => "}",
        Tok::Comma => ",",
        Tok::Colon => ":",
        Tok::ColonColon => "::",
        Tok::Hash => "#",
        Tok::Arrow => "->",
        Tok::Assign => "=",
        Tok::Update(BinOp::Add) => "+=",
        Tok::Update(BinOp::Sub) => "-=",
        Tok::Update(BinOp::Mul) => "*=",
        Tok::Update(BinOp::Div) => "/=",
        Tok::Update(_) => "%=",
        Tok::Plus => "+",
        Tok::Minus => "-",
        Tok::Star => "*",
        Tok::Slash => "/",
        Tok::Percent => "%",
        Tok::EqEq => "==",
        Tok::NotEq => "!=",
        Tok::Lt => "<",
        Tok::Le => "<=",
        Tok::Gt => ">",
        Tok::Ge => ">=",
        Tok::Ident(_)
        | Tok::Int(_)
        | Tok::Float(_)
        | Tok::Str(_)
        | Tok::Holes(..)
        | Tok::Doc(_)
        | Tok::Newline
        | Tok::Eof
        | Tok::Invalid(_) => {
            unreachable!("described by `unexpected`")
        }
    }
}

// Nothing outside the parser can observe imports and exports until modules
// compile, so these check the tree itself.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn error(source: &str) -> String {
        match parse(lex(source)) {
            Ok(_) => panic!("expected a syntax error in:\n{source}"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn imports_exports_and_qualified_calls_reach_the_tree() {
        let source = "\
import pattern
import net::http as web

export fn total(as: Int) -> Int {
    return pattern#rank(as, y: web#port())
}
fn helper() {
}
";
        let file = parse(lex(source)).unwrap();

        let imports: Vec<_> = file
            .imports
            .iter()
            .map(|import| (import.path.join("::"), import.name.as_str()))
            .collect();
        assert_eq!(
            imports,
            [("pattern".into(), "pattern"), ("net::http".into(), "web")]
        );

        let [total, helper] = file.functions.as_slice() else {
            panic!("expected two functions");
        };
        assert_eq!(total.export, Some(Span { line: 4, col: 1 }));
        assert_eq!(total.span, Span { line: 4, col: 11 });
        assert_eq!(helper.export, None);

        let [
            Stmt::Return {
                value: Some(call), ..
            },
        ] = total.body.as_slice()
        else {
            panic!("expected one return");
        };
        let ExprKind::Call { callee, args } = &call.kind else {
            panic!("expected a call");
        };
        assert_eq!(call.span, Span { line: 5, col: 12 });
        assert_eq!(callee.qualifier.as_ref().unwrap().0, "pattern");
        assert_eq!(callee.name, "rank");
        assert_eq!(callee.span, Span { line: 5, col: 20 });
        let ExprKind::Call { callee, .. } = &args[1].value.kind else {
            panic!("expected a nested call");
        };
        assert_eq!(callee.qualifier.as_ref().unwrap().0, "web");
    }

    #[test]
    fn misplaced_or_clashing_module_syntax_is_reported_where_it_is() {
        let cases = [
            (
                "import a::http\nimport b::http\n",
                "2:11: error: `http` already names the import on line 1; choose another name with `as`",
            ),
            (
                "import a\nimport b as a\n",
                "2:13: error: `a` already names the import on line 1; choose another name with `as`",
            ),
            (
                "fn f() {\n}\nimport a\n",
                "3:1: error: imports go at the top of the file, before any declaration",
            ),
            (
                "import a\nfn a() {\n}\n",
                "2:4: error: `a` is an imported module; rename this, or the import with `as`",
            ),
            (
                "import a\nstruct a {\nn: Int\n}\n",
                "2:8: error: `a` is an imported module; rename this, or the import with `as`",
            ),
            (
                "import a::\n",
                "2:1: error: expected a module name after `::`, found the end of the file",
            ),
            (
                "import a b\n",
                "1:10: error: expected a newline after the import, found `b`",
            ),
            (
                "export a#b\n",
                "1:8: error: expected `fn`, `struct` or `enum` after `export`, found `a`",
            ),
            (
                "fn f() {\n    a::b#c()\n}\n",
                "2:6: error: this alpha reaches other modules only through an import; write `import a::b` at the top of the file, then `b#name(...)`",
            ),
            (
                "import std::json\nfn f() { json::a::b#go() }",
                "2:14: error: this alpha reaches other modules only through an import; write `import a::b` at the top of the file, then `b#name(...)`",
            ),
            (
                "import std::json\nfn child(doc: &json#Document) {}",
                "2:20: error: for an imported type, write `json::Document`",
            ),
            (
                "import std::json as j\nfn f() { return j::Value::Null }",
                "2:25: error: for an enum case, write `j::Value#Null`",
            ),
            (
                "import std::json\nfn f() { return json#Value::Null }",
                "2:21: error: for an enum case, write `json::Value#Null`",
            ),
            (
                "import std::json\nfn f() { match x { json::Value::Null => return } }",
                "2:24: error: in a match arm, omit the module and type before the case name",
            ),
            (
                "fn f() {\n    a#b\n}\n",
                "2:8: error: expected `(`, found the end of the line",
            ),
        ];
        for (source, expected) in cases {
            assert_eq!(error(source), expected, "in:\n{source}");
        }
    }
}
