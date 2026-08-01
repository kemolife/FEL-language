# FEL Compiler (inkwell LLVM) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Compile the `compile_demo.fel` subset of FEL to a native executable via inkwell/LLVM, backed by a pure-Rust runtime (`fel-runtime`), driven by `fel compile <file>`.

**Architecture:** Three new workspace crates. `fel-runtime` is a faithful Rust port of `src/Compiler/Runtime/fel_runtime.c` (boxed `FelVal`, binop/unop dispatch, `fel_display`, mark-sweep GC), built as `staticlib`+`rlib`, exposing `#[no_mangle] extern "C"` symbols. `fel-compiler` ports `src/Compiler/CodeGen.php` to inkwell: it emits LLVM IR that calls those symbols, writes an object file via `TargetMachine`, and links it with the runtime staticlib using `cc`. `fel-cli` is a thin clap driver.

**Tech Stack:** Rust 1.96, Cargo workspace, `inkwell` (LLVM 19 first, fallback LLVM 18), `clap`, system linker (`cc`). The Phase 1 crates (`fel-token`/`lexer`/`ast`/`parser`) already exist and are green.

## Global Constraints

- Rust edition `2021`. All new crates join the existing workspace `[workspace] members`.
- `fel-runtime` has NO third-party deps; pure `std` + `core`/raw pointers. `crate-type = ["staticlib", "rlib"]`.
- `fel-runtime` ABI MUST match what codegen emits: function names and the operator integer codes below are a CONTRACT.
  - `fel_binop(op, left, right)` op codes: `+`=1, `-`=2, `*`=3, `/`=4, `%`=5, `==`=6, `!=`=7, `<`=8, `>`=9, `<=`=10, `>=`=11, `&&`=12, `||`=13.
  - `fel_unop(op, val)` op codes: `!`=0, `-`(neg)=1.
  - Value tags: `NULL`=0, `INT`=1, `FLOAT`=2, `BOOL`=3, `STRING`=4, `ARRAY`=5, `HASH`=6, `FUNCTION`=7.
  - Float payload is the f64 bit pattern stored in the i64 payload (`f64::to_bits`).
  - User functions compile to symbols named `fel_fn_<name>`; the program entry the wrapper calls is `fel_main` (returns i32); the linked binary's entry is `main`.
- Supported subset = `examples/compile_demo.fel` ONLY (int/float arithmetic, `let`/reassign, `if`/`else`, `while`, string literals + concat + `==`/`!=`, arrays of values, top-level functions + recursion, `display`). Any other AST node → a `CompileError` with message starting `not supported in native backend yet`.
- LLVM: target installed `llvm@19` at `/opt/homebrew/opt/llvm@19` via inkwell's llvm19 feature and `LLVM_SYS_191_PREFIX`. If the chosen inkwell version cannot resolve an llvm19 feature, fall back to `brew install llvm@18` + inkwell llvm18 feature + `LLVM_SYS_181_PREFIX`. The exact `(inkwell version, feature, env var)` triple is LOCKED by Task 2 and recorded in the plan ledger; later tasks use whatever Task 2 locked.
- Do NOT modify PHP under `src/`, `bin/`, `tests/`, nor any `examples/*.fel`. The C runtime `src/Compiler/Runtime/fel_runtime.c` stays as the read-only reference (it is NOT relocated or deleted in this plan).
- Golden native test compares to this exact expected stdout for `compile_demo.fel`:
  ```
  10
  4
  21
  2
  1
  12.56
  15
  1
  ```

---

### Task 1: `fel-runtime` — Rust port of the C runtime

**Files:**
- Create: `crates/fel-runtime/Cargo.toml`
- Create: `crates/fel-runtime/src/lib.rs`
- Modify: `Cargo.toml` (add `crates/fel-runtime` to workspace members)

**Interfaces:**
- Consumes: nothing (leaf crate).
- Produces these `#[no_mangle] pub extern "C"` symbols (signatures are the ABI contract for codegen):
  - `fel_val_int(v: i64) -> *mut FelVal`
  - `fel_val_float(v: f64) -> *mut FelVal`
  - `fel_val_bool(v: i8) -> *mut FelVal`
  - `fel_val_null() -> *mut FelVal`
  - `fel_str_new(data: *const u8, len: i64) -> *mut FelVal`
  - `fel_arr_new(capacity: i64) -> *mut FelArr`
  - `fel_arr_push(arr: *mut FelArr, val: *mut FelVal)`
  - `fel_binop(op: i8, left: *mut FelVal, right: *mut FelVal) -> *mut FelVal`
  - `fel_unop(op: i8, val: *mut FelVal) -> *mut FelVal`
  - `fel_is_truthy(val: *mut FelVal) -> i8`
  - `fel_display(val: *mut FelVal)`
  - `fel_gc_init()`, `fel_gc_shutdown()`, `fel_gc_collect()`
  - `fel_gc_push_root(slot: *mut *mut FelVal)`, `fel_gc_pop_roots(n: i32)`
- Also produces (for codegen array literal): note `fel_arr_new` returns `*mut FelArr`, but codegen stores it as an opaque `FelVal*`-typed value; the array is wrapped into a FelVal by... NOTE: in the PHP backend `fel_arr_new` returns the FelArr pointer directly and `compileArray` returns it as the value. Keep that behavior: `fel_arr_new` returns `*mut FelArr`; arrays are not wrapped in a FelVal in this subset (display of an array is not exercised by compile_demo). Faithful to the C/PHP reference.

- [ ] **Step 1: Add the crate to the workspace and write the failing test**

Add `"crates/fel-runtime",` to the `members` array in the root `Cargo.toml`.

`crates/fel-runtime/Cargo.toml`:

```toml
[package]
name = "fel-runtime"
edition.workspace = true
version.workspace = true

[lib]
crate-type = ["staticlib", "rlib"]

[dependencies]
```

`crates/fel-runtime/src/lib.rs` (tests first; they will fail to compile):

```rust
#![allow(clippy::missing_safety_doc)]

// ... implementation added in later steps ...

#[cfg(test)]
mod tests {
    use super::*;

    // Helpers reach into the runtime via its raw pointers; single-threaded.
    unsafe fn as_int(v: *mut FelVal) -> i64 {
        assert_eq!((*v).tag, TAG_INT);
        (*v).payload
    }
    unsafe fn as_bool(v: *mut FelVal) -> bool {
        assert_eq!((*v).tag, TAG_BOOL);
        (*v).payload != 0
    }
    unsafe fn as_float(v: *mut FelVal) -> f64 {
        assert_eq!((*v).tag, TAG_FLOAT);
        f64::from_bits((*v).payload as u64)
    }

    #[test]
    fn int_arithmetic_and_compare() {
        unsafe {
            fel_gc_init();
            assert_eq!(as_int(fel_binop(1, fel_val_int(7), fel_val_int(3))), 10);
            assert_eq!(as_int(fel_binop(2, fel_val_int(7), fel_val_int(3))), 4);
            assert_eq!(as_int(fel_binop(3, fel_val_int(7), fel_val_int(3))), 21);
            assert_eq!(as_int(fel_binop(4, fel_val_int(7), fel_val_int(3))), 2);
            assert_eq!(as_int(fel_binop(5, fel_val_int(7), fel_val_int(3))), 1);
            assert!(as_bool(fel_binop(10, fel_val_int(3), fel_val_int(5)))); // 3 <= 5
            fel_gc_shutdown();
        }
    }

    #[test]
    fn float_arithmetic() {
        unsafe {
            fel_gc_init();
            let r = fel_binop(3, fel_val_float(3.14), fel_val_float(2.0)); // 6.28
            assert!((as_float(r) - 6.28).abs() < 1e-9);
            fel_gc_shutdown();
        }
    }

    #[test]
    fn string_concat_and_eq() {
        unsafe {
            fel_gc_init();
            let a = fel_str_new(b"foo".as_ptr(), 3);
            let b = fel_str_new(b"bar".as_ptr(), 3);
            let cat = fel_binop(1, a, b);
            assert_eq!((*cat).tag, TAG_STRING);
            let s = &*((*cat).payload as *const FelStr);
            let bytes = std::slice::from_raw_parts(s.data as *const u8, s.len as usize);
            assert_eq!(bytes, b"foobar");
            let same = fel_str_new(b"foo".as_ptr(), 3);
            assert!(as_bool(fel_binop(6, a, same))); // ==
            assert!(as_bool(fel_binop(7, a, b)));    // !=
            fel_gc_shutdown();
        }
    }

    #[test]
    fn truthiness() {
        unsafe {
            fel_gc_init();
            assert_eq!(fel_is_truthy(fel_val_null()), 0);
            assert_eq!(fel_is_truthy(fel_val_bool(0)), 0);
            assert_eq!(fel_is_truthy(fel_val_bool(1)), 1);
            assert_eq!(fel_is_truthy(fel_val_int(0)), 1); // ints are truthy
            fel_gc_shutdown();
        }
    }

    #[test]
    fn gc_collects_unrooted_keeps_rooted() {
        unsafe {
            fel_gc_init();
            // root one value; allocate many unrooted; collect; rooted survives.
            let mut slot: *mut FelVal = fel_val_int(99);
            fel_gc_push_root(&mut slot as *mut *mut FelVal);
            for _ in 0..1000 {
                let _ = fel_val_int(1);
            }
            fel_gc_collect();
            assert_eq!(as_int(slot), 99);
            fel_gc_pop_roots(1);
            fel_gc_shutdown();
        }
    }
}
```

- [ ] **Step 2: Run the test to confirm it fails to compile**

Run: `cargo test -p fel-runtime`
Expected: FAIL — `FelVal`, `TAG_INT`, runtime fns are undefined.

- [ ] **Step 3: Implement the runtime**

Replace the `// ... implementation added in later steps ...` placeholder in `crates/fel-runtime/src/lib.rs` with:

```rust
use std::os::raw::c_void;
use std::ptr;

pub const TAG_NULL: u8 = 0;
pub const TAG_INT: u8 = 1;
pub const TAG_FLOAT: u8 = 2;
pub const TAG_BOOL: u8 = 3;
pub const TAG_STRING: u8 = 4;
pub const TAG_ARRAY: u8 = 5;
pub const TAG_HASH: u8 = 6;
pub const TAG_FUNCTION: u8 = 7;

#[repr(C)]
pub struct FelVal {
    pub tag: u8,
    pub gc_marked: u8,
    pub payload: i64,
    pub gc_next: *mut FelVal,
}

#[repr(C)]
pub struct FelStr {
    pub len: i64,
    pub data: *mut u8,
}

#[repr(C)]
pub struct FelArr {
    pub len: i64,
    pub cap: i64,
    pub data: *mut *mut FelVal,
}

// ── GC state (single-threaded; the compiled program is single-threaded) ──
const GC_THRESHOLD: usize = 512;
const ROOT_MAX: usize = 4096;

static mut GC_HEAP: *mut FelVal = ptr::null_mut();
static mut ROOT_STACK: [*mut *mut FelVal; ROOT_MAX] = [ptr::null_mut(); ROOT_MAX];
static mut ROOT_SP: usize = 0;
static mut ALLOC_COUNT: usize = 0;

unsafe fn gc_new_val() -> *mut FelVal {
    if ALLOC_COUNT >= GC_THRESHOLD {
        fel_gc_collect();
    }
    let v = Box::into_raw(Box::new(FelVal {
        tag: TAG_NULL,
        gc_marked: 0,
        payload: 0,
        gc_next: GC_HEAP,
    }));
    GC_HEAP = v;
    ALLOC_COUNT += 1;
    v
}

unsafe fn gc_mark(v: *mut FelVal) {
    if v.is_null() || (*v).gc_marked != 0 {
        return;
    }
    (*v).gc_marked = 1;
    if (*v).tag == TAG_ARRAY {
        let arr = (*v).payload as *mut FelArr;
        if !arr.is_null() {
            for i in 0..(*arr).len {
                gc_mark(*(*arr).data.offset(i as isize));
            }
        }
    }
}

unsafe fn gc_sweep() {
    let mut cursor: *mut *mut FelVal = ptr::addr_of_mut!(GC_HEAP);
    while !(*cursor).is_null() {
        let v = *cursor;
        if (*v).gc_marked == 0 {
            *cursor = (*v).gc_next; // unlink
            match (*v).tag {
                TAG_STRING => {
                    let s = (*v).payload as *mut FelStr;
                    if !s.is_null() {
                        drop(Box::from_raw((*s).data)); // frees the byte buffer? see note
                        // data was allocated as a Vec<u8> leaked; reconstruct to free:
                    }
                }
                _ => {}
            }
            // free the FelVal itself
            drop(Box::from_raw(v));
        } else {
            (*v).gc_marked = 0;
            cursor = ptr::addr_of_mut!((*v).gc_next);
        }
    }
}

// NOTE on string/array freeing: allocate their buffers with a scheme that can be
// freed deterministically. We store FelStr/FelArr and their buffers as raw
// allocations and free them in sweep. See fel_str_new / fel_arr_new below for the
// matching free logic; the simplified drop above is replaced by free_payload().

unsafe fn free_payload(v: *mut FelVal) {
    match (*v).tag {
        TAG_STRING => {
            let s = (*v).payload as *mut FelStr;
            if !s.is_null() {
                let sref = &mut *s;
                if !sref.data.is_null() {
                    // data: Vec<u8> of capacity len+1 leaked via into_raw_parts
                    drop(Vec::from_raw_parts(sref.data, (sref.len as usize) + 1, (sref.len as usize) + 1));
                }
                drop(Box::from_raw(s));
            }
        }
        TAG_ARRAY => {
            let arr = (*v).payload as *mut FelArr;
            if !arr.is_null() {
                let aref = &mut *arr;
                if !aref.data.is_null() {
                    drop(Vec::from_raw_parts(aref.data, 0, aref.cap as usize));
                }
                drop(Box::from_raw(arr));
            }
        }
        _ => {}
    }
}

// ── Constructors ──
#[no_mangle]
pub extern "C" fn fel_val_int(v: i64) -> *mut FelVal {
    unsafe {
        let val = gc_new_val();
        (*val).tag = TAG_INT;
        (*val).payload = v;
        val
    }
}

#[no_mangle]
pub extern "C" fn fel_val_float(v: f64) -> *mut FelVal {
    unsafe {
        let val = gc_new_val();
        (*val).tag = TAG_FLOAT;
        (*val).payload = v.to_bits() as i64;
        val
    }
}

#[no_mangle]
pub extern "C" fn fel_val_bool(v: i8) -> *mut FelVal {
    unsafe {
        let val = gc_new_val();
        (*val).tag = TAG_BOOL;
        (*val).payload = if v != 0 { 1 } else { 0 };
        val
    }
}

#[no_mangle]
pub extern "C" fn fel_val_null() -> *mut FelVal {
    unsafe {
        let val = gc_new_val();
        (*val).tag = TAG_NULL;
        (*val).payload = 0;
        val
    }
}

// ── String ──
#[no_mangle]
pub unsafe extern "C" fn fel_str_new(data: *const u8, len: i64) -> *mut FelVal {
    let n = len as usize;
    let mut buf = Vec::<u8>::with_capacity(n + 1);
    if !data.is_null() && n > 0 {
        buf.extend_from_slice(std::slice::from_raw_parts(data, n));
    }
    buf.push(0); // NUL terminator
    // leak the buffer; freed in free_payload
    let data_ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    let s = Box::into_raw(Box::new(FelStr { len, data: data_ptr }));
    let val = gc_new_val();
    (*val).tag = TAG_STRING;
    (*val).payload = s as i64;
    val
}

// ── Array ──
#[no_mangle]
pub extern "C" fn fel_arr_new(capacity: i64) -> *mut FelArr {
    let cap = if capacity > 0 { capacity } else { 4 } as usize;
    let mut data = Vec::<*mut FelVal>::with_capacity(cap);
    let data_ptr = data.as_mut_ptr();
    std::mem::forget(data);
    Box::into_raw(Box::new(FelArr {
        len: 0,
        cap: cap as i64,
        data: data_ptr,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn fel_arr_push(arr: *mut FelArr, val: *mut FelVal) {
    let a = &mut *arr;
    if a.len >= a.cap {
        let old_cap = a.cap as usize;
        let new_cap = old_cap * 2;
        let mut v = Vec::from_raw_parts(a.data, a.len as usize, old_cap);
        v.reserve(new_cap - old_cap);
        let data_ptr = v.as_mut_ptr();
        std::mem::forget(v);
        a.data = data_ptr;
        a.cap = new_cap as i64;
    }
    *a.data.offset(a.len as isize) = val;
    a.len += 1;
}

// ── Operations ──
unsafe fn to_float(v: *mut FelVal) -> f64 {
    match (*v).tag {
        TAG_INT => (*v).payload as f64,
        TAG_FLOAT => f64::from_bits((*v).payload as u64),
        _ => 0.0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn fel_binop(op: i8, left: *mut FelVal, right: *mut FelVal) -> *mut FelVal {
    if (*left).tag == TAG_STRING && (*right).tag == TAG_STRING {
        let ls = &*((*left).payload as *const FelStr);
        let rs = &*((*right).payload as *const FelStr);
        let lb = std::slice::from_raw_parts(ls.data, ls.len as usize);
        let rb = std::slice::from_raw_parts(rs.data, rs.len as usize);
        match op {
            1 => {
                let mut cat = Vec::with_capacity(lb.len() + rb.len());
                cat.extend_from_slice(lb);
                cat.extend_from_slice(rb);
                return fel_str_new(cat.as_ptr(), cat.len() as i64);
            }
            6 => return fel_val_bool((lb == rb) as i8),
            7 => return fel_val_bool((lb != rb) as i8),
            _ => return fel_val_null(),
        }
    }
    if (*left).tag == TAG_INT && (*right).tag == TAG_INT {
        let l = (*left).payload;
        let r = (*right).payload;
        return match op {
            1 => fel_val_int(l + r),
            2 => fel_val_int(l - r),
            3 => fel_val_int(l * r),
            4 => if r != 0 { fel_val_int(l / r) } else { fel_val_null() },
            5 => if r != 0 { fel_val_int(l % r) } else { fel_val_null() },
            6 => fel_val_bool((l == r) as i8),
            7 => fel_val_bool((l != r) as i8),
            8 => fel_val_bool((l < r) as i8),
            9 => fel_val_bool((l > r) as i8),
            10 => fel_val_bool((l <= r) as i8),
            11 => fel_val_bool((l >= r) as i8),
            12 => fel_val_bool((fel_is_truthy(left) != 0 && fel_is_truthy(right) != 0) as i8),
            13 => fel_val_bool((fel_is_truthy(left) != 0 || fel_is_truthy(right) != 0) as i8),
            _ => fel_val_null(),
        };
    }
    if matches!((*left).tag, TAG_INT | TAG_FLOAT) || matches!((*right).tag, TAG_INT | TAG_FLOAT) {
        let l = to_float(left);
        let r = to_float(right);
        return match op {
            1 => fel_val_float(l + r),
            2 => fel_val_float(l - r),
            3 => fel_val_float(l * r),
            4 => fel_val_float(if r != 0.0 { l / r } else { 0.0 }),
            5 => fel_val_float(l % r),
            6 => fel_val_bool((l == r) as i8),
            7 => fel_val_bool((l != r) as i8),
            8 => fel_val_bool((l < r) as i8),
            9 => fel_val_bool((l > r) as i8),
            10 => fel_val_bool((l <= r) as i8),
            11 => fel_val_bool((l >= r) as i8),
            12 => fel_val_bool((fel_is_truthy(left) != 0 && fel_is_truthy(right) != 0) as i8),
            13 => fel_val_bool((fel_is_truthy(left) != 0 || fel_is_truthy(right) != 0) as i8),
            _ => fel_val_null(),
        };
    }
    fel_val_null()
}

#[no_mangle]
pub unsafe extern "C" fn fel_unop(op: i8, val: *mut FelVal) -> *mut FelVal {
    if op == 1 {
        if (*val).tag == TAG_INT {
            return fel_val_int(-(*val).payload);
        }
        if (*val).tag == TAG_FLOAT {
            return fel_val_float(-to_float(val));
        }
    }
    if op == 0 {
        return fel_val_bool((fel_is_truthy(val) == 0) as i8);
    }
    fel_val_null()
}

#[no_mangle]
pub unsafe extern "C" fn fel_is_truthy(val: *mut FelVal) -> i8 {
    if val.is_null() || (*val).tag == TAG_NULL {
        return 0;
    }
    if (*val).tag == TAG_BOOL {
        return ((*val).payload != 0) as i8;
    }
    1
}

// ── Display ──
#[no_mangle]
pub unsafe extern "C" fn fel_display(val: *mut FelVal) {
    if val.is_null() {
        println!("null");
        return;
    }
    match (*val).tag {
        TAG_NULL => println!("null"),
        TAG_INT => println!("{}", (*val).payload),
        TAG_FLOAT => println!("{}", fmt_g(f64::from_bits((*val).payload as u64))),
        TAG_BOOL => println!("{}", if (*val).payload != 0 { "true" } else { "false" }),
        TAG_STRING => {
            let s = &*((*val).payload as *const FelStr);
            let bytes = std::slice::from_raw_parts(s.data, s.len as usize);
            println!("{}", String::from_utf8_lossy(bytes));
        }
        TAG_ARRAY => println!("[array]"),
        _ => println!("[object]"),
    }
}

/// Mimic C printf %g for the values this subset produces (trims trailing zeros,
/// integral floats print without a decimal point — e.g. 4.0 -> "4", 12.56 -> "12.56").
fn fmt_g(d: f64) -> String {
    if d == d.trunc() && d.is_finite() && d.abs() < 1e15 {
        format!("{}", d as i64)
    } else {
        let s = format!("{}", d);
        s
    }
}

// ── Memory passthroughs (kept for ABI parity; codegen does not call them in this subset) ──
#[no_mangle]
pub extern "C" fn fel_alloc(size: i64) -> *mut c_void {
    let mut v = Vec::<u8>::with_capacity(size as usize);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn fel_free(_ptr: *mut c_void) {
    // best-effort no-op: matched frees happen in GC sweep for tracked values
}

// ── GC ──
#[no_mangle]
pub extern "C" fn fel_gc_init() {
    unsafe {
        GC_HEAP = ptr::null_mut();
        ROOT_SP = 0;
        ALLOC_COUNT = 0;
    }
}

#[no_mangle]
pub extern "C" fn fel_gc_shutdown() {
    unsafe {
        ROOT_SP = 0;
        fel_gc_collect();
    }
}

#[no_mangle]
pub extern "C" fn fel_gc_collect() {
    unsafe {
        for i in 0..ROOT_SP {
            let slot = ROOT_STACK[i];
            if !slot.is_null() && !(*slot).is_null() {
                gc_mark(*slot);
            }
        }
        // sweep with payload freeing
        let mut cursor: *mut *mut FelVal = ptr::addr_of_mut!(GC_HEAP);
        while !(*cursor).is_null() {
            let v = *cursor;
            if (*v).gc_marked == 0 {
                *cursor = (*v).gc_next;
                free_payload(v);
                drop(Box::from_raw(v));
            } else {
                (*v).gc_marked = 0;
                cursor = ptr::addr_of_mut!((*v).gc_next);
            }
        }
        ALLOC_COUNT = 0;
    }
}

#[no_mangle]
pub extern "C" fn fel_gc_push_root(slot: *mut *mut FelVal) {
    unsafe {
        if ROOT_SP >= ROOT_MAX {
            eprintln!("fel: GC root stack overflow — call depth too deep");
            return;
        }
        ROOT_STACK[ROOT_SP] = slot;
        ROOT_SP += 1;
    }
}

#[no_mangle]
pub extern "C" fn fel_gc_pop_roots(n: i32) {
    unsafe {
        if (n as usize) > ROOT_SP {
            ROOT_SP = 0;
        } else {
            ROOT_SP -= n as usize;
        }
    }
}
```

Then DELETE the now-unused `gc_sweep` function and the obsolete `// NOTE on string/array freeing` block (the working sweep lives inline in `fel_gc_collect`, with `free_payload`). The earlier `gc_sweep`/`drop(Box::from_raw((*s).data))` draft is superseded — remove it so only `free_payload` + the inline sweep remain.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p fel-runtime`
Expected: PASS (5 tests). If `static_mut_refs` lints fire as hard errors on the toolchain, add `#![allow(static_mut_refs)]` at the crate top (single-threaded runtime; this is intentional).

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml crates/fel-runtime
git commit -m "feat(runtime): pure-Rust port of fel_runtime.c (values, ops, display, GC)"
```

---

### Task 2: Toolchain spike — lock inkwell + LLVM, prove object-emit + link

**Files:**
- Create: `crates/fel-compiler/Cargo.toml`
- Create: `crates/fel-compiler/src/lib.rs`
- Create: `crates/fel-compiler/build.rs`
- Create: `crates/fel-compiler/tests/spike.rs`
- Modify: `Cargo.toml` (add `crates/fel-compiler` to members)

**Interfaces:**
- Consumes: `fel-runtime` (its built staticlib).
- Produces: a working inkwell setup and the function `emit_object(module_ir_builder, path)` proven end-to-end by linking a trivial program that calls `fel_gc_init`/`fel_val_int`/`fel_display`/`fel_gc_shutdown` and prints `42`. Records the locked `(inkwell version, feature, LLVM_SYS_*_PREFIX)` in the ledger.

> This task is a SPIKE: its job is to remove the LLVM/inkwell environment risk before any real codegen is written. It is allowed to iterate on versions/features against `cargo build` until it links and runs.

- [ ] **Step 1: Resolve the inkwell + LLVM combination**

Try, in order, until `cargo build -p fel-compiler` succeeds:

1. `inkwell = { version = "0.6", features = ["llvm19-1"] }` with env `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19`.
2. If 0.6/llvm19 does not resolve, `brew install llvm@18` then `inkwell = { version = "0.5", features = ["llvm18-0"] }` with `LLVM_SYS_181_PREFIX=/opt/homebrew/opt/llvm@18`.

`crates/fel-compiler/Cargo.toml` (fill in the resolved inkwell line):

```toml
[package]
name = "fel-compiler"
edition.workspace = true
version.workspace = true

[dependencies]
fel-ast = { path = "../fel-ast" }
fel-parser = { path = "../fel-parser" }
inkwell = { version = "0.6", features = ["llvm19-1"] }   # adjust per resolution above

[dev-dependencies]
fel-runtime = { path = "../fel-runtime" }
```

Record the chosen prefix so cargo always sees it. `crates/fel-compiler/build.rs`:

```rust
// Surfaces a clear error if the LLVM prefix env var is unset, and re-exports it.
fn main() {
    // The llvm-sys crate reads LLVM_SYS_<ver>_PREFIX itself; here we only emit a
    // helpful message if neither known prefix is present.
    let has = std::env::var("LLVM_SYS_191_PREFIX").is_ok()
        || std::env::var("LLVM_SYS_181_PREFIX").is_ok();
    if !has {
        println!(
            "cargo:warning=Set LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 (or LLVM_SYS_181_PREFIX=/opt/homebrew/opt/llvm@18) to build fel-compiler."
        );
    }
}
```

Document the working invocation in the ledger, e.g.
`LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo build -p fel-compiler`.

- [ ] **Step 2: Write the spike that emits an object and links it**

`crates/fel-compiler/src/lib.rs`:

```rust
use inkwell::context::Context;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine,
};
use inkwell::OptimizationLevel;
use std::path::Path;

/// Build a trivial module: `main` calls fel_gc_init, fel_display(fel_val_int(42)),
/// fel_gc_shutdown, returns 0. Used only by the spike test.
pub fn build_spike_object(obj_path: &Path) -> Result<(), String> {
    let context = Context::create();
    let module = context.create_module("spike");
    let builder = context.create_builder();

    let i32_t = context.i32_type();
    let i64_t = context.i64_type();
    let void_t = context.void_type();
    let ptr_t = context.ptr_type(inkwell::AddressSpace::default());

    // declarations
    let f_init = module.add_function("fel_gc_init", void_t.fn_type(&[], false), None);
    let f_shutdown = module.add_function("fel_gc_shutdown", void_t.fn_type(&[], false), None);
    let f_val_int = module.add_function("fel_val_int", ptr_t.fn_type(&[i64_t.into()], false), None);
    let f_display = module.add_function("fel_display", void_t.fn_type(&[ptr_t.into()], false), None);

    let main_fn = module.add_function("main", i32_t.fn_type(&[], false), None);
    let entry = context.append_basic_block(main_fn, "entry");
    builder.position_at_end(entry);

    builder.build_call(f_init, &[], "").map_err(|e| e.to_string())?;
    let v = builder
        .build_call(f_val_int, &[i64_t.const_int(42, false).into()], "v")
        .map_err(|e| e.to_string())?
        .try_as_basic_value()
        .left()
        .ok_or("fel_val_int returned void")?;
    builder.build_call(f_display, &[v.into()], "").map_err(|e| e.to_string())?;
    builder.build_call(f_shutdown, &[], "").map_err(|e| e.to_string())?;
    builder
        .build_return(Some(&i32_t.const_int(0, false)))
        .map_err(|e| e.to_string())?;

    write_object(&module, obj_path)
}

/// Write any module to an object file for the host target.
pub fn write_object(module: &inkwell::module::Module, obj_path: &Path) -> Result<(), String> {
    Target::initialize_native(&InitializationConfig::default()).map_err(|e| e)?;
    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let tm = target
        .create_target_machine(
            &triple,
            &TargetMachine::get_host_cpu_name().to_string(),
            &TargetMachine::get_host_cpu_features().to_string(),
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or("failed to create target machine")?;
    tm.write_to_file(module, FileType::Object, obj_path)
        .map_err(|e| e.to_string())
}
```

`crates/fel-compiler/tests/spike.rs`:

```rust
use std::path::PathBuf;
use std::process::Command;

fn tool_present(name: &str) -> bool {
    Command::new(name).arg("--version").output().is_ok()
}

#[test]
fn spike_links_and_runs_printing_42() {
    if !tool_present("cc") {
        eprintln!("skipping: no cc linker");
        return;
    }
    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let obj = out_dir.join("spike.o");
    fel_compiler::build_spike_object(&obj).expect("emit object");

    // Locate the fel-runtime staticlib built by cargo for this profile.
    // It lives under target/<profile>/libfel_runtime.a (deps dir on some setups).
    let runtime = find_runtime_staticlib().expect("libfel_runtime.a built");

    let bin = out_dir.join("spike_bin");
    let status = Command::new("cc")
        .arg(&obj)
        .arg(&runtime)
        .arg("-o")
        .arg(&bin)
        .status()
        .expect("link");
    assert!(status.success(), "link failed");

    let output = Command::new(&bin).output().expect("run");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "42\n");
}

/// Search the cargo target dir for libfel_runtime.a.
fn find_runtime_staticlib() -> Option<PathBuf> {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")); // .../target/<profile>/tmp/<crate>
    // Walk up to the profile dir and look for libfel_runtime.a there and in deps/.
    let mut dir = tmp.as_path();
    for _ in 0..4 {
        if let Some(p) = dir.parent() {
            dir = p;
            for cand in [dir.join("libfel_runtime.a"), dir.join("deps").join("libfel_runtime.a")] {
                if cand.exists() {
                    return Some(cand);
                }
            }
        }
    }
    None
}
```

- [ ] **Step 3: Build the runtime staticlib, then run the spike**

Run (using the locked prefix from Step 1):
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo build -p fel-runtime
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test spike
```
Expected: the spike test links `spike.o` + `libfel_runtime.a` and the produced binary prints `42`. If `find_runtime_staticlib` cannot locate the archive, adjust the search (the archive is under the cargo target profile dir); do NOT weaken the assertion.

- [ ] **Step 4: Record the locked toolchain in the ledger and commit**

Append the working `(inkwell version, feature, LLVM_SYS_*_PREFIX)` to `.superpowers/sdd/progress.md`.

```bash
git add Cargo.toml crates/fel-compiler
git commit -m "feat(compiler): inkwell toolchain spike — emit object + link runtime, prints 42"
```

---

### Task 3: Codegen skeleton — context, runtime decls, literals, display, main wrapper

**Files:**
- Create: `crates/fel-compiler/src/runtime_decls.rs`
- Create: `crates/fel-compiler/src/symbols.rs`
- Create: `crates/fel-compiler/src/codegen.rs`
- Create: `crates/fel-compiler/src/error.rs`
- Modify: `crates/fel-compiler/src/lib.rs` (wire modules + a `compile_source` entry)
- Modify: `crates/fel-compiler/tests/spike.rs` is left as-is; new tests in `crates/fel-compiler/tests/codegen_ir.rs`

**Interfaces:**
- Consumes: `fel_parser::parse`, `fel_ast::{Program, Stmt, Expr, Block}`, `write_object` from Task 2.
- Produces:
  - `error.rs`: `pub struct CompileError { pub message: String, pub line: u32 }` + `Display`.
  - `symbols.rs`: `pub struct SymbolTable<'ctx>` with `new()`, `push()`, `pop()`, `define(&str, PointerValue<'ctx>)`, `resolve(&str) -> Option<PointerValue<'ctx>>`.
  - `codegen.rs`: `pub struct Codegen<'ctx>` holding `&'ctx Context`, `Module<'ctx>`, `Builder<'ctx>`, a `SymbolTable`, runtime decls, label/root counters; method `compile(program: &Program) -> Result<(), CompileError>` building `fel_main` + `main` wrapper. For THIS task it supports only: integer/float/bool/string literals, `display(...)` calls, and expression statements. Any other node → `CompileError("not supported in native backend yet: <kind>")`.
  - `lib.rs`: `pub fn compile_source(src: &str, module_name: &str) -> Result<String, CompileError>` returning the module IR text (`module.print_to_string()`), for IR tests; and `pub fn compile_to_object(src: &str, obj: &Path) -> Result<(), CompileError>`.

- [ ] **Step 1: Write the failing IR tests**

`crates/fel-compiler/tests/codegen_ir.rs`:

```rust
use fel_compiler::compile_source;

fn ir(src: &str) -> String {
    compile_source(src, "test").expect("compiles")
}

#[test]
fn emits_main_and_fel_main_and_gc() {
    let ir = ir("display(1);");
    assert!(ir.contains("define i32 @main()"), "missing main:\n{ir}");
    assert!(ir.contains("@fel_main"), "missing fel_main:\n{ir}");
    assert!(ir.contains("call") && ir.contains("fel_gc_init"), "missing gc init:\n{ir}");
    assert!(ir.contains("fel_gc_shutdown"), "missing gc shutdown:\n{ir}");
}

#[test]
fn integer_literal_calls_val_int_and_display() {
    let ir = ir("display(7);");
    assert!(ir.contains("fel_val_int"), "no fel_val_int:\n{ir}");
    assert!(ir.contains("fel_display"), "no fel_display:\n{ir}");
}

#[test]
fn float_and_bool_and_string_literals() {
    assert!(ir("display(3.14);").contains("fel_val_float"));
    assert!(ir("display(true);").contains("fel_val_bool"));
    assert!(ir("display(\"hi\");").contains("fel_str_new"));
}

#[test]
fn unsupported_node_errors() {
    let err = compile_source("{\"k\": 1}", "test").unwrap_err();
    assert!(err.message.starts_with("not supported in native backend yet"), "{}", err.message);
}
```

- [ ] **Step 2: Run to confirm failure**

Run: `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test codegen_ir`
Expected: FAIL — `compile_source` not implemented.

- [ ] **Step 3: Implement error.rs and symbols.rs**

`crates/fel-compiler/src/error.rs`:

```rust
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub message: String,
    pub line: u32,
}

impl CompileError {
    pub fn new(message: impl Into<String>, line: u32) -> Self {
        CompileError { message: message.into(), line }
    }
    pub fn unsupported(kind: &str, line: u32) -> Self {
        CompileError::new(format!("not supported in native backend yet: {kind}"), line)
    }
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (line {})", self.message, self.line)
    }
}

impl std::error::Error for CompileError {}
```

`crates/fel-compiler/src/symbols.rs`:

```rust
use inkwell::values::PointerValue;

pub struct SymbolTable<'ctx> {
    scopes: Vec<Vec<(String, PointerValue<'ctx>)>>,
}

impl<'ctx> SymbolTable<'ctx> {
    pub fn new() -> Self {
        SymbolTable { scopes: vec![Vec::new()] }
    }
    pub fn push(&mut self) {
        self.scopes.push(Vec::new());
    }
    pub fn pop(&mut self) {
        self.scopes.pop();
    }
    pub fn define(&mut self, name: &str, val: PointerValue<'ctx>) {
        let top = self.scopes.last_mut().unwrap();
        top.push((name.to_string(), val));
    }
    pub fn resolve(&self, name: &str) -> Option<PointerValue<'ctx>> {
        for scope in self.scopes.iter().rev() {
            for (n, v) in scope.iter().rev() {
                if n == name {
                    return Some(*v);
                }
            }
        }
        None
    }
}

impl<'ctx> Default for SymbolTable<'ctx> {
    fn default() -> Self {
        Self::new()
    }
}
```

- [ ] **Step 4: Implement runtime_decls.rs**

`crates/fel-compiler/src/runtime_decls.rs`:

```rust
use inkwell::context::Context;
use inkwell::module::Module;
use inkwell::values::FunctionValue;

/// Handles to every runtime function the codegen calls.
pub struct RuntimeDecls<'ctx> {
    pub val_int: FunctionValue<'ctx>,
    pub val_float: FunctionValue<'ctx>,
    pub val_bool: FunctionValue<'ctx>,
    pub val_null: FunctionValue<'ctx>,
    pub str_new: FunctionValue<'ctx>,
    pub arr_new: FunctionValue<'ctx>,
    pub arr_push: FunctionValue<'ctx>,
    pub binop: FunctionValue<'ctx>,
    pub unop: FunctionValue<'ctx>,
    pub is_truthy: FunctionValue<'ctx>,
    pub display: FunctionValue<'ctx>,
    pub gc_init: FunctionValue<'ctx>,
    pub gc_shutdown: FunctionValue<'ctx>,
    pub gc_push_root: FunctionValue<'ctx>,
    pub gc_pop_roots: FunctionValue<'ctx>,
}

impl<'ctx> RuntimeDecls<'ctx> {
    pub fn declare(context: &'ctx Context, module: &Module<'ctx>) -> Self {
        let i8_t = context.i8_type();
        let i32_t = context.i32_type();
        let i64_t = context.i64_type();
        let f64_t = context.f64_type();
        let void_t = context.void_type();
        let ptr_t = context.ptr_type(inkwell::AddressSpace::default());

        let f = |name: &str, ty: inkwell::types::FunctionType<'ctx>| module.add_function(name, ty, None);

        RuntimeDecls {
            val_int: f("fel_val_int", ptr_t.fn_type(&[i64_t.into()], false)),
            val_float: f("fel_val_float", ptr_t.fn_type(&[f64_t.into()], false)),
            val_bool: f("fel_val_bool", ptr_t.fn_type(&[i8_t.into()], false)),
            val_null: f("fel_val_null", ptr_t.fn_type(&[], false)),
            str_new: f("fel_str_new", ptr_t.fn_type(&[ptr_t.into(), i64_t.into()], false)),
            arr_new: f("fel_arr_new", ptr_t.fn_type(&[i64_t.into()], false)),
            arr_push: f("fel_arr_push", void_t.fn_type(&[ptr_t.into(), ptr_t.into()], false)),
            binop: f("fel_binop", ptr_t.fn_type(&[i8_t.into(), ptr_t.into(), ptr_t.into()], false)),
            unop: f("fel_unop", ptr_t.fn_type(&[i8_t.into(), ptr_t.into()], false)),
            is_truthy: f("fel_is_truthy", i8_t.fn_type(&[ptr_t.into()], false)),
            display: f("fel_display", void_t.fn_type(&[ptr_t.into()], false)),
            gc_init: f("fel_gc_init", void_t.fn_type(&[], false)),
            gc_shutdown: f("fel_gc_shutdown", void_t.fn_type(&[], false)),
            gc_push_root: f("fel_gc_push_root", void_t.fn_type(&[ptr_t.into()], false)),
            gc_pop_roots: f("fel_gc_pop_roots", void_t.fn_type(&[i32_t.into()], false)),
        }
    }
}
```

- [ ] **Step 5: Implement codegen.rs (skeleton: literals + display + main wrapper)**

`crates/fel-compiler/src/codegen.rs`:

```rust
use crate::error::CompileError;
use crate::runtime_decls::RuntimeDecls;
use crate::symbols::SymbolTable;
use fel_ast::{Block, Expr, Program, Stmt};
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::Module;
use inkwell::values::{BasicValueEnum, FunctionValue, PointerValue};

pub struct Codegen<'ctx> {
    context: &'ctx Context,
    module: Module<'ctx>,
    builder: Builder<'ctx>,
    rt: RuntimeDecls<'ctx>,
    symbols: SymbolTable<'ctx>,
    fel_main: FunctionValue<'ctx>,
    label: u64,
    in_user_fn: bool,
}

impl<'ctx> Codegen<'ctx> {
    pub fn new(context: &'ctx Context, module_name: &str) -> Self {
        let module = context.create_module(module_name);
        let builder = context.create_builder();
        let rt = RuntimeDecls::declare(context, &module);
        let i32_t = context.i32_type();
        let fel_main = module.add_function("fel_main", i32_t.fn_type(&[], false), None);
        Codegen {
            context,
            module,
            builder,
            rt,
            symbols: SymbolTable::new(),
            fel_main,
            label: 0,
            in_user_fn: false,
        }
    }

    pub fn module_ir(&self) -> String {
        self.module.print_to_string().to_string()
    }

    pub fn module(&self) -> &Module<'ctx> {
        &self.module
    }

    fn ptr_t(&self) -> inkwell::types::PointerType<'ctx> {
        self.context.ptr_type(inkwell::AddressSpace::default())
    }

    pub fn compile(&mut self, program: &Program) -> Result<(), CompileError> {
        // fel_main body
        let entry = self.context.append_basic_block(self.fel_main, "entry");
        self.builder.position_at_end(entry);

        for stmt in &program.stmts {
            self.compile_stmt(stmt)?;
        }

        let zero = self.context.i32_type().const_int(0, false);
        self.builder.build_return(Some(&zero)).map_err(|e| self.err(e))?;

        self.add_main_wrapper()?;
        Ok(())
    }

    fn add_main_wrapper(&mut self) -> Result<(), CompileError> {
        let i32_t = self.context.i32_type();
        let main_fn = self.module.add_function("main", i32_t.fn_type(&[], false), None);
        let entry = self.context.append_basic_block(main_fn, "entry");
        self.builder.position_at_end(entry);
        self.call_void(self.rt.gc_init, &[])?;
        let exit = self
            .builder
            .build_call(self.fel_main, &[], "exit")
            .map_err(|e| self.err(e))?
            .try_as_basic_value()
            .left()
            .ok_or_else(|| CompileError::new("fel_main returned void", 0))?;
        self.call_void(self.rt.gc_shutdown, &[])?;
        self.builder
            .build_return(Some(&exit.into_int_value()))
            .map_err(|e| self.err(e))?;
        Ok(())
    }

    fn compile_stmt(&mut self, stmt: &Stmt) -> Result<(), CompileError> {
        match stmt {
            Stmt::Expr { expr, .. } => {
                self.compile_expr(expr)?;
                Ok(())
            }
            other => Err(CompileError::unsupported(stmt_kind(other), stmt_line(other))),
        }
    }

    /// Returns the FelVal* SSA value for an expression (None-producing nodes return null).
    fn compile_expr(&mut self, expr: &Expr) -> Result<BasicValueEnum<'ctx>, CompileError> {
        match expr {
            Expr::Int(v, _) => self.call_ptr(self.rt.val_int, &[self.context.i64_type().const_int(*v as u64, true).into()]),
            Expr::Float(v, _) => self.call_ptr(self.rt.val_float, &[self.context.f64_type().const_float(*v).into()]),
            Expr::Bool(b, _) => self.call_ptr(self.rt.val_bool, &[self.context.i8_type().const_int(*b as u64, false).into()]),
            Expr::Str(s, _) => self.compile_string(s),
            Expr::Call { func, args, span } => self.compile_call(func, args, span.line),
            other => Err(CompileError::unsupported(expr_kind(other), expr_line(other))),
        }
    }

    fn compile_string(&mut self, s: &str) -> Result<BasicValueEnum<'ctx>, CompileError> {
        let gv = self
            .builder
            .build_global_string_ptr(s, &format!("str_{}", self.next_label()))
            .map_err(|e| self.err(e))?;
        let len = self.context.i64_type().const_int(s.len() as u64, false);
        self.call_ptr(self.rt.str_new, &[gv.as_pointer_value().into(), len.into()])
    }

    fn compile_call(
        &mut self,
        func: &Expr,
        args: &[Expr],
        line: u32,
    ) -> Result<BasicValueEnum<'ctx>, CompileError> {
        // display(x) special case
        if let Expr::Ident(name, _) = func {
            if name == "display" {
                for a in args {
                    let v = self.compile_expr(a)?;
                    self.call_void(self.rt.display, &[v.into()])?;
                }
                return self.call_ptr(self.rt.val_null, &[]);
            }
        }
        Err(CompileError::unsupported("call to non-display function", line))
    }

    // ── helpers ──
    fn next_label(&mut self) -> u64 {
        let l = self.label;
        self.label += 1;
        l
    }

    fn call_ptr(
        &self,
        f: FunctionValue<'ctx>,
        args: &[inkwell::values::BasicMetadataValueEnum<'ctx>],
    ) -> Result<BasicValueEnum<'ctx>, CompileError> {
        self.builder
            .build_call(f, args, "c")
            .map_err(|e| self.err(e))?
            .try_as_basic_value()
            .left()
            .ok_or_else(|| CompileError::new("expected a value from runtime call", 0))
    }

    fn call_void(
        &self,
        f: FunctionValue<'ctx>,
        args: &[inkwell::values::BasicMetadataValueEnum<'ctx>],
    ) -> Result<(), CompileError> {
        self.builder.build_call(f, args, "").map_err(|e| self.err(e))?;
        Ok(())
    }

    fn err(&self, e: inkwell::builder::BuilderError) -> CompileError {
        CompileError::new(format!("llvm builder error: {e}"), 0)
    }

    // referenced by later tasks
    #[allow(dead_code)]
    fn alloca(&mut self, name: &str) -> Result<PointerValue<'ctx>, CompileError> {
        self.builder.build_alloca(self.ptr_t(), name).map_err(|e| self.err(e))
    }
}

fn stmt_kind(s: &Stmt) -> &'static str {
    match s {
        Stmt::Let { .. } => "let",
        Stmt::Assign { .. } => "assign",
        Stmt::Return { .. } => "return",
        Stmt::Break { .. } => "break",
        Stmt::Continue { .. } => "continue",
        Stmt::Throw { .. } => "throw",
        Stmt::Import { .. } => "import",
        Stmt::StructDef { .. } => "struct",
        Stmt::InterfaceDef { .. } => "interface",
        Stmt::MethodDef { .. } => "method",
        Stmt::Expr { .. } => "expr",
    }
}

fn stmt_line(s: &Stmt) -> u32 {
    match s {
        Stmt::Let { span, .. }
        | Stmt::Assign { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::Break { span }
        | Stmt::Continue { span }
        | Stmt::Throw { span, .. }
        | Stmt::Import { span, .. }
        | Stmt::StructDef { span, .. }
        | Stmt::InterfaceDef { span, .. }
        | Stmt::MethodDef { span, .. }
        | Stmt::Expr { span, .. } => span.line,
    }
}

fn expr_kind(e: &Expr) -> &'static str {
    match e {
        Expr::Ident(..) => "identifier",
        Expr::Int(..) => "int",
        Expr::Float(..) => "float",
        Expr::Str(..) => "string",
        Expr::Bool(..) => "bool",
        Expr::Null(..) => "null",
        Expr::Prefix { .. } => "prefix",
        Expr::Infix { .. } => "infix",
        Expr::If { .. } => "if",
        Expr::While { .. } => "while",
        Expr::ForIn { .. } => "for-in",
        Expr::Func { .. } => "function",
        Expr::Call { .. } => "call",
        Expr::Array { .. } => "array",
        Expr::Hash { .. } => "hash",
        Expr::Index { .. } => "index",
        Expr::StructLit { .. } => "struct literal",
        Expr::Match { .. } => "match",
        Expr::Yield { .. } => "yield",
        Expr::Try { .. } => "try",
    }
}

fn expr_line(e: &Expr) -> u32 {
    use Expr::*;
    match e {
        Ident(_, s) | Int(_, s) | Float(_, s) | Str(_, s) | Bool(_, s) | Null(s) => s.line,
        Prefix { span, .. }
        | Infix { span, .. }
        | If { span, .. }
        | While { span, .. }
        | ForIn { span, .. }
        | Func { span, .. }
        | Call { span, .. }
        | Array { span, .. }
        | Hash { span, .. }
        | Index { span, .. }
        | StructLit { span, .. }
        | Match { span, .. }
        | Yield { span, .. }
        | Try { span, .. } => span.line,
    }
}

// `Block` is used by later tasks; keep the import alive.
#[allow(dead_code)]
fn _block_marker(_: &Block) {}
```

- [ ] **Step 6: Wire lib.rs**

Replace `crates/fel-compiler/src/lib.rs`'s top with module wiring (keep the spike functions):

```rust
mod codegen;
mod error;
mod runtime_decls;
mod symbols;

pub use error::CompileError;

use fel_parser::parse;
use std::path::Path;

pub fn compile_source(src: &str, module_name: &str) -> Result<String, CompileError> {
    let (program, errors) = parse(src);
    if let Some(e) = errors.first() {
        return Err(CompileError::new(format!("parse error: {}", e.message), e.line));
    }
    let context = inkwell::context::Context::create();
    let mut cg = codegen::Codegen::new(&context, module_name);
    cg.compile(&program)?;
    Ok(cg.module_ir())
}

pub fn compile_to_object(src: &str, obj: &Path) -> Result<(), CompileError> {
    let (program, errors) = parse(src);
    if let Some(e) = errors.first() {
        return Err(CompileError::new(format!("parse error: {}", e.message), e.line));
    }
    let context = inkwell::context::Context::create();
    let mut cg = codegen::Codegen::new(&context, "fel_module");
    cg.compile(&program)?;
    write_object(cg.module(), obj).map_err(|e| CompileError::new(e, 0))
}

// ... keep build_spike_object and write_object from Task 2 below ...
```

(Keep the `use inkwell::...` imports and `build_spike_object` / `write_object` functions from Task 2 intact in this file.)

- [ ] **Step 7: Run the IR tests**

Run: `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test codegen_ir`
Expected: PASS (4 tests). Adjust inkwell API calls only if the locked version differs (e.g. `build_global_string_ptr` name); keep behavior identical.

- [ ] **Step 8: Commit**

```bash
git add crates/fel-compiler
git commit -m "feat(compiler): codegen skeleton — literals, display, gc-wrapped main"
```

---

### Task 4: Variables, blocks, infix/prefix, top-level GC roots

**Files:**
- Modify: `crates/fel-compiler/src/codegen.rs`
- Modify: `crates/fel-compiler/tests/codegen_ir.rs`

**Interfaces:**
- Consumes: the `Codegen` from Task 3, `RuntimeDecls`, `SymbolTable`.
- Produces: support for `Stmt::Let`, `Stmt::Assign`, `Expr::Ident`, `Expr::Infix`, `Expr::Prefix`, and block scoping with balanced GC root push/pop. `compile_stmt` now keeps a `root_count` for top-level scope; infix uses transient spill-roots around the right operand (port of `spillRoot`/`popRoots`).

- [ ] **Step 1: Add failing tests**

Append to `crates/fel-compiler/tests/codegen_ir.rs`:

```rust
#[test]
fn let_allocates_stores_and_roots() {
    let ir = ir("let x = 1; display(x);");
    assert!(ir.contains("alloca"), "no alloca:\n{ir}");
    assert!(ir.contains("store"), "no store:\n{ir}");
    assert!(ir.contains("fel_gc_push_root"), "no root push:\n{ir}");
    assert!(ir.contains("load"), "no load for identifier:\n{ir}");
}

#[test]
fn infix_emits_binop_and_transient_root() {
    let ir = ir("display(1 + 2);");
    assert!(ir.contains("fel_binop"), "no binop:\n{ir}");
    // transient spill root around RHS eval
    assert!(ir.contains("fel_gc_push_root"), "no transient root:\n{ir}");
    assert!(ir.contains("fel_gc_pop_roots"), "no root pop:\n{ir}");
}

#[test]
fn prefix_emits_unop() {
    assert!(ir("display(-5);").contains("fel_unop"));
}

#[test]
fn reassignment_stores_into_existing_slot() {
    // two stores into the same variable, only one alloca for it
    let ir = ir("let x = 1; x = 2; display(x);");
    let allocas = ir.matches("alloca").count();
    let stores = ir.matches("store").count();
    assert!(stores >= 2, "expected >=2 stores, ir:\n{ir}");
    assert!(allocas >= 1, "expected an alloca, ir:\n{ir}");
}
```

- [ ] **Step 2: Run to confirm failure**

Run: `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test codegen_ir`
Expected: FAIL — let/infix/prefix unsupported.

- [ ] **Step 3: Implement the new nodes in codegen.rs**

Add a `root_count: u32` field to `Codegen` (init `0` in `new`). Extend `compile_stmt` and `compile_expr`:

In `compile_stmt`, replace the `match` with:

```rust
fn compile_stmt(&mut self, stmt: &Stmt) -> Result<(), CompileError> {
    match stmt {
        Stmt::Expr { expr, .. } => {
            self.compile_expr(expr)?;
            Ok(())
        }
        Stmt::Let { name, value, .. } => self.compile_let(name, value.as_ref()),
        Stmt::Assign { name, value, .. } => self.compile_assign(name, value),
        other => Err(CompileError::unsupported(stmt_kind(other), stmt_line(other))),
    }
}
```

Add methods (port of `compileLetStatement`/`compileAssignStatement`, transient roots from `spillRoot`/`popRoots`):

```rust
fn compile_let(&mut self, name: &str, value: Option<&Expr>) -> Result<(), CompileError> {
    let val = match value {
        Some(e) => self.compile_expr(e)?,
        None => self.call_ptr(self.rt.val_null, &[])?,
    };
    let slot = self.builder
        .build_alloca(self.ptr_t(), &format!("var_{}_{}", name, self.next_label()))
        .map_err(|e| self.err(e))?;
    self.builder.build_store(slot, val).map_err(|e| self.err(e))?;
    self.symbols.define(name, slot);
    if !self.in_user_fn {
        self.call_void(self.rt.gc_push_root, &[slot.into()])?;
        self.root_count += 1;
    }
    Ok(())
}

fn compile_assign(&mut self, name: &str, value: &Expr) -> Result<(), CompileError> {
    let val = self.compile_expr(value)?;
    match self.symbols.resolve(name) {
        Some(slot) => {
            self.builder.build_store(slot, val).map_err(|e| self.err(e))?;
        }
        None => {
            // auto-declare (PHP behavior): alloca + store + root at top level
            let slot = self.builder
                .build_alloca(self.ptr_t(), &format!("{}_{}", name, self.next_label()))
                .map_err(|e| self.err(e))?;
            self.builder.build_store(slot, val).map_err(|e| self.err(e))?;
            self.symbols.define(name, slot);
            if !self.in_user_fn {
                self.call_void(self.rt.gc_push_root, &[slot.into()])?;
                self.root_count += 1;
            }
        }
    }
    Ok(())
}
```

Extend `compile_expr` to add `Ident`, `Infix`, `Prefix` arms (place before the `other =>` arm):

```rust
Expr::Ident(name, span) => {
    match self.symbols.resolve(name) {
        Some(slot) => self
            .builder
            .build_load(self.ptr_t(), slot, "ld")
            .map_err(|e| self.err(e)),
        None => Err(CompileError::unsupported("unknown identifier (builtins not in native backend)", span.line)),
    }
}
Expr::Prefix { op, right, .. } => {
    let r = self.compile_expr(right)?;
    let code = if op == "-" { 1 } else { 0 };
    let opv = self.context.i8_type().const_int(code, false);
    self.call_ptr(self.rt.unop, &[opv.into(), r.into()])
}
Expr::Infix { op, left, right, span } => {
    let l = self.compile_expr(left)?;
    // spill-root the left operand across RHS evaluation
    let slot = self.builder
        .build_alloca(self.ptr_t(), &format!("troot_{}", self.next_label()))
        .map_err(|e| self.err(e))?;
    self.builder.build_store(slot, l).map_err(|e| self.err(e))?;
    self.call_void(self.rt.gc_push_root, &[slot.into()])?;
    let r = self.compile_expr(right)?;
    let code = op_code(op).ok_or_else(|| CompileError::unsupported(&format!("operator {op}"), span.line))?;
    let opv = self.context.i8_type().const_int(code, false);
    let res = self.call_ptr(self.rt.binop, &[opv.into(), l.into(), r.into()])?;
    self.pop_roots(1)?;
    Ok(res)
}
```

Add helpers + the op-code map:

```rust
fn pop_roots(&self, n: u32) -> Result<(), CompileError> {
    if n == 0 {
        return Ok(());
    }
    let c = self.context.i32_type().const_int(n as u64, false);
    self.call_void(self.rt.gc_pop_roots, &[c.into()])
}
```

```rust
fn op_code(op: &str) -> Option<u64> {
    Some(match op {
        "+" => 1, "-" => 2, "*" => 3, "/" => 4, "%" => 5,
        "==" => 6, "!=" => 7, "<" => 8, ">" => 9, "<=" => 10, ">=" => 11,
        "&&" => 12, "||" => 13,
        _ => return None,
    })
}
```

Note on `BasicValueEnum` → call args: a `BasicValueEnum` becomes a `BasicMetadataValueEnum` via `.into()`. Where `l.into()` / `r.into()` is used as a call arg, that conversion applies.

- [ ] **Step 4: Run the tests**

Run: `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test codegen_ir`
Expected: PASS (8 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/fel-compiler
git commit -m "feat(compiler): let/assign/identifier, infix/prefix, transient + top-level GC roots"
```

---

### Task 5: Control flow — `if`/`else` and `while`

**Files:**
- Modify: `crates/fel-compiler/src/codegen.rs`
- Modify: `crates/fel-compiler/tests/codegen_ir.rs`

**Interfaces:**
- Consumes: Task 4 `Codegen`.
- Produces: `Expr::If` and `Expr::While` support via basic blocks (port of `compileIf`/`compileWhile`), plus a `compile_block` that opens/closes a symbol scope and pops the GC roots added within it (port of `compileBlock`). Statement-position `if`/`while` reached through `Stmt::Expr`.

- [ ] **Step 1: Add failing tests**

Append to `crates/fel-compiler/tests/codegen_ir.rs`:

```rust
#[test]
fn if_else_emits_branches_and_truthy() {
    let ir = ir("if (1 == 1) { display(1); } else { display(0); }");
    assert!(ir.contains("fel_is_truthy"), "no truthy:\n{ir}");
    assert!(ir.contains("br i1"), "no conditional branch:\n{ir}");
    assert!(ir.contains("if_then") || ir.contains("then"), "no then block:\n{ir}");
}

#[test]
fn while_emits_loop() {
    let ir = ir("let i = 0; while (i < 3) { i = i + 1; }");
    assert!(ir.contains("fel_is_truthy"), "no truthy in loop:\n{ir}");
    assert!(ir.contains("while_cond") || ir.contains("cond"), "no cond block:\n{ir}");
    assert!(ir.contains("while_body") || ir.contains("body"), "no body block:\n{ir}");
}
```

- [ ] **Step 2: Run to confirm failure**

Run: `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test codegen_ir`
Expected: FAIL — if/while unsupported.

- [ ] **Step 3: Implement if/while/block in codegen.rs**

Add `If`/`While` arms to `compile_expr` (before `other =>`):

```rust
Expr::If { cond, then, alt, .. } => self.compile_if(cond, then, alt.as_ref()),
Expr::While { cond, body, .. } => self.compile_while(cond, body),
```

Add the methods (port of `compileIf`, `compileWhile`, `compileBlock`):

```rust
fn current_fn(&self) -> FunctionValue<'ctx> {
    self.builder
        .get_insert_block()
        .and_then(|b| b.get_parent())
        .expect("builder positioned in a function")
}

fn compile_block(&mut self, block: &Block) -> Result<(), CompileError> {
    let roots_before = self.root_count;
    self.symbols.push();
    for stmt in &block.stmts {
        self.compile_stmt(stmt)?;
    }
    self.symbols.pop();
    let added = self.root_count - roots_before;
    if added > 0 {
        self.pop_roots(added)?;
        self.root_count = roots_before;
    }
    Ok(())
}

fn compile_if(
    &mut self,
    cond: &Expr,
    then: &Block,
    alt: Option<&Block>,
) -> Result<BasicValueEnum<'ctx>, CompileError> {
    let cond_v = self.compile_expr(cond)?;
    let truthy = self
        .call_ptr_to_i8(self.rt.is_truthy, &[cond_v.into()])?;
    let cond_bool = self
        .builder
        .build_int_truncate(truthy, self.context.bool_type(), "cb")
        .map_err(|e| self.err(e))?;

    let func = self.current_fn();
    let n = self.next_label();
    let then_bb = self.context.append_basic_block(func, &format!("if_then_{n}"));
    let else_bb = self.context.append_basic_block(func, &format!("if_else_{n}"));
    let end_bb = self.context.append_basic_block(func, &format!("if_end_{n}"));

    let target_false = if alt.is_some() { else_bb } else { end_bb };
    self.builder
        .build_conditional_branch(cond_bool, then_bb, target_false)
        .map_err(|e| self.err(e))?;

    self.builder.position_at_end(then_bb);
    self.compile_block(then)?;
    self.builder.build_unconditional_branch(end_bb).map_err(|e| self.err(e))?;

    if let Some(alt_block) = alt {
        self.builder.position_at_end(else_bb);
        self.compile_block(alt_block)?;
        self.builder.build_unconditional_branch(end_bb).map_err(|e| self.err(e))?;
    }

    self.builder.position_at_end(end_bb);
    self.call_ptr(self.rt.val_null, &[])
}

fn compile_while(&mut self, cond: &Expr, body: &Block) -> Result<BasicValueEnum<'ctx>, CompileError> {
    let func = self.current_fn();
    let n = self.next_label();
    let cond_bb = self.context.append_basic_block(func, &format!("while_cond_{n}"));
    let body_bb = self.context.append_basic_block(func, &format!("while_body_{n}"));
    let end_bb = self.context.append_basic_block(func, &format!("while_end_{n}"));

    self.builder.build_unconditional_branch(cond_bb).map_err(|e| self.err(e))?;

    self.builder.position_at_end(cond_bb);
    let cond_v = self.compile_expr(cond)?;
    let truthy = self.call_ptr_to_i8(self.rt.is_truthy, &[cond_v.into()])?;
    let cond_bool = self
        .builder
        .build_int_truncate(truthy, self.context.bool_type(), "cb")
        .map_err(|e| self.err(e))?;
    self.builder
        .build_conditional_branch(cond_bool, body_bb, end_bb)
        .map_err(|e| self.err(e))?;

    self.builder.position_at_end(body_bb);
    self.compile_block(body)?;
    self.builder.build_unconditional_branch(cond_bb).map_err(|e| self.err(e))?;

    self.builder.position_at_end(end_bb);
    self.call_ptr(self.rt.val_null, &[])
}
```

Add the i8-returning call helper (used for `fel_is_truthy`):

```rust
fn call_ptr_to_i8(
    &self,
    f: FunctionValue<'ctx>,
    args: &[inkwell::values::BasicMetadataValueEnum<'ctx>],
) -> Result<inkwell::values::IntValue<'ctx>, CompileError> {
    let v = self
        .builder
        .build_call(f, args, "t")
        .map_err(|e| self.err(e))?
        .try_as_basic_value()
        .left()
        .ok_or_else(|| CompileError::new("expected i8 from runtime call", 0))?;
    Ok(v.into_int_value())
}
```

- [ ] **Step 4: Run the tests**

Run: `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test codegen_ir`
Expected: PASS (10 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/fel-compiler
git commit -m "feat(compiler): if/else and while via basic blocks; scoped block roots"
```

---

### Task 6: Arrays

**Files:**
- Modify: `crates/fel-compiler/src/codegen.rs`
- Modify: `crates/fel-compiler/tests/codegen_ir.rs`

**Interfaces:**
- Consumes: Task 5 `Codegen`.
- Produces: `Expr::Array` support (port of `compileArray`): `fel_arr_new(len)`, root the array temp, push each element, pop the temp root, return the array pointer. (Strings already work from Task 3; concat/`==` are runtime behavior already covered, exercised at the native level in Task 9.)

- [ ] **Step 1: Add failing test**

Append to `crates/fel-compiler/tests/codegen_ir.rs`:

```rust
#[test]
fn array_literal_emits_new_and_push() {
    let ir = ir("let xs = [1, 2, 3]; display(xs);");
    assert!(ir.contains("fel_arr_new"), "no arr_new:\n{ir}");
    assert!(ir.contains("fel_arr_push"), "no arr_push:\n{ir}");
}
```

- [ ] **Step 2: Run to confirm failure**

Run: `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test codegen_ir`
Expected: FAIL — array unsupported.

- [ ] **Step 3: Implement array in codegen.rs**

Add an `Array` arm to `compile_expr` (before `other =>`):

```rust
Expr::Array { elements, .. } => self.compile_array(elements),
```

Add the method (port of `compileArray`):

```rust
fn compile_array(&mut self, elements: &[Expr]) -> Result<BasicValueEnum<'ctx>, CompileError> {
    let cap = self.context.i64_type().const_int(elements.len() as u64, false);
    let arr = self.call_ptr(self.rt.arr_new, &[cap.into()])?;

    // root the array pointer during element construction
    let slot = self.builder
        .build_alloca(self.ptr_t(), &format!("arr_tmp_{}", self.next_label()))
        .map_err(|e| self.err(e))?;
    self.builder.build_store(slot, arr).map_err(|e| self.err(e))?;
    self.call_void(self.rt.gc_push_root, &[slot.into()])?;

    for el in elements {
        let v = self.compile_expr(el)?;
        self.call_void(self.rt.arr_push, &[arr.into(), v.into()])?;
    }

    self.pop_roots(1)?;
    Ok(arr)
}
```

- [ ] **Step 4: Run the tests**

Run: `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test codegen_ir`
Expected: PASS (11 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/fel-compiler
git commit -m "feat(compiler): array literals with GC-rooted construction"
```

---

### Task 7: Top-level user functions + recursion

**Files:**
- Modify: `crates/fel-compiler/src/codegen.rs`
- Modify: `crates/fel-compiler/tests/codegen_ir.rs`

**Interfaces:**
- Consumes: Task 6 `Codegen`.
- Produces: pre-registration of top-level `let name = fn(...)`, emission of each as `fel_fn_<name>` returning a `FelVal*`, calls to them (with arg spill-roots, arity padding via `fel_val_null`), and `display` still special-cased. Recursion works via return-position compilation of tail `if/else` (port of `compileReturnPosition`/`emitReturn`). Function bodies set `in_user_fn = true` so they do not push top-level GC roots.

- [ ] **Step 1: Add failing tests**

Append to `crates/fel-compiler/tests/codegen_ir.rs`:

```rust
#[test]
fn user_function_defined_and_called() {
    let ir = ir("let add = fn(a, b) { a + b }; display(add(2, 3));");
    assert!(ir.contains("define") && ir.contains("@fel_fn_add"), "no fel_fn_add:\n{ir}");
    assert!(ir.contains("call") && ir.contains("@fel_fn_add"), "add not called:\n{ir}");
}

#[test]
fn recursive_function_compiles() {
    let src = "let fib = fn(n) { if (n < 2) { n } else { fib(n - 1) + fib(n - 2) } }; display(fib(10));";
    let ir = ir(src);
    assert!(ir.contains("@fel_fn_fib"), "no fib fn:\n{ir}");
    // recursion: fib body calls fib
    let calls = ir.matches("@fel_fn_fib").count();
    assert!(calls >= 3, "expected fib def + recursive calls, got {calls}:\n{ir}");
}
```

- [ ] **Step 2: Run to confirm failure**

Run: `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test codegen_ir`
Expected: FAIL — functions unsupported / not pre-registered.

- [ ] **Step 3: Implement user functions in codegen.rs**

Add fields to `Codegen`: `user_fns: std::collections::HashMap<String, (Vec<String>, fel_ast::Block)>` (name → (params, body)). Initialize empty in `new`.

In `compile`, BEFORE building `fel_main`'s body, collect and emit functions. Restructure `compile`:

```rust
pub fn compile(&mut self, program: &Program) -> Result<(), CompileError> {
    self.collect_functions(program);

    // declare + define each user function first (so calls, incl. recursion, resolve)
    let names: Vec<String> = self.user_fns.keys().cloned().collect();
    for name in &names {
        self.declare_user_fn(name);
    }
    for name in &names {
        self.compile_user_fn(name)?;
    }

    // fel_main body
    let entry = self.context.append_basic_block(self.fel_main, "entry");
    self.builder.position_at_end(entry);

    for stmt in &program.stmts {
        // skip `let name = fn(...)` — compiled as functions above
        if let Stmt::Let { value: Some(Expr::Func { .. }), .. } = stmt {
            continue;
        }
        self.compile_stmt(stmt)?;
    }

    if self.root_count > 0 {
        let n = self.root_count;
        self.pop_roots(n)?;
    }

    let zero = self.context.i32_type().const_int(0, false);
    self.builder.build_return(Some(&zero)).map_err(|e| self.err(e))?;

    self.add_main_wrapper()?;
    Ok(())
}
```

Add the function-handling methods:

```rust
fn collect_functions(&mut self, program: &Program) {
    for stmt in &program.stmts {
        if let Stmt::Let { name, value: Some(Expr::Func { params, body, .. }), .. } = stmt {
            self.user_fns.insert(name.clone(), (params.clone(), body.clone()));
        }
    }
}

fn declare_user_fn(&mut self, name: &str) {
    let (params, _) = &self.user_fns[name];
    let ptr_t = self.ptr_t();
    let param_types: Vec<inkwell::types::BasicMetadataTypeEnum> =
        params.iter().map(|_| ptr_t.into()).collect();
    let fn_ty = ptr_t.fn_type(&param_types, false);
    self.module.add_function(&format!("fel_fn_{name}"), fn_ty, None);
}

fn compile_user_fn(&mut self, name: &str) -> Result<(), CompileError> {
    let (params, body) = self.user_fns[name].clone();
    let func = self.module.get_function(&format!("fel_fn_{name}")).unwrap();
    let entry = self.context.append_basic_block(func, "entry");

    let saved_in_fn = self.in_user_fn;
    self.in_user_fn = true;
    self.symbols.push();
    self.builder.position_at_end(entry);

    // bind params: copy incoming arg into an alloca slot
    for (i, p) in params.iter().enumerate() {
        let arg = func.get_nth_param(i as u32).unwrap();
        let slot = self.builder
            .build_alloca(self.ptr_t(), &format!("arg_{}_{}", p, self.next_label()))
            .map_err(|e| self.err(e))?;
        self.builder.build_store(slot, arg).map_err(|e| self.err(e))?;
        self.symbols.define(p, slot);
    }

    self.compile_return_position_block(&body)?;

    self.symbols.pop();
    self.in_user_fn = saved_in_fn;
    Ok(())
}
```

Add return-position compilation (port of `compileReturnPosition`/`emitReturn`):

```rust
fn emit_return(&mut self, val: Option<BasicValueEnum<'ctx>>) -> Result<(), CompileError> {
    let v = match val {
        Some(v) => v,
        None => self.call_ptr(self.rt.val_null, &[])?,
    };
    self.builder.build_return(Some(&v)).map_err(|e| self.err(e))?;
    Ok(())
}

fn compile_return_position_block(&mut self, block: &Block) -> Result<(), CompileError> {
    self.symbols.push();
    let n = block.stmts.len();
    if n == 0 {
        self.emit_return(None)?;
    } else {
        for s in &block.stmts[..n - 1] {
            self.compile_stmt(s)?;
        }
        self.compile_return_position_stmt(&block.stmts[n - 1])?;
    }
    self.symbols.pop();
    Ok(())
}

fn compile_return_position_stmt(&mut self, stmt: &Stmt) -> Result<(), CompileError> {
    match stmt {
        Stmt::Expr { expr, .. } => self.compile_return_position_expr(expr),
        Stmt::Return { value, .. } => {
            let v = match value {
                Some(e) => Some(self.compile_expr(e)?),
                None => None,
            };
            self.emit_return(v)
        }
        other => {
            self.compile_stmt(other)?;
            self.emit_return(None)
        }
    }
}

fn compile_return_position_expr(&mut self, expr: &Expr) -> Result<(), CompileError> {
    if let Expr::If { cond, then, alt, .. } = expr {
        let cond_v = self.compile_expr(cond)?;
        let truthy = self.call_ptr_to_i8(self.rt.is_truthy, &[cond_v.into()])?;
        let cond_bool = self
            .builder
            .build_int_truncate(truthy, self.context.bool_type(), "cb")
            .map_err(|e| self.err(e))?;
        let func = self.current_fn();
        let n = self.next_label();
        let then_bb = self.context.append_basic_block(func, &format!("rt_then_{n}"));
        let else_bb = self.context.append_basic_block(func, &format!("rt_else_{n}"));
        self.builder
            .build_conditional_branch(cond_bool, then_bb, else_bb)
            .map_err(|e| self.err(e))?;

        self.builder.position_at_end(then_bb);
        self.compile_return_position_block(then)?;

        self.builder.position_at_end(else_bb);
        match alt {
            Some(a) => self.compile_return_position_block(a)?,
            None => self.emit_return(None)?,
        }
        return Ok(());
    }
    let v = self.compile_expr(expr)?;
    self.emit_return(Some(v))
}
```

Extend `compile_call` to call user functions (insert before the final `Err(...)`):

```rust
if let Expr::Ident(name, _) = func {
    if let Some((params, _)) = self.user_fns.get(name).cloned().map(|(p, b)| (p, b)).map(|(p, _b)| (p.clone(), ())).map(|(p, _)| (p, ())) {
        // (params length only)
        let arity = params.0.len();
        return self.compile_user_call(name, args, arity);
    }
}
```

NOTE: simplify the above to avoid the awkward map chain — implement as:

```rust
if let Expr::Ident(name, _) = func {
    if let Some((params, _body)) = self.user_fns.get(name) {
        let arity = params.len();
        let name = name.clone();
        return self.compile_user_call(&name, args, arity);
    }
}
```

Add `compile_user_call` (port of the user-call branch in `compileCall`):

```rust
fn compile_user_call(
    &mut self,
    name: &str,
    args: &[Expr],
    arity: usize,
) -> Result<BasicValueEnum<'ctx>, CompileError> {
    let func = self.module.get_function(&format!("fel_fn_{name}")).unwrap();
    let mut arg_vals: Vec<BasicValueEnum<'ctx>> = Vec::new();
    let mut rooted = 0u32;
    for a in args {
        let v = self.compile_expr(a)?;
        arg_vals.push(v);
        // keep evaluated args alive while later args allocate
        let slot = self.builder
            .build_alloca(self.ptr_t(), &format!("argroot_{}", self.next_label()))
            .map_err(|e| self.err(e))?;
        self.builder.build_store(slot, v).map_err(|e| self.err(e))?;
        self.call_void(self.rt.gc_push_root, &[slot.into()])?;
        rooted += 1;
    }
    while arg_vals.len() < arity {
        arg_vals.push(self.call_ptr(self.rt.val_null, &[])?);
    }
    arg_vals.truncate(arity);
    let meta: Vec<inkwell::values::BasicMetadataValueEnum<'ctx>> =
        arg_vals.iter().map(|v| (*v).into()).collect();
    let res = self
        .builder
        .build_call(func, &meta, "callres")
        .map_err(|e| self.err(e))?
        .try_as_basic_value()
        .left()
        .ok_or_else(|| CompileError::new("user fn returned void", 0))?;
    self.pop_roots(rooted)?;
    Ok(res)
}
```

- [ ] **Step 4: Run the tests**

Run: `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test codegen_ir`
Expected: PASS (13 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/fel-compiler
git commit -m "feat(compiler): top-level user functions + recursion (return-position tail-if)"
```

---

### Task 8: `fel-cli` — the `compile` driver

**Files:**
- Create: `crates/fel-cli/Cargo.toml`
- Create: `crates/fel-cli/src/main.rs`
- Modify: `Cargo.toml` (add `crates/fel-cli` to members)
- Modify: `crates/fel-compiler/src/lib.rs` (add `link_executable`)

**Interfaces:**
- Consumes: `fel_compiler::{compile_source, compile_to_object, link_executable, CompileError}`.
- Produces: a `fel` binary. `fel compile <file.fel> [-o out] [--emit-llvm]`. With `--emit-llvm`, print IR and exit. Otherwise: compile to a temp object, then link with the runtime staticlib into `out` (default = source stem). `link_executable(obj, out)` locates `libfel_runtime.a` and runs `cc`.

- [ ] **Step 1: Add `link_executable` to fel-compiler/src/lib.rs**

```rust
use std::process::Command;

/// Link an object file with the prebuilt fel-runtime staticlib into an executable.
pub fn link_executable(obj: &Path, out: &Path, runtime_staticlib: &Path) -> Result<(), CompileError> {
    let status = Command::new("cc")
        .arg(obj)
        .arg(runtime_staticlib)
        .arg("-o")
        .arg(out)
        .status()
        .map_err(|e| CompileError::new(format!("failed to invoke linker (cc): {e}"), 0))?;
    if !status.success() {
        return Err(CompileError::new("linker (cc) failed", 0));
    }
    Ok(())
}
```

- [ ] **Step 2: Write the CLI smoke test (failing)**

`crates/fel-cli/Cargo.toml`:

```toml
[package]
name = "fel-cli"
edition.workspace = true
version.workspace = true

[[bin]]
name = "fel"
path = "src/main.rs"

[dependencies]
fel-compiler = { path = "../fel-compiler" }
fel-parser = { path = "../fel-parser" }
clap = { version = "4", features = ["derive"] }
```

`crates/fel-cli/src/main.rs`:

```rust
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "fel")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Compile a .fel file to a native executable.
    Compile {
        file: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long)]
        emit_llvm: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Compile { file, out, emit_llvm } => run_compile(file, out, emit_llvm),
    }
}

fn run_compile(file: PathBuf, out: Option<PathBuf>, emit_llvm: bool) -> ExitCode {
    let src = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", file.display());
            return ExitCode::FAILURE;
        }
    };

    if emit_llvm {
        match fel_compiler::compile_source(&src, "fel_module") {
            Ok(ir) => {
                print!("{ir}");
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        }
    }

    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("a");
    let out_path = out.unwrap_or_else(|| PathBuf::from(stem));
    let obj = std::env::temp_dir().join(format!("{stem}.o"));

    if let Err(e) = fel_compiler::compile_to_object(&src, &obj) {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }

    let runtime = match fel_compiler::locate_runtime_staticlib() {
        Some(p) => p,
        None => {
            eprintln!("error: libfel_runtime.a not found — run `cargo build -p fel-runtime` first");
            return ExitCode::FAILURE;
        }
    };

    if let Err(e) = fel_compiler::link_executable(&obj, &out_path, &runtime) {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }
    eprintln!("compiled {} -> {}", file.display(), out_path.display());
    ExitCode::SUCCESS
}
```

Add `locate_runtime_staticlib` to `fel-compiler/src/lib.rs` (searches the cargo target dir; mirrors the spike test's finder but rooted at the running exe):

```rust
/// Best-effort location of libfel_runtime.a within the cargo target tree.
pub fn locate_runtime_staticlib() -> Option<std::path::PathBuf> {
    // Walk up from the current exe (target/<profile>/fel) looking for the archive.
    let exe = std::env::current_exe().ok()?;
    let mut dir = exe.parent();
    while let Some(d) = dir {
        for cand in [d.join("libfel_runtime.a"), d.join("deps").join("libfel_runtime.a")] {
            if cand.exists() {
                return Some(cand);
            }
        }
        dir = d.parent();
    }
    None
}
```

- [ ] **Step 3: Build and smoke-test `--emit-llvm`**

Run:
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo build -p fel-runtime
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo run -p fel-cli -- compile --emit-llvm examples/compile_demo.fel | head -5
```
Expected: prints LLVM IR including `@main` and `@fel_main`. (No assertion harness here; this is a manual smoke check. The authoritative end-to-end check is Task 9.)

- [ ] **Step 4: Commit**

```bash
git add Cargo.toml crates/fel-cli crates/fel-compiler/src/lib.rs
git commit -m "feat(cli): fel compile <file> [--emit-llvm] driver + runtime linking"
```

---

### Task 9: Golden native test — compile_demo runs and matches PHP

**Files:**
- Create: `crates/fel-compiler/tests/golden.rs`

**Interfaces:**
- Consumes: `fel_compiler::{compile_to_object, link_executable, locate_runtime_staticlib}`.
- Produces: an end-to-end test that compiles `examples/compile_demo.fel` to a native binary and asserts its stdout equals the committed golden string.

- [ ] **Step 1: Write the golden test**

`crates/fel-compiler/tests/golden.rs`:

```rust
use std::path::PathBuf;
use std::process::Command;

const GOLDEN: &str = "10\n4\n21\n2\n1\n12.56\n15\n1\n";

fn cc_present() -> bool {
    Command::new("cc").arg("--version").output().is_ok()
}

fn find_runtime() -> Option<PathBuf> {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let mut dir = tmp.as_path();
    for _ in 0..5 {
        if let Some(p) = dir.parent() {
            dir = p;
            for cand in [dir.join("libfel_runtime.a"), dir.join("deps").join("libfel_runtime.a")] {
                if cand.exists() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

#[test]
fn compile_demo_matches_php_golden() {
    if !cc_present() {
        eprintln!("skipping golden test: no cc linker");
        return;
    }
    let runtime = match find_runtime() {
        Some(p) => p,
        None => {
            eprintln!("skipping golden test: build fel-runtime first (cargo build -p fel-runtime)");
            return;
        }
    };

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let src = std::fs::read_to_string(root.join("examples/compile_demo.fel")).unwrap();

    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let obj = tmp.join("compile_demo.o");
    let bin = tmp.join("compile_demo_bin");

    fel_compiler::compile_to_object(&src, &obj).expect("compile to object");
    fel_compiler::link_executable(&obj, &bin, &runtime).expect("link");

    let out = Command::new(&bin).output().expect("run binary");
    assert_eq!(String::from_utf8_lossy(&out.stdout), GOLDEN);
}
```

- [ ] **Step 2: Build the runtime, run the golden test**

Run:
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo build -p fel-runtime
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test -p fel-compiler --test golden
```
Expected: PASS — the native binary prints exactly the golden output. If the output differs, FIX THE CODEGEN/RUNTIME until it matches; do NOT edit the golden string (it is the PHP reference output). Likely culprits if it fails: float formatting (`fmt_g`), integer division semantics, or block/return-position handling.

- [ ] **Step 3: Manual end-to-end via the CLI (sanity)**

Run:
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo run -p fel-cli -- compile examples/compile_demo.fel -o /tmp/compile_demo
/tmp/compile_demo
```
Expected: prints the 8 golden lines.

- [ ] **Step 4: Commit**

```bash
git add crates/fel-compiler/tests/golden.rs
git commit -m "test(compiler): golden native test — compile_demo matches PHP output"
```

---

### Task 10: Workspace green + clippy + fmt

**Files:** none (verification + minimal cleanup only).

- [ ] **Step 1: Full workspace test (Phase 1 crates need no LLVM; compiler crate needs the prefix)**

Run:
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test
```
Expected: all crates green (Phase 1 unit + corpus, fel-runtime, fel-compiler IR + spike + golden, fel-cli builds). If a test is environment-gated (no cc), it logs a skip — that is acceptable, but on THIS machine `cc` is present so golden must pass.

- [ ] **Step 2: Clippy clean**

Run:
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo clippy --all-targets -- -D warnings
```
Expected: zero warnings. Fix any with minimal, behavior-neutral changes. The `fel-runtime` crate may need `#![allow(static_mut_refs)]` (single-threaded runtime GC — intentional); justify it in the report.

- [ ] **Step 3: Format**

Run: `cargo fmt --all`, then re-run `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test` to confirm still green.

- [ ] **Step 4: Commit**

```bash
git add -- crates Cargo.toml
git commit -m "chore(compiler): clippy + fmt clean for fel-compiler/runtime/cli"
```

(Do NOT `git add -A` — it sweeps the unrelated `editors/zed-fel/grammars` embedded repo.)

---

## Self-Review

**1. Spec coverage** (`2026-06-27-fel-compiler-inkwell-design.md`):
- Rust runtime crate (no C), repr(C) structs, extern "C", staticlib+rlib, GC → Task 1. ✓
- LLVM 19→18 resolution, build.rs, env var → Task 2 (spike locks it). ✓
- Codegen port (literals, display, vars, infix/prefix, if/while, arrays, user fns + recursion, GC roots, op codes, main wrapper) → Tasks 3–7. ✓
- runtime_decls, symbols, error modules → Task 3. ✓
- Pipeline object-emit + cc link → Tasks 2, 8. ✓
- fel-cli `compile [--emit-llvm]` → Task 8. ✓
- Golden test vs PHP, gated on cc → Task 9. ✓
- IR unit tests, fel-runtime unit tests → Tasks 1, 3–7. ✓
- Workspace green + clippy + fmt → Task 10. ✓
- Unsupported nodes error cleanly → Task 3 (`CompileError::unsupported`). ✓

**2. Placeholder scan:** Task 1 Step 3 contains a deliberate "remove the superseded draft" instruction (the early `gc_sweep`/string-free draft is replaced by `free_payload` + inline sweep) — this is an explicit cleanup directive, not a placeholder; the final code is fully specified. Task 7 Step 3 includes a corrected version of the user-call dispatch (the awkward map chain is explicitly replaced by the clean `if let Some((params, _body))` form) — implementer uses the clean version. No TBD/TODO/"implement later" remain.

**3. Type consistency:** `RuntimeDecls` field names match call sites (`self.rt.val_int`, `binop`, `is_truthy`, `gc_push_root`, `gc_pop_roots`, `arr_new`, `arr_push`). Op codes in `op_code` (compiler) match `fel_binop` (runtime) and the Global Constraints contract. `compile_to_object`/`compile_source`/`link_executable`/`locate_runtime_staticlib` signatures consistent across Tasks 3/8/9. `Codegen` fields (`root_count`, `in_user_fn`, `user_fns`, `label`) introduced where first used and reused consistently. `fel_main`/`main`/`fel_fn_<name>` naming consistent with the contract.

**Known deviations / risks (documented):**
- inkwell API specifics (build_* returning `Result`, `ptr_type`, `build_global_string_ptr`, `build_load` pointee arg) are written for inkwell 0.5/0.6 against LLVM opaque pointers; Task 2 locks the exact version and later tasks adapt method names if needed WITHOUT changing behavior or the IR-assertion expectations.
- `fmt_g` approximates C `printf("%g")` for the values this subset emits (notably `12.56` and integral floats). The golden test (Task 9) is the authority; if a value mismatches, fix `fmt_g`.
- Runtime GC uses `static mut` (single-threaded compiled programs) — intentional, may require `#![allow(static_mut_refs)]`.

## Follow-up (not in this plan)

- Expand the native backend beyond the `compile_demo` subset (closures, hashes, structs, generators, match, try, index/member, for-in, generic builtins).
- Remove the PHP backend + C runtime once the Rust pipeline reaches execution parity (the separate removal plan).
- Wire the Rust LSP (separate plan).
