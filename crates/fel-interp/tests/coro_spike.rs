// Locks the corosensei API used by the generator driver.
use corosensei::{Coroutine, CoroutineResult};

#[test]
fn coroutine_yields_then_returns() {
    // Yields 1,2,3 then returns. Resume input is () here.
    let mut co: Coroutine<(), i32, ()> = Coroutine::new(|yielder, _input: ()| {
        for i in 1..=3 {
            yielder.suspend(i);
        }
    });

    let mut got = Vec::new();
    while let CoroutineResult::Yield(v) = co.resume(()) {
        got.push(v);
    }
    assert_eq!(got, vec![1, 2, 3]);
}
