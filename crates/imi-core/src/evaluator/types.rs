use super::value::{ImiArray, Value};
use crate::ast::Type;
use std::rc::Rc;

/// the flat name of a value's type, any array just says "array".
/// keep in sync with value_type_name below, which reports the element type too
pub fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Str(_) => "str",
        Value::Bool(_) => "bool",
        Value::Array(_) => "array",
        Value::Void => "void",
        Value::Uninitialized => "uninitialized",
    }
}

/// like type_name, but arrays report their element type, for example: `"array[int]"`.
/// two functions instead of one because not every caller has an infallible
/// array type to report (an untyped empty literal like `[]` has no element type yet)
pub(super) fn value_type_name(v: &Value) -> String {
    match v {
        Value::Array(arr) => match &arr.elem {
            Some(elem) => format!("array[{}]", elem),
            None => "array".to_string(),
        },
        other => type_name(other).to_string(),
    }
}

/// exact type matching, and it never coerces any type.
/// int -> float happens through coerce_value_to_type, not here
///
/// arrays know their own element type, so matching one is a comparison of two types,
/// not a walk over the elements (huge performance gain here).
/// the only exception is an untyped empty literal (elem == None):
/// those are checked structurally, which is cheap because they contain nothing but more empty literals
pub fn value_matches_type(v: &Value, t: &Type) -> bool {
    match (v, t) {
        (Value::Int(_), Type::Int) => true,
        (Value::Float(_), Type::Float) => true,
        (Value::Str(_), Type::Str) => true,
        (Value::Bool(_), Type::Bool) => true,
        (Value::Array(arr), Type::Array(inner)) => match &arr.elem {
            Some(elem) => elem == inner.as_ref(),
            None => arr.items.iter().all(|item| value_matches_type(item, inner)),
        },
        _ => false,
    }
}

/// takes a value as input and returns its matching type.
/// this function is helpful for declarations like `let x = 5;`
/// where `x` was declared without a type.
/// imi infers the type for x from the value it was initialized with
///
/// it can fail tho: an untyped empty array literal has no element type to infer (that's what the
/// error down there is for), and neither void nor an uninitialized value has a type
pub(super) fn infer_type(v: &Value) -> Result<Type, String> {
    match v {
        Value::Int(_) => Ok(Type::Int),
        Value::Float(_) => Ok(Type::Float),
        Value::Str(_) => Ok(Type::Str),
        Value::Bool(_) => Ok(Type::Bool),
        Value::Array(arr) => match &arr.elem {
            Some(elem) => Ok(Type::Array(Box::new(elem.clone()))),
            None => Err("Cannot infer the element type of an empty array literal. Give it an explicit type, e.g. 'var x: array[int] = [];'"
                .to_string()),
        },
        Value::Void => Err(
            "Cannot assign a void value to a variable. This call doesn't produce a usable value."
                .to_string(),
        ),
        Value::Uninitialized => Err("Cannot infer the type of an uninitialized value.".to_string()),
    }
}

/// builds an array literal's value out of its already-evaluated elements, or reports the index of the
/// element that broke homogeneity together with the error message.
///
/// the order of the steps is the following:
/// 1. promotion runs BEFORE the same-type check on purpose: this is what lets `[1, 2.0]` coerce to
///    `array[float]` and pass, while `[1, "a"]` still errors. swapping them would break mixed int/float arrays
/// 2. the reference type comes from the first element whose type CAN be inferred. untyped empty sub-arrays
///    are skipped because they fit any array type, which is what makes `[[1], []]` legal
/// 3. every element must match it. untyped empty sub-arrays get the reference type on the way, so in
///    `[[1], []]` the `[]` becomes an `array[int]` too
pub(super) fn build_array(mut values: Vec<Value>) -> Result<Value, (usize, String)> {
    if values.iter().any(value_contains_float) {
        for v in values.iter_mut() {
            promote_ints_to_floats(v);
        }
    }

    let elem = values.iter().find_map(|v| infer_type(v).ok());
    if let Some(expected) = &elem {
        for (i, v) in values.iter_mut().enumerate() {
            coerce_value_to_type_in_place(v, expected);
            if !value_matches_type(v, expected) {
                return Err((
                    i,
                    format!(
                        "Array elements must have the same type, found {} and {}.",
                        expected,
                        value_type_name(v)
                    ),
                ));
            }
        }
    }

    Ok(Value::Array(Rc::new(ImiArray {
        elem,
        items: values,
    })))
}

/// whether a value is (or holds, at any depth) a float. arrays answer from their element type,
/// so a big `array[array[float]]` doesn't get walked just to find out
fn value_contains_float(v: &Value) -> bool {
    match v {
        Value::Float(_) => true,
        Value::Array(arr) => arr.elem.as_ref().is_some_and(type_contains_float),
        _ => false,
    }
}

fn type_contains_float(t: &Type) -> bool {
    match t {
        Type::Float => true,
        Type::Array(inner) => type_contains_float(inner),
        _ => false,
    }
}

/// `t` with every int inside it replaced by float
fn floatify(t: &Type) -> Type {
    match t {
        Type::Int => Type::Float,
        Type::Array(inner) => Type::Array(Box::new(floatify(inner))),
        // yeah, ik, `.clone()`. I'm so evil
        other => other.clone(),
    }
}

/// turns every int in a value into a float, at any depth, for mixed array literals like `[[1, 2], [3.0]]`.
///
/// this mutates in place, which needs exclusive access to the arrays involved.
/// if no one else is owning the data, we simply modify it, fine.
/// if there are more owners (say, the element came from a variable), `Rc::make_mut` clones it first,
/// leaving the original value unchanged. coercing an array somebody else still owns would break value semantics
fn promote_ints_to_floats(v: &mut Value) {
    match v {
        Value::Int(n) => *v = Value::Float(*n as f64),
        Value::Array(arr) => {
            // nothing to promote, and skipping these avoids a pointless clone of a shared array
            if arr.elem.as_ref().is_some_and(|t| floatify(t) == *t) {
                return;
            }
            let arr = Rc::make_mut(arr);
            for item in arr.items.iter_mut() {
                promote_ints_to_floats(item);
            }
            arr.elem = arr.elem.as_ref().map(floatify);
        }
        _ => {}
    }
}

/// imi's ONLY implicit conversion: int -> float, applied recursively through
/// arrays. everything else is exact. nothing ever converts float -> int (for now).
///
/// importantly, this function does NOT clone an Rc-backed array just because it was
/// asked to "coerce" it. if the value already matches the target type, the Rc is kept
/// as-is. copy-on-write only kicks in when an int actually has to become a float,
/// which is the whole point of using Rc in the first place.
///
/// it is also where an untyped empty literal (`[]`) receives its element type
pub fn coerce_value_to_type(mut v: Value, t: &Type) -> Value {
    coerce_value_to_type_in_place(&mut v, t);
    v
}

/// true only when int -> float promotion turns a `from` into a `to`.
/// it answers from the types alone, so deciding not to touch an array costs nothing
fn needs_coercion(from: &Type, to: &Type) -> bool {
    match (from, to) {
        (Type::Int, Type::Float) => true,
        (Type::Array(a), Type::Array(b)) => needs_coercion(a, b),
        _ => false,
    }
}

fn coerce_value_to_type_in_place(v: &mut Value, t: &Type) {
    match (&mut *v, t) {
        (Value::Int(n), Type::Float) => {
            let n = *n;
            *v = Value::Float(n as f64);
        }
        (Value::Array(arr), Type::Array(inner)) => match &arr.elem {
            Some(elem) => {
                if !needs_coercion(elem, inner) {
                    return;
                }
                let arr = Rc::make_mut(arr);
                for item in arr.items.iter_mut() {
                    coerce_value_to_type_in_place(item, inner);
                }
                arr.elem = Some((**inner).clone());
            }
            // an untyped literal: its (empty) children get typed first, then the literal itself,
            // as long as everything in it really fits. if it doesn't, it stays untyped and the
            // caller's value_matches_type check reports the mismatch
            None => {
                let arr = Rc::make_mut(arr);
                for item in arr.items.iter_mut() {
                    coerce_value_to_type_in_place(item, inner);
                }
                if arr.items.iter().all(|item| value_matches_type(item, inner)) {
                    arr.elem = Some((**inner).clone());
                }
            }
        },
        _ => {}
    }
}
