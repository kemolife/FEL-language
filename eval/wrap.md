# wrap

wrap(text: Str, width: Int) -> List[Str]

Break a text into lines of at most `width` characters, putting as many words on
each line as fit. Words are separated by one or more spaces, and one space joins
them on a line. A word longer than the width starts on a new line and is cut into
pieces of `width` characters. Its last piece can share a line with the next words.
Return an empty list if the width is less than 1.

## Examples

- wrap("the quick brown fox", 10) == ["the quick", "brown fox"]
- wrap("one", 5) == ["one"]
