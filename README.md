# FEL Language

**FEL** (Flexible Evaluated Language) — a small, dynamically-typed scripting language implemented entirely in Rust. It features Go-style structs/methods/interfaces, closures, generators, match expressions, and try/catch error handling, with a tree-walking interpreter for the full language and an LLVM-backed native compiler for numeric-heavy workloads.

## Build

**Interpreter and LSP only** (no extra dependencies):

```bash
cargo build -p fel-interp -p fel-lsp
```

**The `fel` binary without the native compiler** (no LLVM; `fel run` and `fel lsp` work, `fel compile` does not):

```bash
cargo build -p fel-cli --no-default-features
```

**Full build including the native compiler** requires LLVM 19 (via [inkwell](https://github.com/TheDan64/inkwell)):

```bash
# macOS (Homebrew)
brew install llvm@19
export LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19

cargo build
```

The `LLVM_SYS_191_PREFIX` variable must be set whenever you build `fel-compiler`, or `fel-cli` with its default features. You can add it to your shell profile or a `.env` file.

## CLI Usage

The `fel` binary (from `crates/fel-cli`) has these subcommands:

```bash
# Run a .fel file with the tree-walking interpreter (full language, incl. generators)
fel run examples/01_hello.fel

# Compile a .fel file to a native binary via LLVM (numeric subset — see compile_demo.fel)
fel compile examples/compile_demo.fel          # produces ./compile_demo
fel compile examples/compile_demo.fel -o out   # custom output name
fel compile --emit-llvm examples/compile_demo.fel  # print LLVM IR instead

# Start the language server (LSP over stdio, for editors)
fel lsp

# Validate a spec file (experimental, see docs/specs/format.md)
fel spec check examples/specs/slugify.md

# Check a Rust module against a spec (needs cargo, rustfmt and clippy)
fel spec test examples/specs/slugify.md --code slugify.rs

# Generate the module with the local Claude CLI, only if the spec changed
fel spec build examples/specs/slugify.md
fel spec build --locked examples/specs/slugify.md   # for CI: never calls a model

# Check rules for gaps and contradictions, compile them to Rust (prototype, see docs/features.md)
fel feature check examples/features/cancel_booking.feature.fel
fel feature build examples/features/cancel_booking.feature.fel -o cancel_booking.rs
```

## Crate Layout

| Crate | Role |
|---|---|
| `fel-token` | Token types |
| `fel-lexer` | Tokenizer |
| `fel-ast` | AST node definitions |
| `fel-parser` | Pratt parser — source text to AST |
| `fel-runtime` | C-compatible runtime library for native binaries (staticlib) |
| `fel-compiler` | AST to LLVM IR / native object via inkwell |
| `fel-interp` | Tree-walking interpreter |
| `fel-lsp` | Language server (diagnostics, hover, completion, go-to-definition, document symbols, signature help) |
| `fel-spec` | Spec-as-source: reads spec files, generates modules and checks them (experimental) |
| `fel-cli` | `fel` binary — wires up run / compile / lsp / spec |

## Language

### Basics

```fel
// Comments use //.  Statements end with ;.
// The last expression in a block is its return value.

let x = 42;
let s = "hello";
display(x);      // print a value

// Reassignment and compound assignment
x = x + 1;
x += 10;  // also -=, *=, /=, %=
```

### Functions and type hints

```fel
let add = fn(a, b) { a + b };

// Optional Go-style type hints — parsed, dynamic at runtime
fn (a: Int, b: Int): Int { a + b }
```

### Control flow

```fel
if (x > 0) { display("positive") } else { display("non-positive") }

while (x > 0) { x -= 1 }

for (i in range(1, 11)) {
  if (i % 2 == 0) { continue }
  display(i)
}

match (x) {
  1 => "one",
  2 => "two",
  _ => "other"
}
```

### Error handling

```fel
throw "something went wrong"

try {
  risky()
} catch (e) {
  display(e)
}
```

### Closures

```fel
let make_counter = fn() {
  let n = 0
  fn() { n += 1; n }
}
let counter = make_counter()
display(counter())   // 1
display(counter())   // 2
```

### Generators

A function that uses `yield` becomes a lazy generator. Drive it with `for-in`, `take`, or `to_array`.

```fel
let evens = fn() {
  let n = 0
  while (true) { yield n; n += 2 }
}
display(take(evens(), 5))   // [0, 2, 4, 6, 8]
```

### Arrays and hashes

```fel
let arr = [1, 2, 3]
display(arr[0])        // 1
display(push(arr, 4))  // [1, 2, 3, 4] — returns new array

let h = {"name": "Alice", "age": 30}
display(h["name"])     // Alice
display(h.age)         // 30  (dot shorthand)
// Hashes are immutable in place — build a new hash literal to "update"
```

### Structs, methods, interfaces

```fel
struct Point { x, y }

let p = Point{x: 3, y: 4}
display(p.x)   // 3

// Receiver method
fn (p Point) dist() { sqrt(p.x*p.x + p.y*p.y) }
display(p.dist())   // 5

// Interfaces (structural)
interface Shape { area }
display(implements(p, Shape))   // false — Point has no area method
```

### Standard library

```fel
import "stdlib/math"
display(math.sqrt(16))    // 4

import "stdlib/string"
display(string.repeat("ab", 3))   // "ababab"
```

Available stdlib modules: `math`, `string`, `array`, `json`, `io`, `types`.

### Packages

Native packages ship with the runtime (pure Rust, no Composer, no vendor directory):

```fel
import "date"
display(date.today())                          // "2024-01-15"
display(date.format(date.now(), "Y-m-d"))

import "http"
let body = http.get("https://api.example.com/data")
display(body)
```

### Built-in functions

| Function | Description |
|---|---|
| `display(x)` | Print value |
| `len(x)` | Length of string or array |
| `type(x)` | Type name as string |
| `to_int(x)` / `to_float(x)` / `to_str(x)` | Type conversion |
| `first(arr)` / `last(arr)` / `rest(arr)` | Array access |
| `push(arr, val)` | Append to array (returns new array) |
| `keys(hash)` / `values(hash)` | Hash keys/values as arrays |
| `split(str, sep)` / `join(arr, sep)` | String/array conversion |
| `trim(s)` / `upper(s)` / `lower(s)` | String ops |
| `contains(str, sub)` | Substring check |
| `range(end)` / `range(start, end)` / `range(start, end, step)` | Integer range (eager) |
| `lazy_range(...)` / `count_from(start, step?)` | Lazy generators (`count_from` is infinite) |
| `take(seq, n)` / `to_array(gen)` | Bound / materialise a generator |
| `map(arr, fn)` / `filter(arr, fn)` / `reduce(arr, fn, init)` | Higher-order array |
| `sort(arr)` / `sort_by(arr, fn)` / `reverse(arr)` | Sorting |
| `flatten(arr)` / `unique(arr)` | Array reshaping |
| `zip(a, b)` / `concat(a, b)` / `slice(arr, start, len?)` | Array combining |
| `every(arr, fn)` / `some(arr, fn)` / `find(arr, fn)` | Predicates |
| `sqrt(x)` / `pow(x, y)` / `abs(x)` | Math |
| `floor(x)` / `ceil(x)` / `round(x)` | Rounding |
| `min(a, b)` / `max(a, b)` / `log(x)` | Math |
| `sin(x)` / `cos(x)` / `tan(x)` | Trigonometry |
| `implements(val, iface)` | Structural interface check |

## Examples

Working scripts in `examples/`. Run any with `fel run examples/<name>.fel`.

| Script | Demonstrates |
|---|---|
| `01_hello.fel` | Variables, strings, arithmetic |
| `02_fibonacci.fel` | Recursion + iterative loop |
| `03_fizzbuzz.fel` | `for-in`, `range`, `if`/`else`, modulo |
| `04_higher_order.fel` | `map` / `filter` / `reduce` |
| `05_strings.fel` | String ops + `stdlib/string` |
| `06_data.fel` | Hashes, nested data, `sort_by`, `unique` |
| `07_closures.fel` | Closures, captured state |
| `08_math.fel` | `stdlib/math` |
| `09_packages.fel` | `date` package — output is time-varying |
| `10_json.fel` | `stdlib/json` decode/encode |
| `11_generators.fel` | Lazy generators, infinite sequences |
| `12_http.fel` | `http` package — requires network access |
| `13_structs.fel` | Go-style structs, receiver methods, interfaces |
| `14_control_flow.fel` | `break`/`continue`, `match`, compound assignment |
| `15_generators_errors.fel` | User `yield` generators, `try`/`catch`/`throw` |
| `compile_demo.fel` | Numeric subset that compiles to a native binary |

See `examples/README.md` for more detail.

## Native Compilation (LLVM)

`fel compile` produces a standalone native binary with no runtime dependency on `fel` itself. It uses a fully-boxed `FelVal*` value strategy via the `fel-runtime` staticlib.

```bash
fel compile examples/compile_demo.fel -o demo
./demo
```

The `--emit-llvm` flag prints LLVM IR to stdout instead of linking.

**What the native backend supports today:**

- Integer/float arithmetic, variables, reassignment
- `if`/`else`, `while`
- String literals, concatenation, `==`/`!=`
- Arrays of numbers, `display`
- Top-level user functions and recursion (factorial, fibonacci, etc.)

**Interpreter-only (not yet in the native backend):**

- Closures, higher-order functions, functions as values
- Most built-ins beyond `display`
- Index expressions on hashes, structs, generators, `match`, `try`/`catch`

For anything beyond the numeric subset, use `fel run`.

## Editor Support (Zed)

The Zed extension lives in `editors/zed-fel/`. It provides:

- **Syntax highlighting, outline, folding** — powered by the `tree-sitter-fel/` grammar.
- **Diagnostics, hover, completion (including member completion after `.`), signature help, document symbols, go-to-definition** — powered by the FEL language server (`fel lsp`), which speaks JSON-RPC LSP over stdio.

Install in Zed: open the command palette → **`zed: install dev extension`** → select `editors/zed-fel/`.

The extension spawns `fel lsp` automatically; make sure `fel` is on your `PATH`. See [`editors/zed-fel/README.md`](editors/zed-fel/README.md) for details.

> Note: definition resolution is single-file for now; cross-file `import` resolution is not yet wired.

## Project Structure

```
crates/
  fel-token/        Token types
  fel-lexer/        Tokenizer
  fel-ast/          AST node definitions
  fel-parser/       Pratt parser
  fel-runtime/      C-compatible runtime staticlib (for native binaries)
  fel-compiler/     AST → LLVM IR / native object (inkwell / LLVM 19)
  fel-interp/       Tree-walking interpreter
  fel-lsp/          Language server (JSON-RPC over stdio)
  fel-cli/          `fel` binary (run / compile / lsp)
stdlib/
  math.fel  string.fel  array.fel  json.fel  io.fel  types.fel
packages/
  date/             Native date package (pure Rust)
  http/             Native HTTP package (pure Rust)
examples/           Example .fel scripts (see above)
tree-sitter-fel/    FEL tree-sitter grammar
editors/zed-fel/    Zed extension
```
