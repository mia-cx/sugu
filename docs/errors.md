# Error codes

Every error that `sugu check --json` prints has one of these codes. A code keeps its
meaning between versions; messages can change.

<!-- Written from the list in host/src/diag.rs by `UPDATE_DOCS=1 cargo test`. -->

| Code | What it means |
| --- | --- |
| `unreadable-file` | The file or folder doesn't exist or can't be opened. |
| `missing-main-file` | A package needs a `main.sg` in its top folder. |
| `reserved-module` | Names that start with `std` belong to the standard library, and names below `host` to an app that runs scripts. Move the file to another folder. |
| `invalid-module-path` | Folder and file names become module names, so each must be a Sugu name such as `color_mix`. |
| `invalid-utf8` | Source files are UTF-8 text. Save the file in that encoding. |
| `unexpected-character` | This character means nothing in Sugu outside strings and comments. Names use ASCII letters, digits and `_`. |
| `unexpected-token` | The code doesn't fit the grammar here. The message says what was expected. |
| `unsupported-feature` | This version of Sugu doesn't have the feature yet. |
| `word-operator` | Logic is written with the words `and`, `or` and `not`. A single `?` is `try` before the call, or `??` for another value. |
| `semicolon` | A newline ends a statement. Remove the semicolon. |
| `unused-value` | Only a call or `try` can stand alone as a statement. Use the value, or remove it. A line that starts with `-` doesn't continue the line before. |
| `misplaced-else` | `else` goes on the same line as the `}` before it. After a `try`, it is followed by `return`, `break`, `continue`, `Err(...)` or `None`, and both stand in parentheses inside a larger expression. |
| `chained-comparison` | `a < b < c` isn't allowed. Write `a < b and b < c`. |
| `nesting-too-deep` | Blocks and expressions can nest 200 levels. Split the code into functions or variables. |
| `stray-docs` | `///` documents the declaration below it. Use `//` for other comments. |
| `invalid-integer` | Whole numbers are written with digits only, without a leading zero. |
| `integer-range` | Int holds -2147483648 to 2147483647. |
| `invalid-float` | Decimal numbers are written like `1.5`, `2e10` or `1.5e-7`. |
| `float-range` | Float holds numbers up to about 1.8e308, and the smallest above zero is about 5e-324. |
| `unterminated-string` | A string ends with `"` on the line where it starts. |
| `invalid-string` | The string has an unknown escape or a NUL character. |
| `late-import` | Imports go above every declaration. |
| `unknown-module` | No file in the package matches the import. `net::http` is `net/http.sg`, with the same capitals. A folder with a `main.sg` of its own is another package. |
| `unimported-module` | Import the module at the top of the file, then call it by its last name, such as `http#get()`. |
| `not-exported` | The module has no exported declaration of this kind with this name. |
| `wrong-export-kind` | The module exports a different kind of declaration. Use `#` for functions and `::` for types. Construct an imported enum case with `module::Type#Case`. |
| `needs-package` | In a single file, only modules of the standard library can be imported, such as `std::math`. For anything else, and for exports, make a folder with `main.sg` and pass that. |
| `missing-main` | A program needs `fn main()`. |
| `invalid-main` | `main` takes nothing or one `Array<String>`, and returns nothing, an Int, or a `Result<Nothing, String>` or `Result<Int, String>`. |
| `duplicate-name` | The name is already taken here. Choose another. |
| `unknown-variable` | No variable with this name is visible here. |
| `unknown-function` | This file has no function with this name. |
| `unknown-type` | No type has this name. |
| `private-type` | A type in an exported signature must itself be exported. |
| `too-large` | A struct, enum, result or option takes at most 4,096 bytes, and the variables of one function 65,536. A number takes 4 bytes and a text 16. Split it up, or pass large structs with `&`. |
| `empty-struct` | A struct needs at least one field. |
| `move-required` | A value with one owner needs an explicit transfer. Write `move x` to hand it over, or `move struct` or `move enum` for a type containing it. |
| `invalid-move` | Only an owned, noncopyable variable can move. To take a field or borrowed value, replace it. |
| `moved-value` | This variable has already given up its value. Assign a new one before using it again. |
| `recursive-struct` | A struct or enum cannot contain itself, even indirectly. Store nodes in an array and refer to children by index. |
| `struct-depth` | Structs, enums, results, options, arrays and maps can nest at most 32 levels deep. |
| `needs-allocator` | With `--no-alloc`, code cannot create text or own, grow or free an array or map. Reading text and borrowed collections is allowed. |
| `unknown-field` | This type has no field with that name. |
| `missing-field` | Give a value for every field when creating a struct. |
| `duplicate-field` | Give each field a value only once. |
| `unnamed-field` | Write each field name before its value, as in `Pixel(r: 12)`. |
| `type-mismatch` | The value has another type than this place needs. |
| `missing-case` | A match leaves out enum cases. Add the listed arms or handle the remaining cases with a final `else`. |
| `unhandled-result` | A Result can fail. Use `try`, `match`, return it, or store it. |
| `no-value` | The function returns nothing, so its result can't be used. |
| `return-value` | `return` needs a value exactly when the function declares a return type. |
| `missing-return` | The function declares a return type, but some path reaches its end without `return`. |
| `misplaced-expect` | `expect` works only inside a `test`. |
| `computed-expectation` | Write the expected value out, second. A value calculated by code can be wrong in the same way as the code it checks. |
| `missing-needs` | A function uses a service, such as `Input`, that it doesn't declare. Write `needs {Input}` after its result, or in a test, wrap the call in `provide {Input = "text"} { ... }`. |
| `unused-needs` | The function declares a service that neither it nor anything it calls uses. |
| `unknown-service` | No service has this name. There are `Input`, `FileRead`, `FileWrite` and `Programs`. |
| `provide-outside-test` | Only tests can use `provide`. |
| `useless-test` | The test or check can't fail. Compare something the code produces with the value it should be. |
| `missing-argument` | The call leaves out a parameter. Every parameter needs a value. |
| `too-many-arguments` | The call has more values than the function has parameters. |
| `unknown-argument` | The function has no parameter with this name. |
| `named-argument` | Several values for `print` go in order, without names. |
| `duplicate-argument` | The call gives one parameter two values. |
| `positional-after-named` | Arguments without a name come before named ones. |
| `argument-mode` | Use `&` to lend a value for reading. A borrowed parameter can pass straight to a reader. Always write `&mut` to allow changes. |
| `invalid-borrow` | Only parameters can have borrowed types. Pass a variable, field, array element or map entry at the call. With `&`, a value without a name works too. |
| `read-only` | A parameter borrowed with `&` cannot be changed or passed on with `&mut`. |
| `borrow-conflict` | A mutable borrow needs exclusive access during the call. Later arguments can read a reserved variable but cannot change it. |
