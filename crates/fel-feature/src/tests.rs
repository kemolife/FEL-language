use crate::ast::*;
use crate::table::{eval, find, needs, outcome, Outcome, Val};
use crate::{
    diff, from_markdown, guards, load, load_with, load_words, markdown, markdown_words, rust,
    rust_words, typescript, typescript_words, Feature,
};
use std::process::Command;

const BOOKING: &str = include_str!("../../../examples/features/cancel_booking.feature.fel");
const WINDOW: &str = include_str!("../../../examples/features/close_window.feature.fel");

/// The first line of every problem, with its line number.
fn problems(text: &str) -> Vec<String> {
    let all = load(text).expect_err("the feature should have problems");
    all.iter()
        .map(|p| format!("{}: {}", p.line, p.message))
        .collect()
}

fn small(rules: &str) -> String {
    format!("feature f \"f\"\ngiven n: Int\ngiven vip: yes | no\ndecide out: low | high\n{rules}")
}

#[test]
fn a_gap_is_described_in_as_few_words_as_possible() {
    let start = WINDOW.find("rule restoring").unwrap();
    let end = WINDOW.find("rule unsaved").unwrap();
    let text = format!("{}{}", &WINDOW[..start], &WINDOW[end..]);
    assert_eq!(
        problems(&text),
        ["8: no rule decides `action`\n  when connections is open, restore is running"]
    );
}

#[test]
fn rules_that_disagree_are_reported_once_per_pair() {
    let text = small(
        "rule a when n >= 10 then high because \"big\"\n\
         rule b when n < 10 then low because \"small\"\n\
         rule c when vip is yes then high because \"vip\"",
    );
    assert_eq!(
        problems(&text),
        ["7: `b` and `c` disagree\n  when n <= 9, vip is yes\n    \
          `b` gives low: \"small\" (line 6)\n    `c` gives high: \"vip\" (line 7)"]
    );
    let fixed = text.replace("rule c", "rule c overrides b");
    assert!(load(&fixed).is_ok());
}

#[test]
fn rules_that_never_decide_and_unused_inputs_are_reported() {
    let text = small(
        "rule a then low because \"always\"\nrule b when n > 5 then low because \"x\"\n\
         rule c overrides a, b then high because \"y\"",
    );
    assert_eq!(
        problems(&text),
        [
            "3: no rule uses `vip`",
            "5: the rule `a` never decides anything",
            "6: the rule `b` never decides anything"
        ]
    );
}

#[test]
fn a_case_must_agree_with_the_rules() {
    let wrong = BOOKING.replace("then 50.00", "then 50.01");
    assert!(problems(&wrong)[0].ends_with("expected 50.01, but the rule `late` gives 50.00"));
    let open = BOOKING.replace(
        "when price is 100.00, fee is 10.00, cancelled_by",
        "when cancelled_by",
    );
    assert!(problems(&open)[0].ends_with("give `price`, because the result depends on it"));
}

#[test]
fn mistakes_have_a_line_and_a_reason() {
    for (from, to, expected) in [
        ("then 0.00", "then 0", "needs an amount"),
        (
            "client is gold and",
            "client is silver and",
            "`client` is `standard` or `gold`",
        ),
        ("rounded down", "", "rounded down` or `rounded up"),
        (
            "days_before >= 7",
            "days >= 7",
            "`days` is not a `given` input",
        ),
        (
            "then price + fee",
            "then price + 1",
            "cannot add or subtract",
        ),
        (
            "then price + fee",
            "then price * fee",
            "cannot multiply two amounts",
        ),
        ("overrides late", "overrides lat", "cannot override `lat`"),
        (
            "rule early",
            "rule early overrides gold, hotel_cancels",
            "in a circle",
        ),
    ] {
        let found = problems(&BOOKING.replacen(from, to, 1)).join("\n");
        assert!(found.contains(expected), "{to}: {found}");
    }
}

#[test]
fn numbers_work_up_to_the_limits() {
    let max = i64::MAX;
    let text = small(&format!(
        "rule a when n is {max} then high because \"top\"\n\
         rule b when n < {max} then low because \"rest\"\n\
         rule c when n is {max} and vip is yes then high because \"same result\""
    ));
    assert_eq!(load(&text).err(), None);
}

#[test]
fn a_diff_shows_the_cases_that_change() {
    let old = load(BOOKING).unwrap();
    assert_eq!(diff(&old, &old).unwrap(), Vec::<String>::new());
    let new = BOOKING
        .replace("gold and days_before >= 2", "gold and days_before >= 3")
        .replace("days_before is 2, client", "days_before is 3, client");
    assert_eq!(
        diff(&old, &load(&new).unwrap()).unwrap(),
        ["refund: price -> price / 2 rounded down\n    \
          when days_before is 2, client is gold, cancelled_by is guest, stay is not_started"]
    );
    // another order and another wording change nothing
    let moved = WINDOW.replace("Edits must not", "Changes must never");
    let (window, moved) = (load(WINDOW).unwrap(), load(&moved).unwrap());
    assert_eq!(diff(&window, &moved).unwrap(), Vec::<String>::new());
}

#[test]
fn a_diff_lists_new_options() {
    let text = small(
        "rule a when vip is yes or n > 0 then high because \"a\"\n\
         rule b when vip is no and n <= 0 then low because \"b\"",
    );
    let new = text
        .replace("yes | no", "yes | no | trial")
        .replace("vip is no and", "vip is not yes and");
    assert_eq!(
        diff(&load(&text).unwrap(), &load(&new).unwrap()).unwrap(),
        [
            "new option `trial` of `vip`",
            "out: new case -> low\n    when n <= 0, vip is trial",
            "out: new case -> high\n    when n >= 1, vip is trial",
        ]
    );
}

/// Runs the Rust module on many inputs and compares it with the rules themselves.
fn compare(text: &str) {
    let f = load(text).unwrap();
    let module = rust(&f, "test");
    assert_eq!(module, rust(&load(text).unwrap(), "test"));
    let pascal = |n: &str| {
        n.split('_')
            .map(|w| w[..1].to_uppercase() + &w[1..])
            .collect::<String>()
    };
    let mut checks = String::new();
    let values: Vec<Vec<Val>> = f
        .inputs
        .iter()
        .map(|i| match &i.ty {
            Type::Choice(o) => o.iter().cloned().map(Val::Choice).collect(),
            Type::Int => (-2..=9).map(Val::Num).collect(),
            Type::Money => [-3, 0, 10_001].map(Val::Num).to_vec(),
        })
        .collect();
    let sizes: Vec<usize> = values.iter().map(Vec::len).collect();
    let mut count = 0;
    crate::table::each(&sizes, |p| {
        let env = |name: &str| {
            let i = f.inputs.iter().position(|i| i.name == name).unwrap();
            values[i][p[i]].clone()
        };
        for d in &f.decisions {
            let fields: Vec<String> = needs(&f, d)
                .iter()
                .map(|i| match env(&i.name) {
                    Val::Num(n) => format!("{}: {n}", i.name),
                    Val::Choice(c) => format!("{}: {}::{}", i.name, pascal(&i.name), pascal(&c)),
                })
                .collect();
            let inputs = |n: &str| f.inputs.iter().any(|i| i.name == n).then(|| env(n));
            let Outcome::Rules(r) = outcome(d, &|n| find(&f.decisions, &inputs, n)) else {
                panic!("the checker missed a case");
            };
            let v = match eval(&d.rules[r[0]].then, &|n| Some(env(n))).unwrap() {
                Val::Num(n) => n.to_string(),
                Val::Choice(c) => format!("{}::{}", pascal(&d.name), pascal(&c)),
            };
            count += 1;
            checks.push_str(&format!(
                "    assert_eq!({}Input {{ {} }}.{}(), {v});\n",
                pascal(&d.name),
                fields.join(", "),
                d.name
            ));
        }
    });
    assert!(count > 0);
    let dir = std::env::temp_dir().join(format!("fel-feature-{}-{}", f.name, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("module.rs"), module).unwrap();
    let main =
        format!("#![deny(warnings)]\nmod module;\nuse module::*;\nfn main() {{\n{checks}}}\n");
    std::fs::write(dir.join("main.rs"), main).unwrap();
    let built = Command::new("rustc")
        .args(["--edition", "2021", "-o", "main", "main.rs"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let ran = Command::new(dir.join("main")).output();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = ran.unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

#[test]
fn the_rust_module_does_what_the_rules_say() {
    compare(BOOKING);
    compare(WINDOW);
}

#[test]
fn calculations_and_brackets_survive_the_translation() {
    compare(
        "feature maths \"m\"\ngiven a: Int\ngiven b: Int\ngiven c: yes | no\n\
         decide x: Int\n\
         rule one when (a > 3 or b is not 0) and c is yes then a - (b - 2) * 3 because \"1\"\n\
         rule two when a <= 3 and b is 0 or c is no then (a - 7) / 2 rounded up because \"2\"\n\
         decide y: Int\n\
         rule three when a from -1 to 4 then a / 3 rounded down because \"3\"\n\
         rule four when a < -1 or a > 4 then -5 * a because \"4\"",
    );
}

/// `can_open` and `answer` ask about `access`, `answer` also through `can_open`.
const LINKED: &str = "feature linked \"l\"\ngiven prod: yes | no\ngiven rows: Int\n\
     decide access: full | names | none\n\
     rule big when rows > 5 then none because \"1\"\n\
     rule live when prod is yes and rows <= 5 then names because \"2\"\n\
     rule rest when prod is no and rows <= 5 then full because \"3\"\n\
     decide can_open: yes | no\n\
     rule shut when access is none then no because \"4\"\n\
     rule open when access is not none then yes because \"5\"\n\
     decide answer: run | ask | refuse\n\
     rule closed when can_open is no then refuse because \"6\"\n\
     rule ask when can_open is yes and access is names then ask because \"7\"\n\
     rule run when access is full then run because \"8\"\n";

#[test]
fn a_decision_can_ask_about_earlier_decisions() {
    compare(LINKED);
    // the gap is described with inputs, and only where it starts
    let gap = LINKED.replace(
        "rule rest when prod is no and",
        "rule rest when prod is no and rows > 0 and",
    );
    assert_eq!(
        problems(&gap),
        ["4: no rule decides `access`\n  when prod is no, rows <= 0"]
    );
    let gap = LINKED.replace(
        "rule run when access is full",
        "rule run when access is full and rows > 0",
    );
    assert_eq!(
        problems(&gap),
        ["11: no rule decides `answer`\n  when prod is no, rows <= 0"]
    );
}

#[test]
fn a_diff_follows_a_change_into_later_decisions() {
    let new = LINKED.replace("then names", "then full").replace(
        "rule ask when can_open is yes and access is names",
        "rule ask when can_open is yes and access is names or prod is yes and rows is 1",
    );
    // `ask` now also applies next to `run`
    let new = new.replace("rule ask when", "rule ask overrides run when");
    let changes = diff(&load(LINKED).unwrap(), &load(&new).unwrap()).unwrap();
    assert_eq!(
        changes,
        [
            "access: names -> full\n    when prod is yes, rows <= 5",
            "answer: ask -> run\n    when prod is yes, rows <= 0 or rows from 2 to 5",
        ]
    );
}

#[test]
fn a_rule_cannot_ask_about_later_or_numeric_decisions() {
    let later = LINKED.replace(
        "rule big when rows > 5",
        "rule big when rows > 5 and answer is run",
    );
    assert!(problems(&later)[0].contains("`answer` is not a `given` input or an earlier decision"));
    let number = "feature f \"f\"\ngiven a: Int\ndecide x: Int\nrule one then a because \"1\"\n\
         decide y: Int\nrule two when x > 1 then x because \"2\"";
    let found = problems(number).join("\n");
    assert!(found.contains("cannot ask about `x`"), "{found}");
    assert!(found.contains("cannot use the decision `x`"), "{found}");
}

#[test]
fn a_result_that_cannot_happen_needs_no_rule() {
    // with `a` no, `access` is always none, so no rule covers `full` there
    compare(
        "feature f \"f\"\ngiven a: yes | no\ndecide access: full | none\n\
         rule one when a is yes then full because \"1\"\n\
         rule two when a is no then none because \"2\"\n\
         decide answer: run | refuse\n\
         rule three when a is yes then run because \"3\"\n\
         rule four when access is none then refuse because \"4\"",
    );
}

/// Names that JavaScript or the module itself needs, and options that TypeScript would narrow.
const SCRIPT: &str = "feature f \"f\"\ngiven a: x | y | z\ngiven b: x | y\n\
     decide delete: yes | no\n\
     rule one overrides two when a is x and b is y then yes because \"1\"\n\
     rule two when a is x or a is not z then no because \"2\"\n\
     rule three when a is z then no because \"3\"\n\
     decide input: low | high\n\
     rule four when delete is yes or (a is x and b is x) then high because \"4\"\n\
     rule five when delete is no and (a is not x or b is not x) then low because \"5\"\n\
     decide last: low | high\n\
     rule six when input is low and delete is not yes then low because \"6\"\n\
     rule seven when input is high then high because \"7\"\n\
     decide always: ok | not_ok\n\
     rule eight then ok because \"8\"";

#[test]
fn the_typescript_module_does_what_the_rules_say() {
    let f = load(SCRIPT).unwrap();
    let module = typescript(&f, "test").unwrap();
    // node can run TypeScript without a flag since 23.6
    let node = Command::new("node").arg("--version").output();
    let version = node.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let major = version.ok().and_then(|v| {
        v.trim_start_matches('v')
            .split('.')
            .next()?
            .parse::<u32>()
            .ok()
    });
    if major.is_none_or(|m| m < 24) {
        eprintln!("skipped: needs node 24 or newer");
        return;
    }
    let options = |i: usize| match &f.inputs[i].ty {
        Type::Choice(o) => o.clone(),
        _ => unreachable!(),
    };
    let mut main = String::from("import * as m from './module.ts';\nlet bad = 0;\n");
    let mut count = 0;
    for a in options(0) {
        for b in options(1) {
            let inputs = |n: &str| match n {
                "a" => Some(Val::Choice(a.clone())),
                "b" => Some(Val::Choice(b.clone())),
                _ => None,
            };
            for (d, call) in f
                .decisions
                .iter()
                .zip(["delete_", "input_", "last", "always"])
            {
                let Val::Choice(v) = find(&f.decisions, &inputs, &d.name) else {
                    unreachable!()
                };
                count += 1;
                main.push_str(&format!(
                    "if (m.{call}({{ a: '{a}', b: '{b}' }}) !== '{v}') bad++;\n"
                ));
            }
        }
    }
    assert_eq!(count, 24);
    main.push_str("process.exit(bad);\n");
    let dir = std::env::temp_dir().join(format!("fel-feature-ts-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("module.ts"), module).unwrap();
    std::fs::write(dir.join("main.ts"), main).unwrap();
    let ran = Command::new("node")
        .arg("main.ts")
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

#[test]
fn typescript_refuses_numbers() {
    let error = typescript(&load(BOOKING).unwrap(), "test").unwrap_err();
    assert!(error.contains("only support options"), "{error}");
}

const WORDS: &str = "words app \"Shared.\"\ntype Level: low | high\ntype Place: here | there\n";
const SHARED: &str = "feature f \"f\"\nuse app\ngiven before: Level\ngiven after: Level\n\
     given ready: yes | no\n\
     decide result: Level\n\
     rule rises when before is low and after is high and ready is yes then high because \"1\"\n\
     rule stays when before is high or after is low or ready is no then low because \"2\"";

fn shared(feature: &str, words: &str) -> Result<Feature, String> {
    let find = |name: &str| {
        assert_eq!(name, "app");
        load_words(words).map_err(|p| p[0].message.clone())
    };
    load_with(feature, &find).map_err(|p| format!("{}: {}", p[0].line, p[0].message))
}

#[test]
fn features_share_lists() {
    let f = shared(SHARED, WORDS).unwrap();
    let dir = std::env::temp_dir().join(format!("fel-feature-words-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("app.rs"),
        rust_words(&load_words(WORDS).unwrap(), "test"),
    )
    .unwrap();
    std::fs::write(dir.join("f.rs"), rust(&f, "test")).unwrap();
    // one type for both inputs and the result
    let main = "#![deny(warnings)]\npub mod app;\npub mod f;\nfn main() {\n    \
                use app::Level;\n    use f::{Ready, ResultInput};\n    \
                let go = |before, after, ready| ResultInput { before, after, ready }.result();\n    \
                let first: Level = go(Level::Low, Level::High, Ready::Yes);\n    \
                assert_eq!(first, Level::High);\n    \
                assert_eq!(go(first, Level::High, Ready::Yes), Level::Low);\n    \
                assert_eq!(go(Level::Low, Level::High, Ready::No), Level::Low);\n}\n";
    std::fs::write(dir.join("main.rs"), main).unwrap();
    let built = Command::new("rustc")
        .args(["--edition", "2021", "-o", "main", "main.rs"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let ran = Command::new(dir.join("main")).output();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    assert!(ran.unwrap().status.success());

    let script = typescript(&f, "test").unwrap();
    assert!(script.contains("import type { Level } from './app';\nexport type { Level };"));
    assert!(script.contains("  before: Level;\n  after: Level;\n  ready: Ready;"));
    assert!(script.contains("export function result(input: ResultInput): Level {"));
    let lists = typescript_words(&load_words(WORDS).unwrap(), "test");
    assert!(lists.contains("export type Level = 'low' | 'high';"));
}

#[test]
fn a_new_shared_option_must_be_decided_in_every_feature() {
    let words = WORDS.replace("low | high", "low | high | top");
    assert_eq!(
        shared(SHARED, &words).unwrap_err(),
        "6: no rule decides `result`\n  when before is low or top, after is top, ready is yes"
    );
}

#[test]
fn mistakes_in_shared_lists_are_reported() {
    for (from, to, expected) in [
        (
            "given after: Level",
            "given after: Levels",
            "4: there is no shared list `Levels`",
        ),
        (
            "given ready:",
            "given level: yes | no\ngiven ready:",
            "5: two types would get the name `Level`",
        ),
        ("Level", "Int", "2: nothing uses a list of `app`"),
    ] {
        let found = shared(&SHARED.replace(from, to), WORDS).unwrap_err();
        assert!(found.contains(expected), "{found}");
    }
    for (words, expected) in [
        ("words app \"a\"", "there are no lists"),
        (
            "words app \"a\" type Money: a | b",
            "`Money` already has a meaning",
        ),
        (
            "words app \"a\" type Copy: a | b",
            "`Copy` already has a meaning",
        ),
        (
            "words app \"a\" type A: a | a",
            "the option `a` is listed twice",
        ),
        (
            "words app \"a\" type A: a type A: b",
            "`A` is declared twice",
        ),
        (
            "words app \"a\" type a: a | b",
            "starts with a capital letter",
        ),
    ] {
        let found = load_words(words).unwrap_err()[0].message.clone();
        assert!(found.contains(expected), "{found}");
        assert!(shared(SHARED, words)
            .unwrap_err()
            .starts_with("2: cannot use `app`: "));
    }
    assert!(load(SHARED).unwrap_err()[0]
        .message
        .contains("cannot use `app`"));
}

#[test]
fn a_condition_can_list_options() {
    let rules = |one: &str, two: &str| {
        let text = format!(
            "feature f \"f\"\ngiven a: x | y | z\ngiven b: x | y\ngiven n: Int\ndecide out: low | high\n\
             rule one when {one} then high because \"1\"\n\
             rule two overrides one when {two} then low because \"2\""
        );
        load(&text).map_err(|p| p[0].message.clone())
    };
    let rest = "a is z or b is y or n > 3";
    let long = rules("(a is x or a is y) and b is x or a is z or b is y", rest).unwrap();
    // the list binds more tightly than `and`; a name before `is` or `>` starts a condition
    let short = rules("a is x or y and b is x or a is z or b is y", rest).unwrap();
    assert_eq!(diff(&long, &short).unwrap(), Vec::<String>::new());
    let gap = rules("a is x or y", "a is x and b is y and n > 3").unwrap_err();
    assert_eq!(gap, "no rule decides `out`\n  when a is z");
    assert!(rules("a is not x or y", rest)
        .unwrap_err()
        .starts_with("expected `is`"));
    assert!(rules("a is x or w", rest)
        .unwrap_err()
        .contains("`a` is `x`, `y` or `z`"));
}

#[test]
fn a_page_shows_rules_reasons_and_cases() {
    let text = "feature f \"One | two <b>.\"\n\
         given a: x | y | z \"Who asks\"\ngiven days: Int\n\
         decide pay_back: Money \"What the guest gets\"\n\
         rule late when days < 2 then 0.00 because \"Too | late\"\n\
         rule in_time when days >= 2 then 5.50 because \"Ok\"\n\
         rule best_client overrides late when a is x or y and (days is 1 or a is x) then 9.00 because \"<b>\"\n\
         rule same overrides in_time, best_client when a is x and days >= 2 then 9.00 because \"x\"\n\
         case \"a z in time\" when a is z, days is 3 then 5.50";
    let f = load(text).unwrap();
    assert_eq!(
        markdown(&f, "f.feature.fel"),
        "<!-- Compiled by `fel feature build` from f.feature.fel. Edit that file, not this page. -->\n\n\
         # F\n\nOne \\| two &lt;b>.\n\n## What is known\n\n\
         | Input | Values | Meaning |\n|---|---|---|\n\
         | a | x, y, z | Who asks |\n| days | a whole number |  |\n\n\
         ## Pay back\n\nWhat the guest gets\n\nPossible results: an amount.\n\n\
         | Rule | When | Result | Why |\n|---|---|---|---|\n\
         | Late | days <= 1 | 0.00 | Too \\| late |\n\
         | In time | days >= 2 | 5.50 | Ok |\n\
         | Best client (wins over: Late) | a is x or y and (days is 1 or a is x) | 9.00 | &lt;b> |\n\
         | Same (wins over: In time, Best client) | a is x and days >= 2 | 9.00 | x |\n\n\
         Confirmed cases:\n\n| Case | When | Result |\n|---|---|---|\n\
         | a z in time | a is z, days is 3 | 5.50 |\n"
    );
    let words = load_words("words app \"Shared.\" type Place: here | there \"Where\"").unwrap();
    assert!(markdown_words(&words, "app").ends_with("| Place | here, there | Where |\n"));
}

#[test]
fn a_page_explains_shared_lists() {
    let words = WORDS.replace("low | high", "low | high \"How much\"");
    let own = SHARED.replace("after: Level", "after: Level \"Later\"");
    let page = markdown(&shared(&own, &words).unwrap(), "f");
    assert!(page.contains("| before | low, high | How much |\n| after | low, high | Later |"));
}

const DOOR: &str = "feature door \"f\"\n\
    given card: valid | expired\ngiven time: Int\n\
    decide open: yes | no\n\
    rule expired when card is expired then no because \"x\"\n\
    rule valid when card is valid then yes because \"x\"\n\
    decide alarm: on | off\n\
    rule night when time >= 22 then on because \"x\"\n\
    rule day when time < 22 then off because \"x\"\n";

#[test]
fn a_never_that_happens_names_the_case_and_the_rules() {
    let bad = format!("{DOOR}never \"opens at night\" when open is yes and time > 22");
    assert_eq!(
        problems(&bad),
        [
            "10: never \"opens at night\": but it happens\n  when card is valid, time >= 23\n    \
          `open` is yes: the rule `valid` (line 6)"
        ]
    );
    let two = format!("{DOOR}never \"opens with the alarm on\" when alarm is on and open is yes");
    assert_eq!(
        problems(&two),
        [
            "10: never \"opens with the alarm on\": but it happens\n  when card is valid, time >= 22\n    \
          `open` is yes: the rule `valid` (line 6)\n    `alarm` is on: the rule `night` (line 8)"
        ]
    );
    let good =
        format!("{DOOR}never \"an expired card opens\" when card is expired and open is yes");
    assert!(load(&good).is_ok());
}

#[test]
fn a_never_that_checks_nothing_is_refused() {
    let one = |never: &str| problems(&format!("{DOOR}never \"x\" when {never}")).join("\n");
    assert!(one("open is yes and open is no").contains("contradicts itself"));
    assert!(one("open is yes and time > 5 and time < 3").contains("contradicts itself"));
    assert!(one("card is expired").contains("asks only about inputs"));
    assert!(one("door is yes").contains("`door` is not a `given` input"));
    assert!(one("open is maybe").contains("`open` is `yes` or `no`"));
    let twice = "never \"x\" when open is yes and card is expired\n".repeat(2);
    assert!(problems(&format!("{DOOR}{twice}"))[0].contains("there are two `never \"x\"`"));
    // it does not count as a use of an input
    let text = DOOR.replace("given time", "given vip: yes | no\ngiven time");
    let text = format!("{text}never \"x\" when vip is no and card is expired and open is yes");
    assert_eq!(problems(&text), ["3: no rule uses `vip`"]);
    // a gap is reported once, not again for every `never`
    let gap = DOOR.replace("time < 22", "time < 21");
    let gap = format!("{gap}never \"x\" when alarm is on and open is yes and card is expired");
    assert_eq!(
        problems(&gap),
        ["7: no rule decides `alarm`\n  when time is 21"]
    );
}

#[test]
fn a_page_and_a_diff_show_what_never_happens() {
    let with = |never: &str| load(&format!("{DOOR}{never}")).unwrap();
    let old = with("never \"an expired card opens\" when card is expired and open is yes");
    let page = markdown(&old, "f");
    assert!(page.contains("| an expired card opens | card is expired and open is yes |\n"));
    assert_eq!(diff(&old, &old).unwrap(), Vec::<String>::new());
    assert_eq!(
        diff(&old, &with("")).unwrap(),
        ["removed never \"an expired card opens\""]
    );
    assert_eq!(
        diff(&with(""), &old).unwrap(),
        ["new never \"an expired card opens\""]
    );
    let weaker =
        with("never \"an expired card opens\" when card is expired and time > 22 and open is yes");
    assert_eq!(
        diff(&old, &weaker).unwrap(),
        [
            "never \"an expired card opens\": when card is expired and open is yes -> \
          when card is expired and time >= 23 and open is yes"
        ]
    );
}

#[test]
fn a_rule_without_a_guard_is_found() {
    let found = |rest: &str| -> Vec<String> {
        let f = load(&small(&format!(
            "rule a when n >= 10 or vip is yes then high because \"1\"\n\
             rule b when n < 10 and vip is no then low because \"2\"\n{rest}"
        )));
        let found = guards(&f.unwrap());
        found
            .iter()
            .map(|p| format!("{}: {}", p.line, p.message))
            .collect()
    };
    let a = "5: nothing guards the rule `a`: `out` could be `low` instead of `high`";
    let b = "6: nothing guards the rule `b`: `out` could be `high` instead of `low`";
    assert_eq!(found(""), [a, b]);
    assert_eq!(found("case \"c\" when n is 1, vip is no then low"), [a]);
    let never = "never \"a vip waits\" when vip is yes and out is low";
    assert_eq!(found(never), [b]);
}

#[test]
fn a_calculation_needs_a_case_as_a_guard() {
    let text = "feature f \"f\"\ngiven n: Int\ndecide out: Int\nrule a then n * 2 because \"1\"\n";
    let found = guards(&load(text).unwrap());
    assert_eq!(
        found[0].message,
        "nothing guards the rule `a`: `out` could be `n * 2 + 1` instead of `n * 2`"
    );
    assert!(guards(&load(&format!("{text}case \"c\" when n is 3 then 6")).unwrap()).is_empty());
}

#[test]
fn an_option_that_only_the_module_has_does_not_compile() {
    let module = rust(&load(LINKED).unwrap(), "test");
    let builds = |name: &str, module: &str| {
        let dir = std::env::temp_dir().join(format!("fel-option-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("module.rs"), module).unwrap();
        let built = Command::new("rustc")
            .args(["--edition", "2021", "--crate-type", "lib", "module.rs"])
            .current_dir(&dir)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        built
    };
    assert!(builds("same", &module).status.success());
    for list in ["Prod", "Access"] {
        let more = module.replace(
            &format!("pub enum {list} {{\n"),
            &format!("pub enum {list} {{\n    Extra,\n"),
        );
        assert_ne!(more, module);
        let built = builds(list, &more);
        let errors = String::from_utf8_lossy(&built.stderr).into_owned();
        assert!(
            !built.status.success() && errors.contains("non-exhaustive patterns"),
            "{errors}"
        );
    }
}

const DOCUMENT: &str = "# Closing\n\nWhy we need this.\n\n```fel\nfeature f \"f\"\ngiven n: Int\ndecide out: low | high\n```\n\n\
    A case in this text is not a rule.\n\n~~~~ fel\n// big first\nrule a when n >= 10 then high because \"1\"\n~~~\n~~~~\n";

#[test]
fn the_blocks_of_a_document_are_one_feature_with_the_same_line_numbers() {
    let end = "```fel\nrule b when n < 9 then low because \"2\"\n```\n";
    let text = DOCUMENT.replace("~~~\n~~~~\n", "~~~~\n") + end;
    let rules = from_markdown(&text).unwrap();
    assert_eq!(rules.lines().count(), text.lines().count());
    assert_eq!(
        problems(&rules),
        ["8: no rule decides `out`\n  when n is 9"]
    );
    assert!(load(&rules.replace("n < 9", "n < 10")).is_ok());
}

#[test]
fn a_document_cannot_lose_or_hide_a_rule() {
    let wrong = |text: &str| -> Vec<String> {
        let all = from_markdown(text).expect_err("the document should have problems");
        all.iter()
            .map(|p| format!("{}: {}", p.line, p.message))
            .collect()
    };
    let block = "this looks like a rule, but the block is not marked as `fel`";
    let prose = "this looks like a rule, but it is not in a `fel` block";
    for (text, message) in [
        ("```fell\nnever \"x\"\n```", format!("2: {block}")),
        ("```\nrule a\n  when b is c\n```", format!("2: {block}")),
        ("case \"x\"", format!("1: {prose}")),
        ("> - rule a overrides b", format!("1: {prose}")),
        ("given a: yes | no", format!("1: {prose}")),
        (
            "<!-- old\n```fel\nnever \"x\"\n```\n-->",
            "2: this `fel` block is in an HTML comment, so readers do not see it".into(),
        ),
        (
            "text\n```fel\nnever \"x\"",
            "2: this block has no end".into(),
        ),
        (
            "Only text.",
            "1: there is no `fel` block in this document".into(),
        ),
        (
            "```fel\nwhen a is b\n```",
            "2: a `fel` block has to start with one of these words: \
             feature, use, given, decide, rule, case, never"
                .into(),
        ),
    ] {
        assert_eq!(wrong(text), [message], "{text}");
    }
    // sentences and other code are free
    for free in [
        "A rule of thumb.",
        "rule of thumb",
        "case by case",
        "given that",
        "```sh\nls\n```",
        "<!-- note -->",
    ] {
        assert!(
            from_markdown(&format!("{free}\n\n```fel\nfeature f \"f\"\n```")).is_ok(),
            "{free}"
        );
    }
}
