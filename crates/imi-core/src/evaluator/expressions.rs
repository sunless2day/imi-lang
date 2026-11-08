use super::{
    Interpreter,
    types::{build_array, type_name, value_type_name},
    value::{ImiArray, ImiStr, Value, as_f64},
};
use crate::{
    LangError,
    ast::{BinaryOp, Expr, ExprNode, Literal, Type, UnaryOp},
    environment::Environment,
};
use std::rc::Rc;

impl Interpreter {
    pub(super) fn eval(
        &mut self,
        expr: &ExprNode,
        env: &mut Environment,
    ) -> Result<Value, LangError> {
        match &expr.node {
            Expr::Literal(lit) => self.eval_literal(lit, env),
            // the resolver's job is done past this point, so `slot` is safe to access.
            // plus, it provides better performance since we avoid hashing, walking through scopes, etc
            Expr::Variable(var) => match &env.get(var.slot).value {
                Value::Uninitialized => Err(expr.error(format!(
                    "Variable '{}' used before being assigned a value.",
                    var.name
                ))),
                v => Ok(v.clone()),
            },
            Expr::Unary(op, operand) => self.eval_unary(*op, operand, env),
            Expr::Binary { left, op, right } => self.eval_binary(left, *op, right, env),
            Expr::Call(f, args) => self.eval_call(f, args, env, expr),
            Expr::Index(target, index) => self.eval_index(target, index, env),
            Expr::MethodCall {
                target,
                method,
                args,
            } => self.eval_method_call(target, method, args, env),
        }
    }

    fn eval_literal(&mut self, lit: &Literal, env: &mut Environment) -> Result<Value, LangError> {
        match lit {
            Literal::Int(n) => Ok(Value::Int(*n)),
            Literal::Float(f) => Ok(Value::Float(*f)),
            // the parser already built the Rc<ImiStr>, so a string literal costs us a refcount bump
            // instead of a fresh heap allocation every time it's evaluated (imagine `s[i] == ","` in a loop)
            Literal::Str(s) => Ok(Value::Str(Rc::clone(s))),
            Literal::Bool(b) => Ok(Value::Bool(*b)),
            Literal::Array(elements) => {
                let mut values = Vec::with_capacity(elements.len());
                for e in elements {
                    values.push(self.eval(e, env)?);
                }

                // void is checked first because it has no type, so the homogeneity check would just skip over it
                if let Some(i) = values.iter().position(|v| matches!(v, Value::Void)) {
                    return Err(elements[i].error(
                        "Array elements cannot be void. This call doesn't produce a usable value.",
                    ));
                }

                // promotion, inference and the same-type check all live in build_array
                build_array(values).map_err(|(i, msg)| elements[i].error(msg))
            }
        }
    }

    fn eval_unary(
        &mut self,
        op: UnaryOp,
        operand: &ExprNode,
        env: &mut Environment,
    ) -> Result<Value, LangError> {
        let val = self.eval(operand, env)?;
        match (op, val) {
            (UnaryOp::Neg, Value::Int(n)) => n.checked_neg().map(Value::Int).ok_or_else(|| {
                operand.error(format!(
                    "Integer overflow: -({}) cannot be represented as int.",
                    n
                ))
            }),
            (UnaryOp::Neg, Value::Float(f)) => Ok(Value::Float(-f)),
            (UnaryOp::Neg, other) => Err(operand.error(format!(
                "Cannot negate a value of type {}.",
                type_name(&other)
            ))),
            (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
            (UnaryOp::Not, other) => {
                Err(operand.error(format!("'not' requires bool, found {}.", type_name(&other))))
            }
        }
    }

    fn eval_binary(
        &mut self,
        l: &ExprNode,
        op: BinaryOp,
        r: &ExprNode,
        env: &mut Environment,
    ) -> Result<Value, LangError> {
        // short-circuiting: we stop performing unnecessary computation if the end result is predictable.
        // the right operand is only evaluated when the left one isn't definitive.
        // but the left operand is always evaluated (it has to be)
        // `true or false` short-circuits because the left operand already makes the whole expression return true,
        // so computing the right operand won't make a difference.
        // `true and false`: since the left operand `true` can't determine the value of the whole expression,
        // the right operand must be evaluated
        if matches!(op, BinaryOp::And) {
            return match self.eval(l, env)? {
                Value::Bool(false) => Ok(Value::Bool(false)),
                Value::Bool(true) => match self.eval(r, env)? {
                    Value::Bool(b) => Ok(Value::Bool(b)),
                    other => {
                        Err(r.error(format!("'and' requires bool, found {}.", type_name(&other))))
                    }
                },
                other => Err(l.error(format!("'and' requires bool, found {}.", type_name(&other)))),
            };
        }
        if matches!(op, BinaryOp::Or) {
            return match self.eval(l, env)? {
                Value::Bool(true) => Ok(Value::Bool(true)),
                Value::Bool(false) => match self.eval(r, env)? {
                    Value::Bool(b) => Ok(Value::Bool(b)),
                    other => {
                        Err(r.error(format!("'or' requires bool, found {}.", type_name(&other))))
                    }
                },
                other => Err(l.error(format!("'or' requires bool, found {}.", type_name(&other)))),
            };
        }

        let left = self.eval(l, env)?;
        let right = self.eval(r, env)?;

        use BinaryOp::*;

        // errors normally point at the left operand (which is also where the whole expression starts),
        // but for `x / 0` the culprit is clearly the zero, so the caret should point there to avoid confusion
        let blame_right = matches!(op, Div | Mod)
            && matches!(left, Value::Int(_) | Value::Float(_))
            && (matches!(right, Value::Int(0)) || matches!(right, Value::Float(f) if f == 0.0));

        match op {
            Add | Sub | Mul | Div | Pow | Mod => self
                .eval_arithmetic(op, left, right)
                .map_err(|e| if blame_right { r.error(e) } else { l.error(e) }),
            Eq | NotEq | Lt | Gt | LtEq | GtEq => self
                .eval_comparison(op, left, right)
                .map_err(|e| l.error(e)),
            And | Or => Err(l.error(
                "Internal evaluator error: logical operator reached ordinary binary evaluation.",
            )),
        }
    }

    /// just an arithmetic helper that: takes values, returns a value or a plain error String.
    /// integer arithmetic stays checked all the way through, including negation/division edge cases,
    /// so bad imi arithmetic becomes a LangError instead of a Rust panic.
    pub(super) fn eval_arithmetic(
        &self,
        op: BinaryOp,
        left: Value,
        right: Value,
    ) -> Result<Value, String> {
        use BinaryOp::*;

        // str + str concatenates str + anything-else is rejected
        // (no implicit int-to-str, I implemented `format` for that)
        if let Add = op {
            if let (Value::Str(_), Value::Str(_)) = (&left, &right) {
                let (Value::Str(mut a), Value::Str(b)) = (left, right) else {
                    unreachable!("both operands were just matched as str");
                };
                // if nobody else holds the left string (which is what compound assignment arranges
                // for `s += x`), it's appended to in place. otherwise both are copied into a new one
                return Ok(Value::Str(match Rc::get_mut(&mut a) {
                    Some(owned) => {
                        owned.push_str(&b);
                        a
                    }
                    None => Rc::new(ImiStr::concat(&a, &b)),
                }));
            }
            if matches!(left, Value::Str(_)) || matches!(right, Value::Str(_)) {
                return Err(format!(
                    "Cannot add {} and {}.",
                    type_name(&left),
                    type_name(&right)
                ));
            }
        }

        match (&left, &right) {
            // int/int stays int. every operation here is guarded because i64 has a
            // slightly evil edge case beyond the obvious +/* overflow: i64::MIN / -1
            // cannot be represented. Rust also panics on i64::MIN % -1 even though the
            // mathematical remainder is simply 0, so the integer helper handles that too.
            (Value::Int(a), Value::Int(b)) => self.eval_int_arithmetic(op, *a, *b).map(Value::Int),

            // if either operand is a float, both take the float path.
            // this is imi's normal mixed numeric behavior.
            (Value::Int(_), Value::Float(_))
            | (Value::Float(_), Value::Int(_))
            | (Value::Float(_), Value::Float(_)) => {
                let a = as_f64(&left)?;
                let b = as_f64(&right)?;

                let result = match op {
                    Add => a + b,
                    Sub => a - b,
                    Mul => a * b,
                    Div => {
                        if b == 0.0 {
                            return Err("Division by zero is not allowed.".to_string());
                        }
                        a / b
                    }
                    Mod => {
                        if b == 0.0 {
                            return Err("Modulo by zero is not allowed.".to_string());
                        }
                        a % b
                    }
                    Pow => a.powf(b),
                    _ => {
                        return Err("Internal evaluator error: non-arithmetic operator reached arithmetic evaluation."
                            .to_string());
                    }
                };

                // floats in imi are always finite: an overflow to infinity, or a NaN like (-8.0) ^ 0.5,
                // is an error, the same way 1.0 / 0.0 is
                if !result.is_finite() {
                    return Err(format!(
                        "The result of {} {} {} is not a finite number.",
                        a, op, b
                    ));
                }
                Ok(Value::Float(result))
            }

            _ => Err(format!(
                "Cannot apply arithmetic to {} and {}.",
                type_name(&left),
                type_name(&right)
            )),
        }
    }

    /// integer-only arithmetic lives here so every i64 operation follows the same
    /// checked-overflow policy instead of some operations accidentally using Rust's
    /// panic/wrapping behavior.
    fn eval_int_arithmetic(&self, op: BinaryOp, a: i64, b: i64) -> Result<i64, String> {
        use BinaryOp::*;

        let overflow = || {
            format!(
                "Integer overflow: {} {} {} cannot be represented as int.",
                a, op, b
            )
        };

        match op {
            Add => a.checked_add(b).ok_or_else(overflow),
            Sub => a.checked_sub(b).ok_or_else(overflow),
            Mul => a.checked_mul(b).ok_or_else(overflow),
            Div => {
                if b == 0 {
                    return Err("Division by zero is not allowed.".to_string());
                }
                a.checked_div(b).ok_or_else(overflow)
            }
            Mod => {
                if b == 0 {
                    return Err("Modulo by zero is not allowed.".to_string());
                }
                // Rust treats MIN % -1 as an overflow panic because the paired division overflows,
                // but imi only needs the remainder here, which is exactly 0.
                if a == i64::MIN && b == -1 {
                    return Ok(0);
                }
                Ok(a % b)
            }
            Pow => {
                if b < 0 {
                    return Err(
                        "Integer exponent must be non-negative. Use floats for negative exponents."
                            .to_string(),
                    );
                }

                // checked_pow wants u32. an exponent beyond that only has a representable result
                // for bases 0, 1 and -1. any other base overflows long before, so that's the error
                let Ok(exp) = u32::try_from(b) else {
                    return match a {
                        0 => Ok(0),
                        1 => Ok(1),
                        -1 => Ok(if b % 2 == 0 { 1 } else { -1 }),
                        _ => Err(overflow()),
                    };
                };
                a.checked_pow(exp).ok_or_else(overflow)
            }
            _ => unreachable!(
                "remember that: eval_arithmetic only ever sends +, -, *, /, ^ and % down here"
            ),
        }
    }

    /// comparison helper, same deal as eval_arithmetic: no spans in here,
    /// the caller attaches them.
    fn eval_comparison(&self, op: BinaryOp, left: Value, right: Value) -> Result<Value, String> {
        use BinaryOp::*;

        let left_is_str = matches!(left, Value::Str(_));
        let right_is_str = matches!(right, Value::Str(_));
        let left_is_num = matches!(left, Value::Int(_) | Value::Float(_));
        let right_is_num = matches!(right, Value::Int(_) | Value::Float(_));

        // a str and a number can't be compared at all, not even with == and !=.
        // `"5" == 5` used to be quietly false, which was the odd one out: `"a" == true` and
        // `1 == true` were already errors. ordering them keeps its own message
        if (left_is_str && right_is_num) || (left_is_num && right_is_str) {
            return Err(match op {
                Eq | NotEq => format!(
                    "Cannot compare {} and {}.",
                    type_name(&left),
                    type_name(&right)
                ),
                _ => "Cannot order a string and a number. Ordering is not supported between numbers and strings.".to_string(),
            });
        }

        let result = match (&left, &right) {
            (Value::Int(a), Value::Int(b)) => match op {
                Eq => a == b,
                NotEq => a != b,
                Lt => a < b,
                Gt => a > b,
                LtEq => a <= b,
                GtEq => a >= b,
                _ => unreachable!("something went wrong when ordering integers"),
            },

            // mixed int/float comparisons intentionally go through f64 because a float
            // is already involved in the operation.
            (Value::Int(_), Value::Float(_))
            | (Value::Float(_), Value::Int(_))
            | (Value::Float(_), Value::Float(_)) => {
                let a = as_f64(&left)?;
                let b = as_f64(&right)?;
                match op {
                    Eq => a == b,
                    NotEq => a != b,
                    Lt => a < b,
                    Gt => a > b,
                    LtEq => a <= b,
                    GtEq => a >= b,
                    _ => unreachable!("something went wrong when ordering integers and floats"),
                }
            }

            (Value::Str(a), Value::Str(b)) => match op {
                Eq => a == b,
                NotEq => a != b,
                Lt | Gt | LtEq | GtEq => return Err("Cannot order a string with another string. Strings only support equality comparisons.".to_string()),
                _ => unreachable!("something went wrong when ordering strings"),
            },

            (Value::Bool(a), Value::Bool(b)) => match op {
                Eq => a == b,
                NotEq => a != b,
                _ => return Err("Ordering is not defined for bool.".to_string()),
            },

            // arrays get == and != (element by element) but no ordering, same as bool.
            // the element types have to be comparable first, so `[1] == ["a"]` is an error
            // just like `1 == "a"` inside an array would be, instead of quietly being false
            (Value::Array(a), Value::Array(b)) => match op {
                Eq | NotEq => {
                    if !elem_types_comparable(a.elem.as_ref(), b.elem.as_ref()) {
                        return Err(format!(
                            "Cannot compare {} and {}.",
                            value_type_name(&left),
                            value_type_name(&right)
                        ));
                    }
                    arrays_equal(a, b) == matches!(op, Eq)
                }
                _ => {
                    return Err(
                        "Arrays have no ordering. They only support '==' and '!='.".to_string()
                    );
                }
            },

            _ => {
                return Err(format!(
                    "Cannot compare {} and {}.",
                    type_name(&left),
                    type_name(&right)
                ));
            }
        };

        Ok(Value::Bool(result))
    }
}

/// whether arrays with these element types may be compared with == and !=.
/// it's the same idea as int vs float at the top level: equal types are fine, int and float
/// are fine (they compare numerically), and an untyped empty array literal (None) fits anything
/// since it has no elements to disagree with
fn elem_types_comparable(a: Option<&Type>, b: Option<&Type>) -> bool {
    match (a, b) {
        (None, _) | (_, None) => true,
        (Some(a), Some(b)) => types_comparable(a, b),
    }
}

fn types_comparable(a: &Type, b: &Type) -> bool {
    match (a, b) {
        (Type::Int, Type::Float) | (Type::Float, Type::Int) => true,
        (Type::Array(a), Type::Array(b)) => types_comparable(a, b),
        _ => a == b,
    }
}

// imi v2.0 note: earlier, imi-lang allowed NaN, so this function couldn't shortcircuit when both
// sides were the same array. an array holding a NaN isn't equal to itself (`NaN == NaN` is always
// `false`. thank you, IEEE 754), so returning `true` just because both sides share storage would've
// given a different answer than comparing element by element. but now that NaN is illegal, every
// value equals itself, and that shortcut is safe.
/// compares arrays element by element, stopping at the first difference. two arrays sharing the
/// same storage are equal right away, and arrays of different lengths are unequal right away,
/// so neither case has to compare the elements one by one.
fn arrays_equal(a: &ImiArray, b: &ImiArray) -> bool {
    if std::ptr::eq(a, b) {
        return true;
    }
    if a.items.len() != b.items.len() {
        return false;
    }
    a.items
        .iter()
        .zip(&b.items)
        .all(|(x, y)| values_equal(x, y))
}

/// == for two values whose types were already checked as comparable
fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => a == b,
        (Value::Int(a), Value::Float(b)) | (Value::Float(b), Value::Int(a)) => *a as f64 == *b,
        (Value::Float(a), Value::Float(b)) => a == b,
        (Value::Str(a), Value::Str(b)) => a == b,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Array(a), Value::Array(b)) => arrays_equal(a, b),
        _ => false,
    }
}
