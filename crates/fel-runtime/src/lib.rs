#![allow(clippy::missing_safety_doc)]
#![allow(static_mut_refs)]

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

unsafe fn free_payload(v: *mut FelVal) {
    match (*v).tag {
        TAG_STRING => {
            let s = (*v).payload as *mut FelStr;
            if !s.is_null() {
                let sref = &mut *s;
                if !sref.data.is_null() {
                    // data was allocated via into_boxed_slice(), so capacity == len+1 exactly.
                    let len = (sref.len as usize) + 1;
                    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
                        sref.data, len,
                    )));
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
                 // Shrink to an exact allocation so capacity == len+1; freed via Box<[u8]> in free_payload.
    let data_ptr = Box::into_raw(buf.into_boxed_slice()) as *mut u8;
    let s = Box::into_raw(Box::new(FelStr {
        len,
        data: data_ptr,
    }));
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
    // Read the ACTUAL allocated capacity (may exceed `cap` due to allocator rounding).
    let actual_cap = data.capacity();
    let data_ptr = data.as_mut_ptr();
    std::mem::forget(data);
    Box::into_raw(Box::new(FelArr {
        len: 0,
        cap: actual_cap as i64,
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
        // Read the ACTUAL allocated capacity (may exceed new_cap due to allocator rounding).
        let actual_cap = v.capacity();
        let data_ptr = v.as_mut_ptr();
        std::mem::forget(v);
        a.data = data_ptr;
        a.cap = actual_cap as i64;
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
            4 => {
                if r != 0 {
                    fel_val_int(l / r)
                } else {
                    fel_val_null()
                }
            }
            5 => {
                if r != 0 {
                    fel_val_int(l % r)
                } else {
                    fel_val_null()
                }
            }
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
        for &slot in ROOT_STACK.iter().take(ROOT_SP) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // Serialize all tests: the GC uses process-global statics; parallel test
    // threads corrupt each other. A single Mutex ensures sequential execution.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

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
        let _guard = TEST_LOCK.lock().unwrap();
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
    #[allow(clippy::approx_constant)]
    fn float_arithmetic() {
        let _guard = TEST_LOCK.lock().unwrap();
        unsafe {
            fel_gc_init();
            let r = fel_binop(3, fel_val_float(3.14), fel_val_float(2.0)); // 6.28
            assert!((as_float(r) - 6.28).abs() < 1e-9);
            fel_gc_shutdown();
        }
    }

    #[test]
    fn string_concat_and_eq() {
        let _guard = TEST_LOCK.lock().unwrap();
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
            assert!(as_bool(fel_binop(7, a, b))); // !=
            fel_gc_shutdown();
        }
    }

    #[test]
    fn truthiness() {
        let _guard = TEST_LOCK.lock().unwrap();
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
        let _guard = TEST_LOCK.lock().unwrap();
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
