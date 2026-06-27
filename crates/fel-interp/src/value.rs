use std::cell::RefCell;
use std::rc::Rc;

use indexmap::IndexMap;

use crate::display::format_float;
use crate::env::Env;
use crate::generator::GenFactory;
use crate::signal::EvalResult;

// ── HashKey ───────────────────────────────────────────────────────────────────

/// The subset of `Value` types that may be used as hash map keys.
/// Mirrors PHP `hashKey()` strings: `int:<n>`, `str:<s>`, `bool:<0|1>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum HashKey {
    Int(i64),
    Str(String),
    Bool(bool),
}

// ── Supporting structs ────────────────────────────────────────────────────────

/// A user-defined function (closure over its defining environment).
#[derive(Debug, Clone)]
pub struct FuncObj {
    pub params: Vec<String>,
    pub body: Rc<fel_ast::Block>,
    pub env: Env,
}

/// A built-in function exposed to the FEL runtime.
#[derive(Debug, Clone)]
pub struct BuiltinObj {
    pub name: String,
    pub func: fn(Vec<Value>) -> EvalResult,
}

/// A struct *type* (the definition, not an instance).
/// Methods are added after initial definition, hence `RefCell`.
/// Each method is stored as `(recv_var, Value::Function(...))`.
#[derive(Debug, Clone)]
pub struct StructTypeObj {
    pub name: String,
    pub fields: Vec<String>,
    pub methods: RefCell<IndexMap<String, (String, Value)>>,
}

/// A live instance of a struct.
#[derive(Debug, Clone)]
pub struct StructInstanceObj {
    pub ty: Rc<StructTypeObj>,
    pub fields: IndexMap<String, Value>,
}

/// An interface definition.
#[derive(Debug, Clone)]
pub struct InterfaceObj {
    pub name: String,
    pub methods: Vec<String>,
}

// ── Value ─────────────────────────────────────────────────────────────────────

/// The runtime value type for the FEL interpreter.
#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Float(f64),
    Str(Rc<str>),
    Bool(bool),
    Null,
    Array(Rc<RefCell<Vec<Value>>>),
    Hash(Rc<RefCell<IndexMap<HashKey, Value>>>),
    Function(Rc<FuncObj>),
    Builtin(Rc<BuiltinObj>),
    StructType(Rc<StructTypeObj>),
    StructInstance(Rc<RefCell<StructInstanceObj>>),
    Interface(Rc<InterfaceObj>),
    /// A lazy generator factory.  Re-iterable: each `for-in` / `take` /
    /// `to_array` call creates a fresh `GenIter` via `GenFactory::make_iter`.
    Generator(Rc<GenFactory>),
}

impl Value {
    // ── Helpers ───────────────────────────────────────────────────────────────

    /// Convenience constructor: wrap a `Vec<Value>` in the shared interior.
    pub fn array(v: Vec<Value>) -> Value {
        Value::Array(Rc::new(RefCell::new(v)))
    }

    /// Return the `HashKey` for this value, if it is hashable.
    /// `Int`, `Str`, and `Bool` are hashable; all others return `None`.
    pub fn hash_key(&self) -> Option<HashKey> {
        match self {
            Value::Int(n) => Some(HashKey::Int(*n)),
            Value::Str(s) => Some(HashKey::Str(s.to_string())),
            Value::Bool(b) => Some(HashKey::Bool(*b)),
            _ => None,
        }
    }

    /// Return a human-readable representation of the value, mirroring each
    /// PHP `*Object::inspect()` method exactly.
    pub fn inspect(&self) -> String {
        match self {
            Value::Int(n) => n.to_string(),
            Value::Float(f) => format_float(*f),
            Value::Str(s) => s.to_string(),
            Value::Bool(b) => {
                if *b {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            Value::Null => "null".to_string(),

            Value::Array(rc) => {
                let els: Vec<String> = rc.borrow().iter().map(|e| e.inspect()).collect();
                format!("[{}]", els.join(", "))
            }

            Value::Hash(rc) => {
                let parts: Vec<String> = rc
                    .borrow()
                    .iter()
                    .map(|(k, v)| {
                        let ks = match k {
                            HashKey::Int(n) => n.to_string(),
                            HashKey::Str(s) => s.clone(),
                            HashKey::Bool(b) => {
                                if *b {
                                    "true".to_string()
                                } else {
                                    "false".to_string()
                                }
                            }
                        };
                        format!("{}: {}", ks, v.inspect())
                    })
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }

            Value::StructInstance(rc) => {
                let inst = rc.borrow();
                let parts: Vec<String> = inst
                    .fields
                    .iter()
                    .map(|(name, val)| format!("{}: {}", name, val.inspect()))
                    .collect();
                format!("{}{{{}}}", inst.ty.name, parts.join(", "))
            }

            Value::StructType(rc) => {
                format!("struct {} {{ {} }}", rc.name, rc.fields.join(", "))
            }

            Value::Interface(rc) => {
                format!("interface {} {{ {} }}", rc.name, rc.methods.join(", "))
            }

            Value::Function(rc) => {
                let params = rc.params.join(", ");
                format!("fn({}) {{\n...\n}}", params)
            }

            Value::Builtin(rc) => {
                format!("builtin: {}", rc.name)
            }

            Value::Generator(_) => "<generator>".to_string(),
        }
    }

    /// Return the type name string for this value, mirroring PHP's
    /// `ObjectType` enum variants.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "INTEGER",
            Value::Float(_) => "FLOAT",
            Value::Str(_) => "STRING",
            Value::Bool(_) => "BOOLEAN",
            Value::Null => "NULL",
            Value::Array(_) => "ARRAY",
            Value::Hash(_) => "HASH",
            Value::Function(_) => "FUNCTION",
            Value::Builtin(_) => "BUILTIN",
            Value::StructType(_) => "STRUCT",
            Value::StructInstance(_) => "STRUCT_INSTANCE",
            Value::Interface(_) => "INTERFACE",
            Value::Generator(_) => "GENERATOR",
        }
    }
}

// ── PartialEq ─────────────────────────────────────────────────────────────────
//
// Primitives (Int/Float/Str/Bool/Null) and containers (Array/Hash) use
// structural equality.  Reference types (Function/Builtin/StructType/
// StructInstance/Interface) use pointer identity — matching the semantics
// expected from Rc-wrapped values.

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Null, Value::Null) => true,

            (Value::Array(a), Value::Array(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                *a.borrow() == *b.borrow()
            }
            (Value::Hash(a), Value::Hash(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                *a.borrow() == *b.borrow()
            }

            // Reference types: identity equality
            (Value::Function(a), Value::Function(b)) => Rc::ptr_eq(a, b),
            (Value::Builtin(a), Value::Builtin(b)) => Rc::ptr_eq(a, b),
            (Value::StructType(a), Value::StructType(b)) => Rc::ptr_eq(a, b),
            (Value::StructInstance(a), Value::StructInstance(b)) => Rc::ptr_eq(a, b),
            (Value::Interface(a), Value::Interface(b)) => Rc::ptr_eq(a, b),
            (Value::Generator(a), Value::Generator(b)) => Rc::ptr_eq(a, b),

            _ => false,
        }
    }
}

// ── HashMap structural equality for Value ────────────────────────────────────
// `IndexMap<HashKey, Value>` requires Value: PartialEq (already implemented
// above) so the Hash(…) arm works correctly.
