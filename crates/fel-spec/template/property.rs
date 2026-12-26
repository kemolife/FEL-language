
use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseError, TestError, TestRng, TestRunner};
use std::sync::atomic::{AtomicUsize, Ordering};

const RANDOM_CASES: u32 = 256;

/// How often an invariant has called the function.
static CALLS: AtomicUsize = AtomicUsize::new(0);

fn counted<T>(value: T) -> T {
    CALLS.fetch_add(1, Ordering::Relaxed);
    value
}

/// Checks the edge cases first, then random inputs, and shrinks a failing one.
fn invariant<S: Strategy>(
    line: usize,
    edges: Vec<S::Value>,
    inputs: S,
    show: impl Fn(&S::Value) -> String,
    check: impl Fn(&S::Value) -> Outcome,
) {
    println!("run {line}");
    CALLS.store(0, Ordering::Relaxed);
    let check = |v: &S::Value| {
        catch_unwind(AssertUnwindSafe(|| check(v))).unwrap_or_else(|p| Err(panic_message(p)))
    };
    let failed = |v: &S::Value| {
        let why = check(v).err().unwrap_or_default();
        Err(format!("for {}: {why}", show(v)))
    };
    if let Some(v) = edges.iter().find(|v| check(v).is_err()) {
        return report(line, failed(v));
    }
    let config = Config {
        cases: RANDOM_CASES,
        failure_persistence: None,
        ..Config::default()
    };
    // A fixed seed, so that the same module always gets the same result.
    let mut runner = TestRunner::new_with_rng(config, TestRng::deterministic_rng(Default::default()));
    let result = runner.run(&inputs, |v| check(&v).map_err(TestCaseError::fail));
    let outcome = match result {
        Err(TestError::Fail(_, v)) => failed(&v),
        Err(TestError::Abort(reason)) => Err(format!("cannot generate inputs: {reason}")),
        Ok(()) if CALLS.load(Ordering::Relaxed) == 0 => {
            Err("no generated input reached the function; the conditions are too narrow".into())
        }
        Ok(()) => Ok(()),
    };
    report(line, outcome);
}

/// Inputs for one spec type.
trait Input: Sized + Clone + std::fmt::Debug + 'static {
    /// Always checked, simplest first.
    fn edges() -> Vec<Self>;
    fn random() -> BoxedStrategy<Self>;
}

impl Input for i64 {
    fn edges() -> Vec<i64> {
        vec![0, 1, -1, 2, i64::MAX, i64::MIN]
    }

    fn random() -> BoxedStrategy<i64> {
        prop_oneof![3 => -100i64..=100, 1 => any::<i64>()].boxed()
    }
}

impl Input for f64 {
    fn edges() -> Vec<f64> {
        vec![0.0, 1.0, -1.0, 0.1, 1e-9, 1e15, -1e15]
    }

    fn random() -> BoxedStrategy<f64> {
        prop_oneof![-100.0..100.0, -1e9..1e9].boxed()
    }
}

impl Input for bool {
    fn edges() -> Vec<bool> {
        vec![false, true]
    }

    fn random() -> BoxedStrategy<bool> {
        any::<bool>().boxed()
    }
}

impl Input for String {
    fn edges() -> Vec<String> {
        let long = "a".repeat(200);
        let edges = ["", "a", "A", "0", " ", "-", " a ", "a--b", "é", "ß", "日本", "\n", "\0", &long];
        edges.map(String::from).to_vec()
    }

    fn random() -> BoxedStrategy<String> {
        let any = proptest::collection::vec(any::<char>(), 0..=20);
        let ascii = proptest::collection::vec(proptest::char::range(' ', '~'), 0..=20);
        let few = proptest::collection::vec(proptest::sample::select(vec!['a', 'B', '1', ' ', '-']), 0..=20);
        prop_oneof![any, ascii, few]
            .prop_map(|chars| chars.into_iter().collect())
            .boxed()
    }
}

impl<T: Input> Input for Vec<T> {
    fn edges() -> Vec<Vec<T>> {
        let items = T::edges();
        let mut edges = vec![Vec::new()];
        edges.extend(items.iter().map(|i| vec![i.clone()]));
        edges.push(vec![items[1].clone(); 2]);
        edges.push(items);
        edges
    }

    /// Lists have 0 to 20 items. About one in ten has at most one.
    fn random() -> BoxedStrategy<Vec<T>> {
        proptest::collection::vec(T::random(), 0..=20).boxed()
    }
}
