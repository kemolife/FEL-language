# slugify

slugify(input: Str) -> Str

Turn a title into a URL slug. Keep ASCII letters and digits, lowercased.
Every run of other characters becomes one hyphen. No hyphen at either end.

## Examples

- slugify("Hello, World!") == "hello-world"
- slugify("  Rust 2021  ") == "rust-2021"
- slugify("café au lait") == "caf-au-lait"
- slugify("!!!") == ""
- slugify("") == ""

## Invariants

- for s: Str, slugify(slugify(s)) == slugify(s)
- for s: Str, len(slugify(s)) <= len(s)
