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
