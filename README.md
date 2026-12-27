# FEL

FEL is a language for business rules. You write what is given, what has to be decided
and which rules decide it. `fel` checks every possible case for gaps and contradictions,
then compiles the rules to Rust, TypeScript and a page that people can read. It never
calls a model for this, so the same rules always give the same code.

FEL is a prototype and its syntax will change.

```text
feature close_window
  "What happens when the user closes the window of a database client."

given connections: none | open
given unsaved_changes: yes | no

decide action: quit | ask_first | show_start_screen

rule nothing_open
  when connections is none
  then quit
  because "The start screen is the last screen, so closing it quits."

rule unsaved
  when connections is open and unsaved_changes is yes
  then ask_first
  because "Edits must not disappear without a question."
```

Nothing here says what happens when a connection is open and everything is saved, so
`fel feature check` refuses the file:

```text
close_window.feature.fel:7: no rule decides `action`
  when connections is open, unsaved_changes is no
```

## Install

You need Rust.

```bash
cargo install --locked --git https://github.com/kemolife/FEL-language fel-cli
```

## Use

```bash
# Look for gaps, contradictions and broken `never`s
fel feature check examples/features/close_window.feature.fel

# Compile. The ending of the output file chooses Rust, TypeScript or a page to read
fel feature build examples/features/close_window.feature.fel -o close_window.rs
fel feature build examples/features/close_window.feature.fel -o close_window.md

# Show the cases that get another result, for a review
fel feature diff old.feature.fel new.feature.fel
```

[docs/features.md](docs/features.md) describes the whole language, and
[docs/vision.md](docs/vision.md) the problems that FEL should solve.
[uDB](https://github.com/kemolife/udb), a database client, is its first real user.

## Functions that rules cannot express

`fel spec` is an experiment for a single pure function, such as `slugify`. A Markdown
file describes the function and gives examples. A model writes the Rust code, and `fel`
accepts it only if it passes the checks. Building an unchanged spec does not call a
model.

```bash
fel spec check examples/specs/slugify.md
fel spec build examples/specs/slugify.md            # uses the local Claude CLI if the spec changed
fel spec build --locked examples/specs/slugify.md   # for CI: never calls a model
fel spec test examples/specs/slugify.md             # needs cargo, rustfmt and clippy
```

See the [format](docs/specs/format.md) and [how a build works](docs/specs/build.md).

## Crates

| Crate | Content |
|---|---|
| `fel-feature` | The rules language: parser, checks, diff and the compilers. No dependencies |
| `fel-spec` | Specs of single functions, and the checks for generated code |
| `fel-token`, `fel-lexer`, `fel-ast`, `fel-parser` | Parser for the expressions in specs |
| `fel-cli` | The `fel` command |

## Tests

```bash
cargo test --workspace
```

## The earlier scripting language

FEL started as a scripting language with an interpreter, an LLVM compiler, a language
server and a Zed extension. That code is in the tag
[`scripting-language`](https://github.com/kemolife/FEL-language/tree/scripting-language).
The parser for specs comes from it and still reads its whole syntax.
