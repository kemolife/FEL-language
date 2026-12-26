# First measurement, 24 December 2026

This is the data for the decision in
[issue #12](https://github.com/kemolife/FEL-language/issues/12). The decision is
still open.

## Method

`eval/` has ten specs, four easy and six hard. Three of the hard ones describe an
edge case that no example shows. Each spec has hidden examples that the model never
sees, and one change to its prose.

A round builds each spec, changes it and builds it again from the current module,
then builds the changed spec from nothing for comparison. There were three rounds
with `claude-sonnet-5-5` and one with `claude-haiku-5-5`: 120 builds and 121 model
calls.

~~~bash
cargo run -p fel-spec --example measure -- /tmp/fel-measure 1
~~~

## Results

| Model | Builds | Passed first try | Passed after repair | Failed a hidden example |
|---|---|---|---|---|
| Sonnet, easy specs | 36 | 36 | 36 | 0 |
| Sonnet, hard specs | 54 | 54 | 54 | 0 |
| Haiku, easy specs | 12 | 12 | 12 | 0 |
| Haiku, hard specs | 18 | 17 | 18 | 0 |

Mean lines changed after a spec change:

| Model | Specs | From the current module | From nothing |
|---|---|---|---|
| Sonnet | easy | 12.1 | 16.0 |
| Sonnet | hard | 5.7 | 21.6 |
| Haiku | easy | 5.5 | 21.8 |
| Haiku | hard | 12.5 | 40.7 |

The change to `roman` rewrites every numeral in its table, which raises the numbers
for the easy specs.

The one failed attempt, `wrap` with Haiku, broke a clippy rule about an unused
assignment. The second attempt fixed it.

## What reading the code showed

Eleven of the 120 modules were read by hand, all by Claude: the first Sonnet builds
of `seconds`, `merge`, `wrap`, `compress`, `discount`, `rank` and `median`, the
changed `merge` and `discount`, and two from Haiku.

None of them contradicts its prose. The problem was in a spec. `compress` says that
a digit is written with a backslash before it, but says nothing about a backslash in
the input, so two backslashes and the digit 2 both give `\2`. The model followed the
prose, every check passed, and nothing pointed out the ambiguity.

## Limits

- The functions are small and well known. The model has probably seen most of them,
  so these numbers say little about unusual logic.
- The same author wrote the specs and the hidden examples, and may have missed the
  same cases in both.
- Builds of the same spec are not independent, so 0 failures in 120 is weaker
  evidence than it looks.
- The repair loop ran once on real output. Only the tests cover the rest of it.
