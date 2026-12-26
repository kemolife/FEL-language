# FEL spec format, version 1

Status: draft for review, see [issue #4](https://github.com/kemolife/FEL-language/issues/4).

A spec is a Markdown file that describes one pure function. A model writes the
code, and `fel` compiles the examples and invariants into the tests that the code
must pass.

~~~markdown
# slugify

slugify(input: Str) -> Str

Turn a title into a URL slug. Keep ASCII letters and digits, lowercased.

## Examples

- slugify("Hello, World!") == "hello-world"

## Invariants

- for s: Str, slugify(slugify(s)) == slugify(s)
~~~

## Sections

| Part | Required | Content |
|---|---|---|
| `# name` | yes | The function name. It must match the signature. |
| Signature | yes | The first non-empty line after the title, on one line. |
| Prose | yes | Everything up to the first `##` heading. |
| `## Examples` | yes | At least one `- ` item, each on one line. |
| `## Invariants` | no | `- for name: Type, ..., expression` items, each on one line. |

The sections come in this order. Any other `##` heading is an error, so that a
misspelled heading cannot silently drop checks. Names are lowercase `snake_case`
and cannot be Rust keywords.

## Types

Arguments are borrowed and return values are always owned.

| Spec type | Rust argument | Rust return value |
|---|---|---|
| `Int` | `i64` | `i64` |
| `Float` | `f64` | `f64` |
| `Bool` | `bool` | `bool` |
| `Str` | `&str` | `String` |
| `List[Int]` | `&[i64]` | `Vec<i64>` |
| `List[Float]` | `&[f64]` | `Vec<f64>` |
| `List[Bool]` | `&[bool]` | `Vec<bool>` |
| `List[Str]` | `&[String]` | `Vec<String>` |

`fel` sets the signature, so the Rust compiler rejects a module that returns a
reference into its input. Lists cannot be nested.

## Expressions

Examples and invariants are FEL expressions that give a `Bool` and call the
function at least once. They may contain:

- literals, lists, and in invariants the names bound by `for`
- `+ - * / %`, `== != < <= > >=`, `&& ||`, `!`
- calls to the function itself, and `len` of a string or list

`len` of a string counts characters, as it does in FEL. An `Int` can be used where
a `Float` is expected. Arithmetic on `Int` that overflows, or a division by zero,
fails the check.

`==` and `!=` treat two floats as equal when they differ by at most `1e-9`, or by
at most `1e-9` times the larger magnitude. The same rule applies to floats inside
lists. `<`, `<=`, `>` and `>=` compare exactly.

## Invariants

An invariant binds one to three variables. `fel` checks it on a fixed set of edge
cases, then on 256 random inputs from a fixed seed, so the same module always gets
the same result. It shrinks a failing random input before reporting it.

| Type | Always checked | Random |
|---|---|---|
| `Int` | 0, 1, -1, 2 and both integer limits | mostly -100 to 100, sometimes any |
| `Float` | 0, 1, -1, 0.1, 1e-9, 1e15, -1e15 | up to 1e9 either way; never NaN or infinite |
| `Bool` | both values | both values |
| `Str` | empty, spaces, hyphens, non-ASCII, control characters, 200 characters | 0 to 20 characters |
| `List` | empty, one of each edge case, all of them together | 0 to 20 items |

Exclude inputs that the function does not accept with `||`, which stops at the
first true side. If no input reaches the function, the invariant fails.

~~~markdown
- for t: Int, p: Int, t < 0 || p < 1 || p > 50 || len(split_bill(t, p)) == p
~~~

## Cover every edge case

Give every edge case in the prose an example or an invariant. `fel` does not
understand prose, so `fel spec check` cannot tell you that one is missing, and
code that gets the case wrong will pass. `examples/specs/split_bill.md` has such a
gap on purpose.

## What a module may contain

`fel spec test` checks a module in this order: source rules, rustfmt, build,
clippy with warnings as errors, then the tests. Formatting is never a failure:
`fel spec build` writes formatted code, and `fel spec test` checks a formatted copy
and leaves your file as it is.

The source rules allow functions, constants, types, impls, a short list of `std`
modules, and a few macros such as `vec!`, `format!` and `matches!`. Everything else
is rejected, including `unsafe`, other crates, `include!`, `env!`, `macro_rules!`
and renaming `std`.

The rules are a guard against accidents. They are not a sandbox:

- A module can use as much memory as it likes until the time limit.
- `HashMap` is allowed, and its iteration order changes between runs.
- The rules read the source before the compiler does, so a gap in them is possible.

Do not run specs or modules from people you do not trust.

## Not in version 1

- More than one function in a spec, or specs that use each other
- I/O, dependencies, or shared state
- Nested lists, records, optional values, and errors as return values
- Targets other than Rust
