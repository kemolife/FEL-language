# Features written as rules

Status: prototype. The syntax will change.

A feature file says what is given, what has to be decided, and the rules that decide
it. `fel` checks every possible case and compiles the rules to Rust. It never calls a
model.

~~~text
feature close_window
  "What happens when the user closes the window of a database client."

given connections: none | open
given unsaved_changes: yes | no

decide action: quit | ask_first | show_start_screen

rule nothing_open
  when connections is none
  then quit
  because "The start screen is the last screen, so closing it quits."
~~~

Complete examples are in `examples/features`.

## Commands

| Command | What it does |
|---|---|
| `fel feature check FILE...` | Reports gaps, contradictions and wrong cases, also in `.words.fel` files |
| `fel feature build FILE -o OUT` | Writes a Rust module. `OUT` with `.ts` gives TypeScript, with `.md` a page to read |
| `fel feature build FILE -o OUT --check` | Writes nothing, fails if `OUT` is out of date |
| `fel feature diff OLD NEW` | Shows the cases that get another result, for two features or two folders |

## Syntax

- `given name: Type` declares an input. Types are `Int`, `Money` (written `10.00`,
  stored in cents) and a list of options such as `yes | no`.
- `decide name: Type` starts a decision. The rules and cases after it belong to it.
- `rule name when ... then ... because "..."` gives one rule. Without `when` it
  always applies. `because` is required.
- `rule a overrides b, c` lets `a` win when it applies together with `b` or `c`.
- `case "title" when input is value, ... then value` is an example that a person has
  confirmed. It may leave out an input if the result is the same for all its values.
- A text in quotes after a type explains the input, decision or list, as in
  `given stay: Int "Nights"`. It is optional and appears on the page.
- `//` starts a comment.

A rule can ask about an earlier decision that has options, as in
`when access is off`. Gaps and contradictions are still reported in terms of the
inputs. In the compiled module every decision takes only the inputs it needs.

Conditions use `is`, `is not`, `from ... to ...`, `>=`, `<=`, `>`, `<`, `and`, `or`
and brackets. A number can only be compared with a constant. `environment is local or
dev` lists options and binds more tightly than `and`; there is no such list after
`is not`.

`is not` also covers options that are added later. Where a new option needs a decision
of its own, such as access to data, list the known options with `is`: then `check`
reports a gap until a rule covers the new one.

Calculations use `+`, `-`, `*` and `/`. A division is always by a whole number and
says `rounded down` or `rounded up`.

## Shared lists

Lists that several features use are in a file of their own, next to the features. The
file `app.words.fel` starts with `words app`:

~~~text
words app
  "Words that the rules share."

type Environment: local | dev | staging | prod
~~~

A feature names the file right after its description and then uses the list as a type:

~~~text
feature ai_access
  "What Claude may do with a connection."

use app

given environment: Environment
~~~

`fel feature build` compiles the list to a module of its own. The modules of the
features expect it in the same folder, so all of them have one `Environment` type.

After a new option, every feature that uses the list is checked again. A rule such as
`when environment is not prod` also covers the new option, and then there is no gap to
report. `fel feature diff` shows these results as `new case`, so review them there.

## Pages for reading

`fel feature build FILE -o PAGE.md` writes the inputs, rules, reasons and cases as
tables, for people who do not read `.fel` files. The page is output, like the Rust
module: edit the feature and build the page again. `--check` fails if someone edits the
page itself.

There is no way back from a page to a feature. Free text can have several meanings, so
turning it into rules takes questions and a person who approves the result. That step
is described in [vision.md](vision.md) and is not built yet.

## What the checker guarantees

For every combination of inputs, exactly one result follows from the rules:

- **Gap:** no rule applies.
- **Contradiction:** two rules apply, give different results, and neither overrides
  the other. Two different calculations count as different, even if they give the
  same number.
- **Dead rule:** a rule that never decides anything.

The order of the rules has no meaning. There is no `otherwise`, because it would hide
gaps.

The checker can only see what the file describes. If no input says that a restore is
running, it cannot ask about it. It also cannot know whether a rule is what people
wanted, so cases need a person to confirm them.

## Limits of the prototype

- Two inputs cannot be compared with each other.
- There are no dates, texts, lists, optional values or records.
- One file is one feature. Features can share lists, but cannot use each other's
  decisions.
- A calculation cannot use the result of a decision.
- A decision with more than 200,000 combinations is rejected.
- Calculations that do not fit in 64 bits panic in the Rust module.
- TypeScript modules support options only. `Int` and `Money` are refused, because a
  JavaScript number cannot hold every 64-bit value.
- The Rust module is not formatted. Run `rustfmt` on it if your project checks that.
