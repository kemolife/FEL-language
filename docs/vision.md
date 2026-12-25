# What `fel spec` is for

Status: draft. New issues for `fel spec` should name the problem (P1 to P7) they
address.

## Goal

A feature has one description that people can read, and the code provably follows
it. You change the behavior by changing the description.

This applies to a whole project in any domain. A project is a set of features, large
and small, and each one goes through the same steps from plain text to code.

"Provably" means that every rule has checks and the code passes them. Checks on
examples and generated inputs find mistakes. They are weaker than a mathematical
proof.

## Problems

These come up in ordinary business code, whatever the language.

### Knowledge gets lost

**P1. The code does not say why.** Half a year later nobody knows whether
`days >= 2` is a business rule, a workaround or an accident, so nobody dares to
change it.

**P2. The description goes stale.** The ticket or wiki page describes the feature
as it was planned. After a few changes only the code is right, and nothing reports
the difference.

### People cannot check each other

**P3. The people who know the rules cannot read the code.** The people who write
the code cannot be sure they understood the rules. Both find out in production.

**P4. Gaps and contradictions stay hidden.** "Nothing is refunded after check-in"
and "if the hotel cancels, the guest gets everything back" both sound right until
the hotel cancels for a guest who has checked in. Usually a developer picks an
answer alone and tells nobody.

### The whole feature is not visible

**P5. One feature is spread over many files.** To learn what happens when a booking
is cancelled, you read a controller, a service, a few conditions and a database
query, then put the feature together in your head.

**P6. Correct parts do not explain the whole.** Tests, types and contracts describe
one function or one file. Each can be right while the way they work together is
wrong, or while nobody can say what they add up to.

**P7. The effect of a change is hard to see.** When a rule changes, it is unclear
which other rules, scenarios and code depend on it.

## Why verified code does not solve this

Tools such as Verus and Anthropic's Rattle prove that code meets a contract. That
is a much stronger guarantee than ours, but the contract is still written in code,
next to the function it describes. A person has to read those contracts, collect
them from several files and work out the business rule behind them. P1, P3, P5 and
P6 remain.

Such tools answer "does this code meet its contract?" We want to answer "is this
the feature we agreed on, and does the code still do it?" The two fit together: a
verified language could later be a target that `fel spec` generates.

## Principles

1. **The feature is the unit.** A reader starts from one feature description and
   can reach every rule, scenario and piece of code from there.
2. **People write plain language.** Nobody should need FEL or Rust to describe a
   feature or approve it. FEL is the exact form underneath.
3. **People approve results.** The tool shows concrete cases with real values, such
   as "Gold client, 2 days before check-in: 100.00 back". If a model writes both
   the rules and the tests, it can make the same mistake in both, so a person has
   to confirm the cases.
4. **Unclear rules become questions.** The tool asks when the text allows two
   answers with different results. It records the answer and who gave it.
5. **Every rule has a reason and a trace.** From a rule you can find its reason, its
   scenarios and its code. From the code you can get back to the rule.
6. **Drift fails the build.** If the description, the checks and the code disagree,
   CI reports it without calling a model.
7. **The model proposes and tools decide.** Model output counts only after the
   checks pass and a person has approved the cases.

## Where we are

| Problem | Today | Missing |
|---|---|---|
| P1 | Every rule has a `because`, and the Rust code repeats it | Who decided, and when |
| P2 | The lockfile and `--locked` catch a changed spec or module | A check that the prose agrees with the examples |
| P3 | Examples are exact, but written in FEL | Plain-language input and a table of cases to approve |
| P4 | `fel feature check` finds every gap and contradiction between exact rules | Questions about unclear text, before it becomes rules |
| P5 | A feature has several decisions, and features share lists | Features that use each other's decisions |
| P6 | `never` covers the decisions of one feature | Rules across features, such as allowed state changes |
| P7 | `fel feature diff` shows the cases with a new result | Effects on other features |

The part that is built turns an exact spec into checked code. Most of the problems
above are about the step before it, from what people mean to an exact spec.

## From description to code

| Step | Who does it | Result |
|---|---|---|
| 1. Describe | A person | A feature in plain language, with reasons |
| 2. Make exact | A model, following the rules of the language | An exact spec, questions, and cases to approve |
| 3. Approve | A person | Answered questions and confirmed cases |
| 4. Check | `fel` | Types, contradictions between exact rules, links between features |
| 5. Compile | `fel`, without a model | Code for the target, the same every time |
| 6. Connect | A person or a model | Ordinary code that calls the compiled rules: screens, storage, other systems |

The exact spec is the center. Everything before it is about meaning, and everything
after it depends on the target. The targets are Rust and, for rules without numbers,
TypeScript. A new one needs a new step 5 and leaves the specs as they are.

A model works only where meaning is unclear, in step 2. Its result is saved, checked
by `fel` and approved by a person.

Today a prototype of steps 4 and 5 exists for features made of rules, see
[features.md](features.md). `fel spec` is the earlier approach, in which a model
writes the Rust code. It can stay for functions that rules cannot express.

## Different features need different checks

Every feature has a description, reasons and approved cases. What else it needs
depends on what it does:

| Kind of feature | Example | What the exact spec holds | How it is checked |
|---|---|---|---|
| Calculation or decision | Refund amount | Inputs, result, examples | Examples, optional invariants |
| Process | Booking from paid to cancelled | States, allowed changes | Every state and event has a rule |
| Data and API | Create and edit a customer | Fields, validation, permissions, errors | Requests and responses against the contract |
| User interface | Cancel dialog | What is shown in each state, what each action does | Behavior tests in a browser |
| Integration | Payment provider | Messages, timeouts, retries | Tests against a fake of the other system |

A feature can combine several kinds. Invariants are optional everywhere: plain CRUD
usually needs only its contract, and forcing invariants on it adds work without
finding mistakes.

The first row exists today. A process can be written as rules that decide the next
step, but there is no check yet on a sequence of steps. The other rows are proposals.

## What stays outside

- Whether a screen looks good or a text reads well. A person judges that.
- Whether an outside system keeps its promises. We can only check our side.
- Code that is easier to write by hand. A feature may point to it through a declared
  interface, and `fel` then checks the interface and not the code behind it.

## Existing projects

A project moves over one feature at a time and keeps working in between. For a
feature that already has code, a model can draft the description from the code. A
person then has to separate the real rules from accidents, because the code cannot
say which is which (P1).

The first real use is uDB, a database client with a Rust backend and a TypeScript
interface. Two features are in FEL: what Claude may read, and when a tab may change
production data. Some of these rules existed in both languages. Now both sides are
compiled from the same file, and the compiled files are in git, so only a change of the
rules needs `fel`.

The work showed what the language lacked: rules that ask about an earlier decision,
separate inputs for each decision, TypeScript as a second target, and lists that
features share. It also showed a risk. A rule said "not production", so a new kind of
environment would have opened its rows to Claude without an error. The rule now lists
the environments it was written for, and a new one is a gap that `check` reports. For
rules that keep `is not`, `diff` lists what happens to a new option.

## Related work

[CodeSpeak](https://codespeak.dev/), by the creator of Kotlin, also makes the spec the
source of truth. In the versions published up to March 2026, specs are Markdown, an
AI agent writes the code and tests check it. It works with several languages, can
extract a spec from existing code and covers whole programs. In July 2026 its team
[announced a new version](https://codespeak.dev/blog/spindle-20260713) built around
connected requirements and retired the command line tool for the time being.

FEL covers much less, only decisions so far. In exchange, `fel` compiles the same rules
to the same Rust without a model, and checks every combination of inputs for gaps and
contradictions. Extracting specs from code is an idea worth taking from CodeSpeak.

## How we will know it works

Take one real feature whose rules have changed before, and check that:

- someone who does not program can read the description and approve the cases;
- the tool finds at least one question that the original ticket left open;
- a rule change takes one edit to the description, and the change in the code is
  easy to review;
- months later, a person who did not work on the feature can explain why each rule
  exists without opening the code.

If describing the feature this way takes more work than it saves, we change the
approach or stop.

## Open questions

- How does a feature description refer to several functions and the order in which
  they run?
- How does a feature use a decision of another feature, and who owns data that both
  need?
- How large can a feature be before it has to be split?
- Is each kind of feature part of the FEL language, or a library on top of it?
- Where are approvals kept, and what makes one expire?
- Which business types come first: money, dates, statuses or records?
