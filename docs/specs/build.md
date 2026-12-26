# Building modules from specs

`fel spec build slugify.md` writes `generated/slugify.rs` beside the spec, and
records the build in `fel-spec.lock`. Commit both. The `.fel` directory holds
temporary files, and git ignores it.

The code comes from the local Claude Code CLI, so you need to be logged in to
it. Set `FEL_CLAUDE` to use another program with the same options. The CLI runs
without tools, MCP servers, or your own settings.

## When the model is called

`fel` calls the model only if one of these is true:

- the spec, or the prompt in this version of `fel`, is different from the last build
- the generated file is missing
- you pass `--model` with a model other than the last one, or `--force`
- the checks in this version of `fel` are different, and the current module does not
  pass the new ones

If the current module passes the new checks, `fel` only updates the lockfile. The
versions of rustc, rustfmt and clippy are not in the lockfile, so run `fel spec test`
after you update Rust.

The lockfile stores the full model ID, because an alias such as `sonnet` can move
to a newer model. Later builds of that spec ask for the same ID. Pass
`--model sonnet --force` to move to the current one.

The CLI can use small helper models too. `fel` records the one whose ID contains the
name it asked for. If there is none, it records the one that wrote the most.

Two builds in the same directory do not run at the same time: the second one waits.

`fel` does not overwrite a generated file that was edited by hand unless you pass
`--force`.

## When a spec changes

`fel` shows the model the current module and asks for the smallest change that
follows the new spec. If the old spec is still in `.fel`, it shows a diff of the
spec too. `--fresh` starts from nothing instead. The command prints how many lines
were added and removed.

## When an attempt fails

`fel` sends the failed module and its errors back to the model, up to three
attempts in total (`--attempts` changes that). It stops early if the model returns
code that has already failed. If no attempt passes, the previous module and lock
entry stay as they were.

`.fel/attempts/NAME/` holds the code and errors of every attempt of the last build.

## In CI

~~~bash
fel spec build --locked specs/*.md   # everything is up to date; never calls a model
fel spec test specs/slugify.md       # the committed module still passes the gates
~~~

`--locked` compares hashes only and writes nothing, so it works in a read-only
checkout. `fel spec test` runs the gates again.
