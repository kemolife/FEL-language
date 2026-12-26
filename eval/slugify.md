# slugify

slugify(input: Str) -> Str

Turn a title into a URL slug. Keep ASCII letters and digits, lowercased.
Every run of other characters becomes one hyphen. No hyphen at either end.

## Examples

- slugify("Hello, World!") == "hello-world"
- slugify("café au lait") == "caf-au-lait"
- slugify("") == ""

## Invariants

- for s: Str, slugify(slugify(s)) == slugify(s)
