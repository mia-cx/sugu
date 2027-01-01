//! Source locations and compile-time diagnostics.

use std::fmt::{self, Write};

/// Why a statement that is only a value is refused.
pub const ALONE: &str =
    "only a call or `try` can stand alone. Use this value, as in `let x = ...`, or remove it";

pub(crate) const JSON_TARGET: &str =
    "give the JSON value a type, as in `let rows: Array<Issue> = try json#decode(text)`";

/// A 1-based line and column within a source file. Columns count Unicode
/// scalar values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub line: u32,
    pub col: u32,
}

/// One compile error, rendered as `PATH:LINE:COLUMN: error: MESSAGE`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: Code,
    pub span: Span,
    pub message: String,
    /// Present only when the edit is certain to be what was meant.
    pub fix: Option<Fix>,
}

/// Replaces the bytes from `start` up to `end` of the same file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

impl Diagnostic {
    pub(crate) fn needs_move(span: Span, byte: usize, message: String) -> Self {
        Self::new(Code::MoveRequired, span, message).with_fix(Fix {
            start: byte,
            end: byte,
            replacement: "move ".into(),
        })
    }

    pub fn new(code: Code, span: Span, message: impl Into<String>) -> Self {
        Diagnostic {
            code,
            span,
            message: message.into(),
            fix: None,
        }
    }

    pub(crate) fn with_fix(self, fix: Fix) -> Self {
        Diagnostic {
            fix: Some(fix),
            ..self
        }
    }

    pub fn render(&self, path: &str) -> String {
        format!("{path}:{self}")
    }

    /// One entry of `sugu check --json`.
    pub fn json(&self, path: &str) -> String {
        json_entry(
            self.code,
            path,
            Some(self.span),
            &self.message,
            self.fix.as_ref(),
        )
    }
}

/// `LINE:COLUMN: error: MESSAGE`, for source without a path.
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{}:{}: error: {}",
            self.span.line, self.span.col, self.message
        )
    }
}

/// An error entry for a tool. Errors about a file as a whole have no span.
pub fn json_entry(
    code: Code,
    path: &str,
    span: Option<Span>,
    message: &str,
    fix: Option<&Fix>,
) -> String {
    let (line, column) = match span {
        Some(Span { line, col }) => (line.to_string(), col.to_string()),
        None => ("null".into(), "null".into()),
    };
    let fix = match fix {
        Some(fix) => format!(
            r#"{{"start":{},"end":{},"replacement":{}}}"#,
            fix.start,
            fix.end,
            json_string(&fix.replacement)
        ),
        None => "null".into(),
    };
    format!(
        r#"{{"code":"{}","file":{},"line":{line},"column":{column},"message":{},"fix":{fix}}}"#,
        code.as_str(),
        json_string(path),
        json_string(message),
    )
}

pub fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c < ' ' => write!(out, "\\u{:04x}", u32::from(c)).expect("a string accepts text"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

macro_rules! codes {
    ($($name:ident $text:literal $explanation:literal)*) => {
        /// What kind of mistake an error is about. Tools may rely on the text
        /// of a code; messages may change at any time.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[non_exhaustive]
        pub enum Code {
            $(#[doc = $explanation] $name,)*
        }

        impl Code {
            pub const ALL: &[Code] = &[$(Code::$name),*];

            pub fn as_str(self) -> &'static str {
                match self { $(Code::$name => $text),* }
            }

            /// One line about the cause and what to do.
            pub fn explanation(self) -> &'static str {
                match self { $(Code::$name => $explanation),* }
            }
        }
    };
}

// `docs/errors.md` is written from this list, in this order.
codes! {
    UnreadableFile "unreadable-file" "The file or folder doesn't exist or can't be opened."
    MissingMainFile "missing-main-file" "A package needs a `main.sg` in its top folder."
    ReservedModule "reserved-module" "Names that start with `std` belong to the standard library, and names below `host` to an app that runs scripts. Move the file to another folder."
    InvalidModulePath "invalid-module-path" "Folder and file names become module names, so each must be a Sugu name such as `color_mix`."
    InvalidUtf8 "invalid-utf8" "Source files are UTF-8 text. Save the file in that encoding."

    UnexpectedCharacter "unexpected-character" "This character means nothing in Sugu outside strings and comments. Names use ASCII letters, digits and `_`."
    UnexpectedToken "unexpected-token" "The code doesn't fit the grammar here. The message says what was expected."
    UnsupportedFeature "unsupported-feature" "This version of Sugu doesn't have the feature yet."
    WordOperator "word-operator" "Logic is written with the words `and`, `or` and `not`. A single `?` is `try` before the call, or `??` for another value."
    Semicolon "semicolon" "A newline ends a statement. Remove the semicolon."
    UnusedValue "unused-value" "Only a call or `try` can stand alone as a statement. Use the value, or remove it. A line that starts with `-` doesn't continue the line before."
    MisplacedElse "misplaced-else" "`else` goes on the same line as the `}` before it. After a `try`, it is followed by `return`, `break`, `continue`, `Err(...)` or `None`, and both stand in parentheses inside a larger expression."
    ChainedComparison "chained-comparison" "`a < b < c` isn't allowed. Write `a < b and b < c`."
    NestingTooDeep "nesting-too-deep" "Blocks and expressions can nest 200 levels. Split the code into functions or variables."
    StrayDocs "stray-docs" "`///` documents the declaration below it. Use `//` for other comments."

    InvalidInteger "invalid-integer" "Whole numbers are written with digits only, without a leading zero."
    IntegerRange "integer-range" "Int holds -2147483648 to 2147483647."
    InvalidFloat "invalid-float" "Decimal numbers are written like `1.5`, `2e10` or `1.5e-7`."
    FloatRange "float-range" "Float holds numbers up to about 1.8e308, and the smallest above zero is about 5e-324."
    UnterminatedString "unterminated-string" "A string ends with `\"` on the line where it starts."
    InvalidString "invalid-string" "The string has an unknown escape or a NUL character."

    LateImport "late-import" "Imports go above every declaration."
    UnknownModule "unknown-module" "No file in the package matches the import. `net::http` is `net/http.sg`, with the same capitals. A folder with a `main.sg` of its own is another package."
    UnimportedModule "unimported-module" "Import the module at the top of the file, then call it by its last name, such as `http#get()`."
    NotExported "not-exported" "The module has no exported declaration of this kind with this name."
    WrongExportKind "wrong-export-kind" "The module exports a different kind of declaration. Use `#` for functions and `::` for types. Construct an imported enum case with `module::Type#Case`."
    NeedsPackage "needs-package" "In a single file, only modules of the standard library can be imported, such as `std::math`. For anything else, and for exports, make a folder with `main.sg` and pass that."

    MissingMain "missing-main" "A program needs `fn main()`."
    InvalidMain "invalid-main" "`main` takes nothing or one `Array<String>`, and returns nothing, an Int, or a `Result<Nothing, String>` or `Result<Int, String>`."
    DuplicateName "duplicate-name" "The name is already taken here. Choose another."
    UnknownVariable "unknown-variable" "No variable with this name is visible here."
    UnknownFunction "unknown-function" "This file has no function with this name."
    UnknownType "unknown-type" "No type has this name."
    PrivateType "private-type" "A type in an exported signature must itself be exported."
    TooLarge "too-large" "A struct, enum, result or option takes at most 4,096 bytes, and the variables of one function 65,536. A number takes 4 bytes and a text 16. Split it up, or pass large structs with `&`."
    EmptyStruct "empty-struct" "A struct needs at least one field."
    MoveRequired "move-required" "A value with one owner needs an explicit transfer. Write `move x` to hand it over, or `move struct` or `move enum` for a type containing it."
    InvalidMove "invalid-move" "Only an owned, noncopyable variable can move. To take a field or borrowed value, replace it."
    MovedValue "moved-value" "This variable has already given up its value. Assign a new one before using it again."
    RecursiveStruct "recursive-struct" "A struct or enum cannot contain itself, even indirectly. Store nodes in an array and refer to children by index."
    StructDepth "struct-depth" "Structs, enums, results, options, arrays and maps can nest at most 32 levels deep."
    NeedsAllocator "needs-allocator" "With `--no-alloc`, code cannot create text or own, grow or free an array or map. Reading text and borrowed collections is allowed."
    UnknownField "unknown-field" "This type has no field with that name."
    MissingField "missing-field" "Give a value for every field when creating a struct."
    DuplicateField "duplicate-field" "Give each field a value only once."
    UnnamedField "unnamed-field" "Write each field name before its value, as in `Pixel(r: 12)`."

    TypeMismatch "type-mismatch" "The value has another type than this place needs."
    MissingCase "missing-case" "A match leaves out enum cases. Add the listed arms or handle the remaining cases with a final `else`."
    UnhandledResult "unhandled-result" "A Result can fail. Use `try`, `match`, return it, or store it."
    NoValue "no-value" "The function returns nothing, so its result can't be used."
    ReturnValue "return-value" "`return` needs a value exactly when the function declares a return type."
    MissingReturn "missing-return" "The function declares a return type, but some path reaches its end without `return`."

    MisplacedExpect "misplaced-expect" "`expect` works only inside a `test`."
    ComputedExpectation "computed-expectation" "Write the expected value out, second. A value calculated by code can be wrong in the same way as the code it checks."
    MissingNeeds "missing-needs" "A function uses a service, such as `Input`, that it doesn't declare. Write `needs {Input}` after its result, or in a test, wrap the call in `provide {Input = \"text\"} { ... }`."
    UnusedNeeds "unused-needs" "The function declares a service that neither it nor anything it calls uses."
    UnknownService "unknown-service" "No service has this name. There are `Input`, `FileRead`, `FileWrite` and `Programs`."
    ProvideOutsideTest "provide-outside-test" "Only tests can use `provide`."
    UselessTest "useless-test" "The test or check can't fail. Compare something the code produces with the value it should be."

    MissingArgument "missing-argument" "The call leaves out a parameter. Every parameter needs a value."
    TooManyArguments "too-many-arguments" "The call has more values than the function has parameters."
    UnknownArgument "unknown-argument" "The function has no parameter with this name."
    NamedArgument "named-argument" "Several values for `print` go in order, without names."
    DuplicateArgument "duplicate-argument" "The call gives one parameter two values."
    PositionalAfterNamed "positional-after-named" "Arguments without a name come before named ones."
    ArgumentMode "argument-mode" "Use `&` to lend a value for reading. A borrowed parameter can pass straight to a reader. Always write `&mut` to allow changes."
    InvalidBorrow "invalid-borrow" "Only parameters can have borrowed types. Pass a variable, field, array element or map entry at the call. With `&`, a value without a name works too."
    ReadOnly "read-only" "A parameter borrowed with `&` cannot be changed or passed on with `&mut`."
    BorrowConflict "borrow-conflict" "A mutable borrow needs exclusive access during the call. Later arguments can read a reserved variable but cannot change it."
}
