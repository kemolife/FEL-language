# seconds

seconds(text: Str) -> Int

Read a duration such as `1h30m` and return it in seconds. The units are h, m and s.
Each may appear at most once, in that order, with a whole number before it. Any
number is allowed before any unit, so `90m` is valid. Return -1 for anything else,
including an empty text, spaces, signs, or a total that does not fit in an Int.

## Examples

- seconds("1h30m") == 5400
- seconds("45s") == 45
- seconds("x") == -1
