# Sugu

<a href="https://0rwx.com">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://0rwx.com/static/AI-W-dark.svg">
    <img alt="AI:W" src="https://0rwx.com/static/AI-W-light.svg" height="48">
  </picture>
</a>

Sugu is a statically typed, data-oriented language designed for agents to
read and write. Calls show which values they can change.
Run a file as a script, build a native executable or call its functions from Rust.
The compiler is in alpha (`0.1.0-alpha.1`).

## Try Sugu

With [Rust](https://rustup.rs/) 1.97 or newer, install the compiler and ask it
for the [short guide for agents](docs/for-agents.md).

```sh
cargo install --git https://github.com/mia-cx/sugu sugu
sugu guide
```

Save this as `scores.sg` and run `sugu scores.sg`. It prints `Total: 12`.

```sugu
fn main() {
    let scores = [2, 7, 3]
    print("Total: \(Array#sum(&scores))")
}
```

`Array#sum` borrows the list for reading. A call that changes it needs
`&mut scores`, and one that takes ownership needs `move scores`.

Look up built-in calls with `sugu interface Array` and library functions with
`sugu interface std`. The [alpha reference](docs/alpha.md) covers the language,
commands and limits. [sugu.sh](https://sugu.sh) runs Sugu in your browser.

## From a checkout

Use `cargo run --` in place of `sugu`. These commands run a
[script](examples/errors.sg) and test a [two-file package](examples/pixel).

```sh
printf 'warning: unused variable\n' | cargo run -- examples/errors.sg
cargo run -- test examples/pixel
cargo run -- run examples/pixel
```

On Linux x86-64 and macOS on Apple silicon, Sugu generates machine code in memory
when it can. It falls back to the interpreter. Use `--interpret` to choose it
explicitly. To build a standalone executable, install GCC or Clang (`cc` or
the program named by `CC`).

```sh
cargo run -- build examples/factorial.sg -o factorial
./factorial
```

A program can also run [without an operating system](examples/bare).

For the compiler's own tests, run `cargo test --workspace`.

## Embed Sugu

A [Rust app](docs/embedding.md) can load a script, give it functions and types,
and limit its work and memory. The [photo example](examples/photo) loads two
Sugu plugins that resize and dither a picture.

## Design and plans

[Project direction](DIRECTION.md) records the decisions behind Sugu. The
[build plan](docs/build-plan.md) tracks the path to applications, plugins
and a compiler written in Sugu.

The original proposals also cover ideas outside the alpha.

- [Language design](docs/language-design.md), [modules](docs/modules.md) and [parameter passing](docs/parameter-passing.md)
- [Agent authoring](docs/agent-authoring.md) and [behavior contracts](docs/behavior-contracts.md)
- [Memory regions](docs/memory-management.md), [interoperability](docs/interop.md) and [JavaScript](docs/javascript-backend.md)
- [Compiler plan](docs/compiler-plan.md), [bootstrap language](docs/bootstrap-language.md), [feasibility audit](docs/compiler-audit.md) and [lessons from Bend](docs/bend-lessons.md)

## Name

Sugu comes from Japanese すぐ, “immediately” or “straight”, and the classical
挿ぐ, “to affix one thing to another”. The name refers to a fast compiler,
straightforward code and plugins that attach to a host. Sugu was previously
called Chasm.
