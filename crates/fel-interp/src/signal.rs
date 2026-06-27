use crate::value::Value;

/// Control-flow signals raised during evaluation.
#[derive(Debug, PartialEq)]
pub enum Signal {
    /// Runtime error with message.
    Error(String),
    /// `return` statement carrying its value.
    Return(Value),
    /// `break` statement.
    Break,
    /// `continue` statement.
    Continue,
}

/// Every evaluator function returns either a `Value` or a `Signal`.
pub type EvalResult = Result<Value, Signal>;
