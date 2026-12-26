
use std::panic::{catch_unwind, AssertUnwindSafe};

type Outcome = Result<(), String>;

fn quiet_panics() {
    std::panic::set_hook(Box::new(|_| {}));
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    let text = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default();
    format!("panicked: {text}")
}

fn report(line: usize, outcome: Outcome) {
    match outcome {
        Ok(()) => println!("ok {line}"),
        Err(message) => println!("fail {line} {}", message.replace('\n', " ")),
    }
}

fn example(line: usize, check: impl Fn() -> Outcome) {
    println!("run {line}");
    let outcome = catch_unwind(AssertUnwindSafe(check));
    report(line, outcome.unwrap_or_else(|p| Err(panic_message(p))));
}

fn equal<T: Same + std::fmt::Debug>(left: T, right: T) -> Outcome {
    if left.same(&right) {
        Ok(())
    } else {
        Err(format!("the left side is {left:?}, the right side is {right:?}"))
    }
}

fn holds(value: bool) -> Outcome {
    if value {
        Ok(())
    } else {
        Err("the expression is false".to_string())
    }
}

trait Same {
    fn same(&self, other: &Self) -> bool;
}

impl Same for f64 {
    fn same(&self, other: &f64) -> bool {
        let scale = self.abs().max(other.abs()).max(1.0);
        self == other || (self - other).abs() <= 1e-9 * scale && scale.is_finite()
    }
}

macro_rules! same_exactly {
    ($($t:ty),*) => { $(impl Same for $t {
        fn same(&self, other: &$t) -> bool { self == other }
    })* };
}
same_exactly!(i64, bool, String);

impl<T: Same> Same for Vec<T> {
    fn same(&self, other: &Vec<T>) -> bool {
        self.len() == other.len() && self.iter().zip(other).all(|(a, b)| a.same(b))
    }
}

trait Length {
    fn length(&self) -> i64;
}

impl Length for String {
    fn length(&self) -> i64 {
        self.chars().count() as i64
    }
}

impl<T> Length for Vec<T> {
    fn length(&self) -> i64 {
        self.len() as i64
    }
}

fn concat(a: String, b: String) -> String {
    a + &b
}

fn in_spec<T>(value: Option<T>) -> T {
    value.expect("integer overflow or division by zero in the spec expression")
}

fn int_add(a: i64, b: i64) -> i64 {
    in_spec(a.checked_add(b))
}

fn int_sub(a: i64, b: i64) -> i64 {
    in_spec(a.checked_sub(b))
}

fn int_mul(a: i64, b: i64) -> i64 {
    in_spec(a.checked_mul(b))
}

fn int_div(a: i64, b: i64) -> i64 {
    in_spec(a.checked_div(b))
}

fn int_rem(a: i64, b: i64) -> i64 {
    in_spec(a.checked_rem(b))
}

fn float_div(a: f64, b: f64) -> f64 {
    in_spec((b != 0.0).then(|| a / b))
}

fn float_rem(a: f64, b: f64) -> f64 {
    in_spec((b != 0.0).then(|| a % b))
}
