use super::{
    Interpreter,
    types::{build_array, coerce_value_to_type, type_name, value_matches_type, value_type_name},
    value::{ImiStr, Value, count},
};
use crate::{
    ast::{AssignOp, Expr, ExprNode, Method, MethodRef, StmtNode, Type, VarRef},
    environment::{Binding, Environment},
    error::LangError,
};
use std::rc::Rc;

/// this is the destination of an index.
/// this can either produce an array element or a sub-string from a string (a single character)
enum MutPlace<'a> {
    /// the elements of the innermost array, plus their declared type
    ArrayElem(&'a mut Vec<Value>, &'a Type),
    StrChar(&'a mut ImiStr),
}

impl Interpreter {
    // before `Value::Array` used Rc, there was a special fast path for a plain variable
    // so indexing wouldn't deep-clone the whole array just to read one element. that
    // optimization is obsolete now.
    /// indexes into an array or string.
    ///
    /// cloning a Value only bumps the Rc, so we can evaluate
    /// the target normally and preserve the natural target-before-index evaluation order
    pub(super) fn eval_index(
        &mut self,
        target: &ExprNode,
        index: &ExprNode,
        env: &mut Environment,
    ) -> Result<Value, LangError> {
        let value = self.eval(target, env)?;
        let idx = self.eval(index, env)?;
        index_into(&value, &idx, target, index)
    }

    /// half of the lvalue machinery: flattens an index chain like `matrix[i][j]`
    /// into (root variable, [i, j]), evaluating the index expressions as
    /// they're collected, left to right.
    /// this exists because you can't mutate through an evaluated COPY of an array,
    /// exec_index_assign and eval_method_call need a mutable PATH back to the root
    /// binding, which is what get_indexable_binding_mut reconstructs from this
    fn collect_indices<'e>(
        &mut self,
        target: &'e ExprNode,
        env: &mut Environment,
        indices: &mut Vec<i64>,
    ) -> Result<&'e VarRef, LangError> {
        match &target.node {
            Expr::Variable(var) => {
                // an unassigned `var` gets caught right here, before any index or argument runs,
                // same as reading it would be (it used to slip through as "Target is not an array", lmao).
                // `let` is skipped on purpose, so it still gets the better "Cannot mutate" message later on
                let binding = env.get(var.slot);
                if binding.mutable && matches!(binding.value, Value::Uninitialized) {
                    return Err(target.error(format!(
                        "Variable '{}' used before being assigned a value.",
                        var.name
                    )));
                }
                Ok(var)
            }
            Expr::Index(root, idx_expr) => {
                let var = self.collect_indices(root, env, indices)?;
                let idx_val = self.eval(idx_expr, env)?;
                let Value::Int(i) = &idx_val else {
                    return Err(target.error(format!(
                        "Array index must be int, found {}.",
                        type_name(&idx_val)
                    )));
                };
                indices.push(*i);
                // every index except the last one is bounds-checked the moment it's evaluated, like the spec says
                // (evaluation order), so `m[5][j()] = x` errors on the 5 before j() ever runs.
                // the last one never comes through here, it waits until the value is evaluated (see exec_index_assign),
                // which is what keeps `a[0] = a.pop();` an out-of-bounds error
                check_latest_index(&env.get(var.slot).value, indices, idx_expr)?;
                Ok(var)
            }
            _ => Err(target.error(
                "Index assignments are only supported on variables or nested array indices.",
            )),
        }
    }

    /// the other half of the lvalue machinery: walks the type tree and the value
    /// tree in lockstep to reach a `&mut Vec<Value>` of the innermost array, plus
    /// its declared element type (needed for coercion on push/assign).
    ///
    /// two kinds of places exist:
    /// - an element of a `var` declared (and maybe nested) array -> MutPlace::ArrayElem,
    ///   along with the declared element type (needed for int->float coercion)
    ///
    /// - a character of a `var` declared string -> MutPlace::StrChar,
    ///   strings join arrays here so `s[0] = "x"` works exactly like array element assignment.
    ///
    /// the indices in `indices` navigate array levels EXCLUSIVELY, yes, EXCLUSIVELY.
    /// which means that the final index (the one landing on a string, when there is one)
    /// is applied by the caller. so reaching Type::Str in the loop means someone is indexing
    /// INTO a character, and a character is a singular scalar value, not a place
    ///
    /// the match after the loop is what actually hands back the place, no matter how many indices there were.
    /// it looks like it repeats the checks inside the loop, but it's not copy-paste: the loop only steps
    /// INTO arrays, while this decides what the final level is. with ZERO indices (`a.push(x)` on the
    /// root array itself) the loop never even runs, so this match is the only thing that does any work
    fn get_indexable_binding_mut<'a>(
        &self,
        target: &ExprNode,
        root: &VarRef,
        indices: &[i64],
        env: &'a mut Environment,
    ) -> Result<MutPlace<'a>, LangError> {
        let root_name = &root.name;
        let binding = env.get_mut(root.slot);

        // shape before mutability: if it isn't an array (or now also a string) at all, "use var" would be
        // bad advice (switching to var doesn't make an int indexable), so this has
        // to be reported as a type error rather than a mutability error
        if !matches!(binding.ty, Type::Array(_) | Type::Str) {
            return Err(target.error(format!(
                "'{}' is not an array or str (declared as {}).",
                root_name, binding.ty
            )));
        }

        if !binding.mutable {
            return Err(target.error(format!(
                "Cannot mutate '{}'. It was declared with 'let'. Use var to make it mutable.",
                root_name
            )));
        }

        // the value is borrowed mutably and the type immutably at the same time, which is fine
        // because they're different fields. walking the type by reference (instead of cloning it
        // at every level like before) saves a heap allocation per `Box<Type>` on every indexed write
        let Binding { value, ty, .. } = binding;
        let mut current_val = value;
        let mut current_ty: &'a Type = ty;

        for &i in indices {
            let inner_ty = match current_ty {
                Type::Array(inner) => inner.as_ref(),
                Type::Str => {
                    return Err(target.error(
                        "Cannot index into a character. Only the last index may target a str.",
                    ));
                }
                _ => return Err(target.error("Cannot index into a non-array-like type.")),
            };

            let Value::Array(arr) = current_val else {
                return Err(target.error("Target is not an array."));
            };
            // clone-on-write: only actually clones this container if it's
            // currently shared (reference count > 1).
            // a sibling branch nobody is touching never gets cloned,
            // only the spine down to the mutated branch
            let items = &mut Rc::make_mut(arr).items;

            if i < 0 || i as usize >= items.len() {
                return Err(target.error(format!(
                    "Index {} out of bounds (array has {}).",
                    i,
                    count(items.len(), "element")
                )));
            }

            current_val = &mut items[i as usize];
            current_ty = inner_ty;
        }

        match current_ty {
            Type::Array(inner) => {
                let Value::Array(arr) = current_val else {
                    return Err(target.error("Target is not an array."));
                };
                Ok(MutPlace::ArrayElem(&mut Rc::make_mut(arr).items, inner))
            }
            Type::Str => {
                let Value::Str(s) = current_val else {
                    return Err(target.error("Target is not a string."));
                };
                Ok(MutPlace::StrChar(Rc::make_mut(s)))
            }
            // landing on a primitive here means the source tried to keep indexing or
            // call an array method after the path had already reached a scalar value
            //
            // basically, indexing a primitive is bad bad and it triggers a runtime error
            _ => Err(target.error("Cannot mutate or call an array method on a scalar value.")),
        }
    }

    /// array methods (push/pop/remove). note the order in which they are written:
    /// ALL arguments are evaluated BEFORE the mutable borrow of the target binding is taken.
    /// that's load-bearing, it's why `a.push(a.pop())` works, the borrows never overlap
    pub(super) fn eval_method_call(
        &mut self,
        target: &ExprNode,
        method: &MethodRef,
        args: &[ExprNode],
        env: &mut Environment,
    ) -> Result<Value, LangError> {
        // for cases like `[1, 2, 3].pop()` or `f().pop()` there's no binding behind the receiver, so it gets its own path
        if !is_rooted_at_variable(target) {
            return self.eval_method_on_temporary(target, method, args, env);
        }

        let mut target_indices = Vec::new();
        let root = self.collect_indices(target, env, &mut target_indices)?;

        let arg_values = self.eval_arguments(args, env)?;

        // these two checks run BEFORE get_indexable_binding_mut for a reason.
        // that method checks mutability, and telling someone to "use var" is bad advice
        // when the real problem is that the target is the wrong type.
        // (an unknown method never gets here, the resolver rejects it before the program runs,
        // so the first check is only a safety net to catch bugs)
        let Some(m) = method.method else {
            return Err(target.error(format!("Array has no method '{}'.", method.name)));
        };
        // follow the declared type down one level per index,
        // like `words[0]` leading to a str type
        let mut ty = &env.get(root.slot).ty;
        for _ in &target_indices {
            if let Type::Array(inner) = ty {
                ty = inner;
            }
        }
        if *ty == Type::Str {
            return Err(
                target.error("Strings have no methods. Method calls are only supported on arrays.")
            );
        }

        let (items, inner_ty) =
            match self.get_indexable_binding_mut(target, root, &target_indices, env)? {
                MutPlace::ArrayElem(items, inner_ty) => (items, inner_ty),
                MutPlace::StrChar(_) => {
                    return Err(target.error(
                        "Strings have no methods. Method calls are only supported on arrays.",
                    ));
                }
            };

        apply_method(items, Some(inner_ty), m, &arg_values, target)
    }

    /// a method call whose receiver is a temporary value: a literal, a call result,
    /// or an index into one of those (`f()[0].pop()`).
    /// the receiver is evaluated (before the arguments, left to right like everywhere else)
    /// and the method runs on that value. whatever the method returns is the result, and the
    /// changed array itself is simply dropped, because nothing else can ever see it.
    /// so `[1, 2, 3].pop()` is 3, and `[1].push(2);` is allowed but does nothing visible
    fn eval_method_on_temporary(
        &mut self,
        target: &ExprNode,
        method: &MethodRef,
        args: &[ExprNode],
        env: &mut Environment,
    ) -> Result<Value, LangError> {
        let receiver = self.eval(target, env)?;
        let arg_values = self.eval_arguments(args, env)?;
        // being a lil paranoid here
        let Some(m) = method.method else {
            return Err(target.error(format!("Array has no method '{}'.", method.name)));
        };
        let mut arr = match receiver {
            Value::Array(arr) => arr,
            Value::Str(_) => {
                return Err(target
                    .error("Strings have no methods. Method calls are only supported on arrays."));
            }
            other => {
                return Err(target.error(format!(
                    "Cannot call an array method on a value of type {}.",
                    type_name(&other)
                )));
            }
        };

        // make_mut only copies if someone else still holds this array (say, `f(x)` handed back the same
        // array it was given, which still shares its data with the caller's `x`).
        // a fresh literal or call result is usually ours alone, so nothing is copied
        let arr = Rc::make_mut(&mut arr);
        apply_method(&mut arr.items, arr.elem.as_ref(), m, &arg_values, target)
    }

    pub(super) fn exec_index_assign(
        &mut self,
        target: &ExprNode,
        index: &ExprNode,
        op: AssignOp,
        expr: &ExprNode,
        env: &mut Environment,
    ) -> Result<(), LangError> {
        let mut target_indices = Vec::new();
        let root = self.collect_indices(target, env, &mut target_indices)?;

        let final_idx = self.eval(index, env)?;
        let new_val = self.eval(expr, env)?;

        let Value::Int(final_i) = &final_idx else {
            return Err(target.error(format!(
                "Array index must be int, found {}.",
                type_name(&final_idx)
            )));
        };

        let final_i = *final_i;

        match self.get_indexable_binding_mut(target, root, &target_indices, env)? {
            MutPlace::ArrayElem(items, inner_ty) => {
                if final_i < 0 || final_i as usize >= items.len() {
                    return Err(index.error(format!(
                        "Index {} out of bounds (array has {}).",
                        final_i,
                        count(items.len(), "element")
                    )));
                }

                let idx_usize = final_i as usize;

                let final_val = match op.to_binary_op() {
                    None => new_val,
                    Some(bin_op) => {
                        // the element is moved out instead of cloned, so `words[0] += "!"` owns the only
                        // reference to the string and can append in place. if the operation fails,
                        // the error ends the program, so nothing ever sees the placeholder left behind
                        let current = std::mem::replace(&mut items[idx_usize], Value::Void);
                        self.eval_arithmetic(bin_op, current, new_val)
                            .map_err(|e| expr.error(e))?
                    }
                };

                let final_val = coerce_value_to_type(final_val, inner_ty);

                if !value_matches_type(&final_val, inner_ty) {
                    return Err(expr.error(format!(
                        "Cannot assign {} to an array of {}.",
                        value_type_name(&final_val),
                        inner_ty
                    )));
                }
                items[idx_usize] = final_val;
                Ok(())
            }

            MutPlace::StrChar(s) => {
                // I genuinely don't know what to do with compound assignment for single characters in the spec,
                // so I just denied them outright
                if !matches!(op, AssignOp::Assign) {
                    return Err(
                        index.error("Compound assignment is not supported on a single character.")
                    );
                }

                let Value::Str(ch) = &new_val else {
                    return Err(expr.error(format!(
                        "Cannot assign {} to a str index. Expected a str.",
                        type_name(&new_val)
                    )));
                };

                // a str index holds exactly ONE character,
                // so the assigned strings must be exactly one character long.
                // this is why we perform an explicit length check
                let mut replacement = ch.as_str().chars();

                match (replacement.next(), replacement.next()) {
                    (Some(c), None) => {
                        // indices count unicode scalar values, not bytes (identical to imi's in-built `len()`).
                        // ImiStr handles that without rebuilding the string: O(1) for ASCII,
                        // otherwise a short walk from the closest spot it already knows (see its cursor)
                        if final_i < 0 || final_i as usize >= s.char_len() {
                            return Err(index.error(format!(
                                "Index {} out of bounds (str has {}).",
                                final_i,
                                count(s.char_len(), "character")
                            )));
                        }
                        s.set_char(final_i as usize, c);
                        Ok(())
                    }
                    _ => Err(expr.error(format!(
                        "Cannot assign '{}' to a str index: expected exactly one character.",
                        ch
                    ))),
                }
            }
        }
    }

    /// compound assignment for plain variables (`x += 2`), same reuse of
    /// eval_arithmetic as the index version. plain `=` skips all of this
    pub(super) fn apply_assign_op(
        &self,
        env: &mut Environment,
        var: &VarRef,
        op: AssignOp,
        rhs: Value,
        stmt: &StmtNode,
    ) -> Result<Value, LangError> {
        // plain `=` has no binary operation to apply
        let Some(bin_op) = op.to_binary_op() else {
            return Ok(rhs);
        };

        // we fetch the current value.
        // it's MOVED out of the binding instead of cloned. that leaves the result as the only
        // reference to its data, which is what lets `s += "x"` append in place instead of copying
        // the whole string every time (which made building a string in a loop O(n²), very horrible).
        // the caller stores the result back right after, and if anything fails in between
        // (bad operands, a `let` binding, a type mismatch), the error ends the program,
        // so nobody ever reads the placeholder left behind
        let current = std::mem::replace(&mut env.get_mut(var.slot).value, Value::Uninitialized);

        // `var x: int; x += 1;` would otherwise complain about "arithmetic on uninitialized",
        // which is technically true but the same mistake as reading x, so it gets the same message
        if matches!(current, Value::Uninitialized) {
            return Err(stmt.error(format!(
                "Variable '{}' used before being assigned a value.",
                var.name
            )));
        }

        // and finally evaluate the expression
        self.eval_arithmetic(bin_op, current, rhs)
            .map_err(|e| stmt.error(e))
    }
}

// (it used to be shared with a plain-variable fast path, but that one's gone, see eval_index):
/// what eval_index does once both the target and the index are evaluated
/// arrays return a clone of the element.
/// strings return a single character `str`, since imi has no separate char type. (and I'm not planning to introduce one either)
/// this is the same representation MutPlace::StrChar writes into on the assignment side,
/// so `s[0]` and `s[0] = "x"` agree on what a "character" is
pub(super) fn index_into(
    value: &Value,
    idx: &Value,
    target: &ExprNode,
    index: &ExprNode,
) -> Result<Value, LangError> {
    let Value::Int(i) = idx else {
        return Err(target.error(format!(
            "Cannot index {} with {}.",
            type_name(value),
            type_name(idx)
        )));
    };
    let i = *i;

    match value {
        Value::Array(arr) => {
            let items = &arr.items;
            if i < 0 || i as usize >= items.len() {
                return Err(index.error(format!(
                    "Index {} out of bounds (array has {}).",
                    i,
                    count(items.len(), "element")
                )));
            }
            Ok(items[i as usize].clone())
        }
        // this used to collect the whole string into a Vec<char> just to read one character,
        // which is what made looping over a string O(n²). char_at only walks from the closest spot
        // it already knows (usually one step from the last lookup in loops), and not even that for ASCII strings
        Value::Str(s) => match usize::try_from(i).ok().and_then(|i| s.char_at(i)) {
            Some(c) => Ok(Value::Str(Rc::new(c))),
            None => Err(index.error(format!(
                "Index {} out of bounds (str has {}).",
                i,
                count(s.char_len(), "character")
            ))),
        },
        other => Err(target.error(format!(
            "Cannot index {} with {}.",
            type_name(other),
            type_name(idx)
        ))),
    }
}

/// checks the newest index in `indices` against whatever it lands on, right after it was evaluated.
///
/// it walks down from the root by reference, never cloning anything. a clone that's dropped right away
/// would be harmless, but one that sticks around until the write makes the array shared, and then the
/// write has to copy the whole thing (CoW, remember?). walking by reference makes that impossible to mess up.
///
/// the earlier indices were already checked when they were evaluated, but an index expression can
/// still mess with the array in the meantime (`m[1][m.pop()...][0]`), so they're read with `.get()`
/// instead of being trusted blindly. if one went stale, this just backs off and lets
/// get_indexable_binding_mut report it, since that one walks the whole path again anyway
fn check_latest_index(root: &Value, indices: &[i64], index: &ExprNode) -> Result<(), LangError> {
    let Some((&last, earlier)) = indices.split_last() else {
        return Ok(());
    };

    let mut current = root;
    for &i in earlier {
        let next = match current {
            Value::Array(arr) => usize::try_from(i).ok().and_then(|i| arr.items.get(i)),
            _ => None,
        };
        match next {
            Some(v) => current = v,
            None => return Ok(()),
        }
    }

    let (len, kind, unit) = match current {
        Value::Array(arr) => (arr.items.len(), "array", "element"),
        Value::Str(s) => (s.char_len(), "str", "character"),
        // not an array or a string at all. not my problem, get_indexable_binding_mut has a better message for that
        _ => return Ok(()),
    };
    if usize::try_from(last).is_ok_and(|i| i < len) {
        return Ok(());
    }
    Err(index.error(format!(
        "Index {} out of bounds ({} has {}).",
        last,
        kind,
        count(len, unit)
    )))
}

/// whether a method receiver is a variable, or an index chain that starts at one (`grid[0][1]`).
/// only those have a binding behind them that a method can change in place
fn is_rooted_at_variable(target: &ExprNode) -> bool {
    match &target.node {
        Expr::Variable(_) => true,
        Expr::Index(root, _) => is_rooted_at_variable(root),
        _ => false,
    }
}

/// what push/pop/remove actually do, once the caller has found the elements to work on.
/// `inner_ty` is the element type. it's only None for an untyped temporary like `[]`
fn apply_method(
    items: &mut Vec<Value>,
    inner_ty: Option<&Type>,
    method: Method,
    arg_values: &[Value],
    target: &ExprNode,
) -> Result<Value, LangError> {
    match method {
        Method::Push => {
            let [v] = arg_values else {
                return Err(target.error(format!(
                    "'push' expects exactly 1 argument, got {}.",
                    arg_values.len()
                )));
            };
            let Some(inner_ty) = inner_ty else {
                // an untyped temporary like `[]` or `[[], []]` has no element type to check against,
                // so the pushed value just has to fit in with the elements, same as in a literal
                let mut values = std::mem::take(items);
                values.push(v.clone());
                build_array(values).map_err(|(_, msg)| target.error(msg))?;
                return Ok(Value::Void);
            };
            let mut v = v.clone();

            // int -> float coercion applies here too, same as everywhere else
            v = coerce_value_to_type(v, inner_ty);

            if !value_matches_type(&v, inner_ty) {
                return Err(target.error(format!(
                    "Cannot push {} to an array of {}.",
                    value_type_name(&v),
                    inner_ty
                )));
            }

            items.push(v);
            Ok(Value::Void)
        }
        Method::Pop => {
            if !arg_values.is_empty() {
                return Err(target.error(format!(
                    "'pop' expects 0 arguments, got {}.",
                    arg_values.len()
                )));
            }
            items
                .pop()
                .ok_or_else(|| target.error("Cannot pop from an empty array."))
        }
        Method::Remove => {
            if arg_values.len() != 1 {
                return Err(target.error(format!(
                    "'remove' expects exactly 1 argument, got {}.",
                    arg_values.len()
                )));
            }
            let idx = match arg_values.first() {
                Some(Value::Int(i)) => *i,
                _ => return Err(target.error("'remove' expects 1 int argument.")),
            };
            if idx < 0 || idx as usize >= items.len() {
                return Err(target.error(format!(
                    "Index {} out of bounds (array has {}).",
                    idx,
                    count(items.len(), "element")
                )));
            }
            Ok(items.remove(idx as usize))
        }
    }
}
