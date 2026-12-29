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
| `fel feature check FILE...` | Reports gaps, contradictions, wrong cases and broken `never`s, also in `.words.fel` files |
| `fel feature build FILE -o OUT` | Writes a Rust module. `OUT` with `.ts` gives TypeScript, with `.md` a page to read |
| `fel feature build FILE -o OUT --check` | Writes nothing, fails if `OUT` is out of date |
| `fel feature guards FILE...` | Shows the rules whose result can change without an error |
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
- `never "title" when ...` names something that must not happen, whatever the rules are.
  It belongs to the whole feature and can ask about inputs and decisions together.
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

## What must never happen

A rule says how to decide. A `never` says what has to stay true when someone changes the
rules:

~~~text
never "unsaved edits disappear without a question"
  when connections is open and unsaved_changes is yes and action is quit or show_start_screen
~~~

`check` looks for a combination of inputs that makes the condition true. If there is one,
it shows the inputs and the rules that lead there. A `never` has to ask about at least
one decision. `check` refuses a condition that contradicts itself, because it could not
fail.

A `never` adds nothing to the compiled code. `fel feature diff` lists every `never` that
was added, changed or removed.

## Rules that nothing guards

`check` cannot know that somebody wrote the wrong result in a rule, unless a `case` or a
`never` says otherwise. `fel feature guards` gives every rule each other result and checks
the feature again:

~~~text
discount.feature.fel:9: nothing guards the rule `regular`: `discount` could be `full` instead of `none`
~~~

It changes no file, and a rule without a guard is not an error. Add a `case` or a `never`
where a wrong result would hurt. For a calculation it tries a result that is one higher.
It does not try other conditions.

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

## Features in Markdown

A feature can also be a Markdown document with the name `NAME.feature.md`. The rules are in
blocks marked as `fel`, and everything else is text for people:

~~~~text
# Closing the window

People lost edits because the window closed at once.

```fel
feature close_window
  "What happens when the user closes the window of a database client."

given unsaved_changes: yes | no
```
~~~~

All blocks together are one feature, in the order of the document. Every command works as
with a `.feature.fel` file, and errors have the line number of the document. Shared lists
stay in `.words.fel` files.

`fel` does not read the text, so it cannot notice a sentence that contradicts a rule. Use
the text for background and open questions, and leave the results to the rules.

These documents are refused, because a reader and `fel` would see different rules:

- a line that looks like a rule outside a `fel` block, for example in a block marked `fell`
- a `fel` block in an HTML comment
- a block that has no end, or that starts in the middle of a rule

## Pages for reading

`fel feature build FILE -o PAGE.md` writes the inputs, `never`s, rules, reasons and cases
as tables, for people who do not read `.fel` files. The page is output, like the Rust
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

The Rust module repeats this guarantee. Each decision is a `match` that names every option
its rules ask about, so an option that somebody adds only to the module does not compile.
The TypeScript module has no such protection yet.

The checker can only see what the file describes. If no input says that a restore is
running, it cannot ask about it. It also cannot know whether a rule is what people
wanted, so a person has to confirm the cases and the `never`s.

## Limits of the prototype

- Two inputs cannot be compared with each other.
- There are no dates, texts, lists, optional values or records.
- One file is one feature. Features can share lists, but cannot use each other's
  decisions.
- A calculation or a condition cannot use a decision that is a number, so a `never`
  cannot say that a refund is above the price.
- A decision with more than 200,000 combinations is rejected.
- Calculations that do not fit in 64 bits panic in the Rust module.
- TypeScript modules support options only. `Int` and `Money` are refused, because a
  JavaScript number cannot hold every 64-bit value.
- The Rust module is not formatted. Run `rustfmt` on it if your project checks that.
