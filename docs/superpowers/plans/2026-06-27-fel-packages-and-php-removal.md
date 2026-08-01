# FEL Native Packages (date/http) + PHP Removal Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port the `date` + `http` native packages to Rust (so `import "date"`/`import "http"` work), then delete ALL PHP — leaving a pure-Rust FEL with no functional loss.

**Architecture:** The package native functions (`date_now`, `date_format`, … `http_get`, `http_post`) become global Rust builtins in `fel-interp`; `date` is dependency-free (UTC epoch↔calendar + PHP `date()` format codes), `http` uses `ureq`. The importer learns to resolve bare-name imports to `packages/<name>/index.fel` and eval them (the `.fel` wrappers stay). Phase B deletes the PHP tree, `native.php` shims, and the PHP-era C runtime, and rewrites the README.

**Tech Stack:** Rust 1.96, `ureq` (HTTP+TLS). Builds on the completed interpreter + generators. fel-interp gains a network dep but stays LLVM-free.

**Reference to port:** `packages/date/native.php`, `packages/http/native.php`, `packages/{date,http}/index.fel`, `src/Package/PackageLoader.php`, `src/Loader/Importer.php`.

## Global Constraints

- `fel-interp` has no LLVM dep — `cargo test -p fel-interp` runs directly. Whole-workspace test/clippy need `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19` (fel-cli links fel-compiler).
- Native function names + signatures are a CONTRACT with the `.fel` wrappers (`packages/date/index.fel`, `packages/http/index.fel`) — these wrappers are KEPT and call: `date_now()`, `date_format(ts, fmt)`, `date_parse(s)`, `date_diff(a, b)`, `date_add(ts, seconds)`, `http_get(url)`, `http_post(url, body)`.
- `date` semantics (port `packages/date/native.php`): `date_now()` → current unix timestamp (i64 seconds). `date_format(ts, fmt)` → format `ts` using PHP `date()` codes — support at least `Y y m n d j H G i s` (4-digit year, 2-digit year, 02-month, month, 02-day, day, 02-hour-24, hour-24, 02-min, 02-sec). Use **UTC** (PHP uses local tz; this is a documented deviation — example 09 is time-varying and never golden-tested, so UTC is acceptable and functional). `date_parse(s)` → parse `Y-m-d H:i:s` or `Y-m-d` (UTC) → unix seconds, else `0` (PHP `strtotime(...) ?: 0`). `date_diff(a, b)` → `abs(b - a)`. `date_add(ts, seconds)` → `ts + seconds`.
- `http` semantics (port `packages/http/native.php`): `http_get(url)` → GET, return body as String, empty String on any error (PHP `ignore_errors` + `?? ''`). `http_post(url, body)` → POST with `Content-Type: application/json`, return body, empty String on error. 10s timeout.
- Package import: `import "<name>"` (NO slash) resolves `<packages_dir>/<name>/index.fel`, evals it in a fresh env, binds the program's final value (a hash) under `<name>`. `<packages_dir>` resolves from `FEL_PACKAGES` env, else `./packages` (cwd). Tests point it at the repo `packages/` via `CARGO_MANIFEST_DIR/../../packages`. Caches by name (like stdlib). Replaces the current "package import not supported" error.
- PHP REMOVAL keeps: `examples/`, `stdlib/`, `packages/*/index.fel` + `packages/*/felgo.toml`, `tree-sitter-fel/`, `editors/zed-fel/`, `crates/`, `docs/`, `fel.toml`/`fel.lock`/`felgo.lock`. DELETES: `src/`, `vendor/`, `composer.json`, `composer.lock`, `phpunit.xml`, `.phpunit.result.cache`, `bin/` (fel, fel-lsp, ast-dump.php), `tests/` (all PHP), `packages/*/native.php`.
- Do NOT `git add -A` (untracked `editors/zed-fel/grammars/` must not be staged) EXCEPT in the deletion task where `git rm` is used explicitly on named paths. Always `git status` before commit.

---

### Task A1: date builtins (dependency-free)

**Files:** Create `crates/fel-interp/src/date.rs`; modify `builtins.rs` (register date_*), `lib.rs` (`mod date;`).

**Interfaces produced:**
- `date::now() -> i64` (current unix seconds), `date::format(ts: i64, fmt: &str) -> String`, `date::parse(s: &str) -> i64`, `date::diff(a: i64, b: i64) -> i64`, `date::add(ts: i64, secs: i64) -> i64`.
- Builtins registered in `builtins::lookup`: `date_now`, `date_format`, `date_parse`, `date_diff`, `date_add` (each `fn(Vec<Value>) -> EvalResult` validating arity/types, returning `Value::Int`/`Value::Str`).

- [ ] **Step 1: Failing tests** (append to lib.rs tests)
```rust
#[test]
fn date_format_fixed_timestamp_utc() {
    use date::format;
    // 1735689600 = 2025-01-01 00:00:00 UTC
    assert_eq!(format(1735689600, "Y-m-d"), "2025-01-01");
    assert_eq!(format(1735689600, "Y-m-d H:i:s"), "2025-01-01 00:00:00");
    // 1735776123 = 2025-01-02 00:02:03 UTC
    assert_eq!(format(1735776123, "H:i:s"), "00:02:03");
    assert_eq!(format(1735776123, "Y-m-d"), "2025-01-02");
}

#[test]
fn date_add_diff_parse() {
    use date::{add, diff, parse};
    assert_eq!(add(1000, 86400), 87400);
    assert_eq!(diff(1000, 5000), 4000);
    assert_eq!(diff(5000, 1000), 4000);
    assert_eq!(parse("2025-01-01 00:00:00"), 1735689600);
    assert_eq!(parse("2025-01-01"), 1735689600);
    assert_eq!(parse("garbage"), 0);
}

#[test]
fn date_builtins_via_interpreter() {
    // date_format is a registered builtin
    assert_eq!(run_capture("display(date_format(1735689600, \"Y-m-d\"));"), "2025-01-01\n");
    assert_eq!(run_capture("display(date_add(1000, 1));"), "1001\n");
}
```

- [ ] **Step 2: Run — FAIL.** `cargo test -p fel-interp`
- [ ] **Step 3: Implement date.rs** — civil-from-days algorithm (Howard Hinnant): `ts.div_euclid(86400)` = days since epoch; convert days→(year,month,day); seconds-of-day via `ts.rem_euclid(86400)` → H/i/s. `format` walks the fmt string char-by-char emitting per PHP code (`Y`→4-digit, `y`→last 2, `m`→`{:02}` month, `n`→month, `d`→`{:02}` day, `j`→day, `H`→`{:02}` hour, `G`→hour, `i`→`{:02}` min, `s`→`{:02}` sec; any other char copied literally). `parse`: try `"%Y-%m-%d %H:%M:%S"` then `"%Y-%m-%d"` by manual split (no chrono) → days_from_civil → seconds; on failure return 0. `now()` = `std::time::SystemTime::now().duration_since(UNIX_EPOCH)`. Register the 5 builtins in builtins.rs with PHP-faithful arg checks (date_format wants (Int,Str); date_now 0 args; etc.).
- [ ] **Step 4: Run — PASS.** `cargo test -p fel-interp`
- [ ] **Step 5: Commit**
```bash
git add crates/fel-interp
git commit -m "feat(interp): dependency-free date builtins (now/format/parse/diff/add)"
```

---

### Task A2: http builtins (ureq)

**Files:** Modify `crates/fel-interp/Cargo.toml` (+ureq); create `crates/fel-interp/src/http.rs`; modify `builtins.rs` (register http_*), `lib.rs` (`mod http;`).

**Interfaces produced:**
- `http::get(url: &str) -> String`, `http::post(url: &str, body: &str) -> String` (empty String on any error; 10s timeout; POST content-type application/json).
- Builtins `http_get`, `http_post` in `builtins::lookup`.

- [ ] **Step 1: Add the dep + a build-only / ignored network test**

Add to `crates/fel-interp/Cargo.toml` `[dependencies]`: `ureq = "2"` (adjust to latest resolvable). Append to lib.rs tests:
```rust
#[test]
fn http_get_invalid_url_returns_empty() {
    // an unroutable/invalid URL must NOT panic; returns "" on error (PHP parity)
    assert_eq!(http::get("http://127.0.0.1:1/nope"), "");
}

#[test]
#[ignore] // network; run with `cargo test -- --ignored`
fn http_get_live_smoke() {
    let body = http::get("https://jsonplaceholder.typicode.com/todos/1");
    assert!(body.contains("userId"));
}
```

- [ ] **Step 2: Run — FAIL (http module missing).** `cargo test -p fel-interp http_get_invalid_url_returns_empty`
- [ ] **Step 3: Implement http.rs** using ureq: `get` → `ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).build().get(url).call()`; on `Ok(resp)` → `resp.into_string().unwrap_or_default()`; on `Err(_)` → `String::new()`. `post` → `.post(url).set("Content-Type","application/json").send_string(body)` similarly, empty on error. Register `http_get`/`http_post` builtins (arg checks: http_get(Str)→Str, http_post(Str,Str)→Str).
- [ ] **Step 4: Run — PASS (the non-ignored test).** `cargo test -p fel-interp http_get_invalid_url_returns_empty`
- [ ] **Step 5: Commit**
```bash
git add crates/fel-interp/Cargo.toml Cargo.lock crates/fel-interp
git commit -m "feat(interp): http builtins via ureq (get/post, empty on error)"
```

---

### Task A3: package importer (`import "<name>"`)

**Files:** Modify `crates/fel-interp/src/importer.rs` (package resolution), `eval.rs`/`lib.rs` (packages_dir on Interp; default + test ctor), and the importer call site.

**Interfaces produced:**
- `Interp` gains `packages_dir: PathBuf` (default from `FEL_PACKAGES` env else `./packages`); the Engine/test ctors accept it (extend `new_with_stdlib` → also take packages_dir, or add a sibling field with a default).
- `importer::load_module` for a bare name (no slash) resolves `<packages_dir>/<name>/index.fel`, parses, evals in a fresh env, returns the final value; caches by name; replaces the "package import not supported" error. Missing package → `Signal::Error("import: package not found: \"<name>\"")`.

- [ ] **Step 1: Failing tests** (append; use an Engine pointing packages_dir at the repo packages via CARGO_MANIFEST_DIR/../../packages, AND stdlib_dir at the repo stdlib)
```rust
#[test]
fn import_date_package_runs() {
    // date package: import "date"; date.add(1000, 1) == 1001 (deterministic)
    let out = run_capture_with_pkgs("import \"date\"\ndisplay(date.add(1000, 1));");
    assert_eq!(out, "1001\n");
    let out2 = run_capture_with_pkgs("import \"date\"\ndisplay(date.format(1735689600, \"Y-m-d\"));");
    assert_eq!(out2, "2025-01-01\n");
}

#[test]
fn import_unknown_package_errors() {
    let r = run_source_with_pkgs("import \"nonexistent_pkg\"\n");
    assert!(r.unwrap_err().contains("package not found"));
}
```
(Add `run_capture_with_pkgs` / `run_source_with_pkgs` test helpers that build an Engine with both stdlib_dir and packages_dir pointed at the repo, capturing stdout. Mirror the existing stdlib test helper.)

- [ ] **Step 2: Run — FAIL.** `cargo test -p fel-interp`
- [ ] **Step 3: Implement** — add `packages_dir` to Interp + ctors + run_source resolution (`FEL_PACKAGES` env else `./packages`). In importer: branch on `path.contains('/')`: slash → existing stdlib/relative path logic; no slash → package path `<packages_dir>/<path>/index.fel`. Parse+eval+cache+return; bind under `<name>` at the import site (the existing binding logic uses the last path component — for a bare name that's the name itself). Remove the "package import not supported" error.
- [ ] **Step 4: Run — PASS.** `cargo test -p fel-interp`. Then smoke 09 (needs date package + cwd at repo root so ./packages resolves):
  `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo run -q -p fel-cli -- run examples/09_packages.fel` → prints a "Current timestamp: …", "Today: …", formatted dates (time-varying — just confirm it runs without error and the date format looks like `YYYY-MM-DD`). Capture in commit notes.
- [ ] **Step 5: Commit**
```bash
git add crates/fel-interp
git commit -m "feat(interp): package imports (import \"date\"/\"http\") via packages/<name>/index.fel"
```

---

### Task B1: delete all PHP

**Files:** Delete (via `git rm`): `src/`, `vendor/`, `composer.json`, `composer.lock`, `phpunit.xml`, `.phpunit.result.cache`, `bin/`, `tests/`, `packages/date/native.php`, `packages/http/native.php`.

**Interfaces:** none (deletion). After this, the only execution paths are the Rust crates; `packages/*/index.fel` now rely solely on the Rust date_*/http_* builtins (Task A1/A2).

- [ ] **Step 1: Remove the PHP tree**
```bash
git rm -r src vendor tests bin
git rm composer.json composer.lock phpunit.xml .phpunit.result.cache
git rm packages/date/native.php packages/http/native.php
```
(`.phpunit.result.cache` may be gitignored/untracked — if `git rm` errors on it, `rm -f .phpunit.result.cache` instead.)

- [ ] **Step 2: Confirm nothing Rust references the deleted paths**
Run: `grep -rn "bin/fel\|vendor/\|composer" crates/ docs/ README.md 2>/dev/null | grep -v "docs/superpowers"`
Expected: no references in crate code (docs/specs may mention history — fine). Fix any stray references in crate code (there should be none).

- [ ] **Step 3: Verify the workspace still builds + all examples run (no PHP)**
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo build -p fel-runtime
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo run -q -p fel-cli -- run examples/13_structs.fel
```
Expected: all tests green; `13_structs` prints its output. The Rust crates do not depend on any deleted PHP. (Golden tests embed PHP output as committed strings — they do NOT shell out to PHP — so they still pass.)

- [ ] **Step 4: Commit**
```bash
git add -A
git commit -m "chore: remove PHP implementation — FEL is now pure Rust"
```
(Here `git add -A` is acceptable because the deletions are the intended change; FIRST run `git status` and confirm the staged set is exactly the PHP deletions + nothing under `editors/zed-fel/grammars/`. If `grammars/` shows as untracked, it stays untracked — `git add -A` stages untracked files, so instead stage explicitly: `git add -u && git rm` already staged the removals; verify with `git status` that no `grammars/` path is added. If in doubt, commit with `git commit -am` after `git rm` which only records tracked removals.)

---

### Task B2: rewrite README for the Rust toolchain

**Files:** Modify `README.md`.

- [ ] **Step 1: Rewrite README**
Replace the PHP-centric README with Rust content covering: what FEL is (pure-Rust now); build (`cargo build`, the `LLVM_SYS_191_PREFIX` requirement for the compiler/cli, install llvm@19); usage — `fel run <file>` (tree-walking interpreter, full language incl. generators), `fel compile <file>` (LLVM native, numeric subset), `fel lsp` (language server); the crate layout (`fel-token/lexer/ast/parser/runtime/compiler/lsp/interp/cli`); examples table (point at `examples/`, note 09 date is time-varying, 12 http needs network); stdlib + packages (`import "stdlib/<name>"`, `import "date"`/`"http"`); the Zed extension (`editors/zed-fel`, spawns `fel lsp`). Remove all `php`/composer/`bin/fel` references. Keep the language tour (it's language-level, not PHP-specific).

- [ ] **Step 2: Sanity check**
Run: `grep -in "php\|composer\|vendor" README.md` → expected: no install/usage references to PHP (a one-line "previously implemented in PHP" history note is fine if present).

- [ ] **Step 3: Commit**
```bash
git add README.md
git commit -m "docs: rewrite README for the pure-Rust FEL toolchain"
```

---

### Task B3: final verification — pure-Rust, all examples run, green

**Files:** none (verification + minimal fixups).

- [ ] **Step 1: Whole workspace green + clippy + fmt**
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo build -p fel-runtime
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo clippy --all-targets -- -D warnings
cargo fmt --all
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test
```
Expected: all green; zero clippy warnings. Fix minimally.

- [ ] **Step 2: Run every non-network example via `fel run` and confirm no errors**
```bash
for f in 01_hello 02_fibonacci 03_fizzbuzz 04_higher_order 05_strings 06_data 07_closures 08_math 09_packages 10_json 11_generators 13_structs 14_control_flow 15_generators_errors; do
  echo "== $f =="; LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo run -q -p fel-cli -- run examples/$f.fel >/dev/null 2>&1 && echo OK || echo FAIL
done
```
Expected: all `OK`. (12_http is network-dependent — run it separately and accept empty/timeout offline.) If any non-network example FAILs, fix the cause.

- [ ] **Step 3: Confirm no PHP remains**
Run: `find . -name '*.php' -not -path './target/*'` → expected: empty. `ls src bin vendor composer.json 2>/dev/null` → expected: not found.

- [ ] **Step 4: Commit any fixups**
```bash
git add -u crates
git commit -m "chore: clippy + fmt clean; verify pure-Rust FEL runs all examples"
```
(Only if Step 1 produced changes; otherwise skip.)

---

## Self-Review

**1. Spec coverage:** date builtins (dep-free, format codes, parse/diff/add/now) → A1; http builtins (ureq) → A2; package importer (`import "<name>"` → packages/<name>/index.fel, packages_dir resolution, unknown-package error) → A3; delete all PHP + native.php → B1; README rewrite → B2; final green + all examples run + no-PHP check → B3. Both phases (port, then remove) covered; removal is zero-loss because A1–A3 replace the only PHP-only functionality (date/http packages). ✓

**2. Placeholder scan:** date format-code handling and parse subset are fully specified (the supported codes + the two parse formats are enumerated); http error→empty is concrete; no TBD/TODO. The deletion task names exact paths. The B1 `git add -A` caveat is spelled out with the `git status` guard.

**3. Type consistency:** native fn names match the kept `.fel` wrappers exactly (date_now/date_format/date_parse/date_diff/date_add/http_get/http_post). `date::{now,format,parse,diff,add}` and `http::{get,post}` signatures consistent A1–A3. `packages_dir` on Interp introduced A3 and used by the importer. The importer's slash-vs-no-slash branch is consistent with the existing stdlib path logic.

**Documented deviations:** date uses UTC (PHP uses local tz) — acceptable since example 09 is time-varying / never golden-tested; `date_parse` supports a subset of PHP `strtotime` (the two ISO formats), returning 0 otherwise (matches PHP's `?: 0` fallback for unrecognized input). http body decoding uses `into_string` (UTF-8 lossy via ureq) — matches PHP returning the raw body.

## Follow-up (after this)
- The interpreter's generator-body error-swallowing (Important, tracked from the generator effort) — surface `throw` inside a generator body.
- Update the Zed extension to point at the installed `fel lsp` binary (editor-config, not code).
- Merge `rust-rewrite` to `master`.
