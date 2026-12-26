# compress

compress(text: Str) -> Str

Run-length encode a text. Each run of the same character becomes that character
followed by the length of the run. A run of one is written without a number.
A digit in the input is written with a backslash before it, so that it cannot be
taken for a length.

## Examples

- compress("aaab") == "a3b"
- compress("abc") == "abc"
- compress("") == ""
