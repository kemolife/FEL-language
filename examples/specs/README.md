# Sample specs

| Spec | Shows |
|---|---|
| `slugify.md` | Text in and out, with invariants |
| `discount.md` | Numbers, including how floats are compared |
| `split_bill.md` | A list result. Under-specified on purpose |

`split_bill.md` describes how to share a remainder, but no example has one. Code
that drops the remainder passes every check and still contradicts the prose. Do
not copy it as a model of a good spec, and do not add the missing example: tests
depend on the gap.

The format is described in [`docs/specs/format.md`](../../docs/specs/format.md).

`generated/` and `fel-spec.lock` come from `fel spec build`, and CI checks that they
are up to date. After changing a spec here, or the prompt in `fel-spec`, run:

```bash
cargo run -p fel-cli --no-default-features -- spec build examples/specs/{slugify,discount,split_bill}.md
```
