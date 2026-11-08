use super::{
    Interpreter, MAX_CALL_DEPTH, Outcome,
    types::{coerce_value_to_type, value_matches_type, value_type_name},
    value::Value,
};
use crate::{
    ast::{Callee, ExprNode, FnRef},
    environment::Environment,
    error::LangError,
    resolver::fn_arg_count_message,
};
use std::rc::Rc;

impl Interpreter {
    // cool new helper below:
    /// evaluates call arguments strictly left to right.
    /// both ordinary function calls and array methods use this helper so they agree
    /// on evaluation order without copy-pasting the same loop.
    pub(super) fn eval_arguments(
        &mut self,
        args: &[ExprNode],
        env: &mut Environment,
    ) -> Result<Vec<Value>, LangError> {
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(self.eval(arg, env)?);
        }
        Ok(values)
    }

    pub(super) fn eval_call(
        &mut self,
        f: &FnRef,
        args: &[ExprNode],
        env: &mut Environment,
        call_site: &ExprNode,
    ) -> Result<Value, LangError> {
        // all arguments are evaluated before dispatch, strictly left to right,
        // even for builtins that might not need them all
        let arg_values = self.eval_arguments(args, env)?;

        // the parser and resolver already worked out where this call goes,
        // so there's no name lookup left to do here afaik
        match f.callee {
            Callee::Builtin(builtin) => self.eval_builtin(builtin, &arg_values, call_site),
            Callee::User(index) => self.call_user_function(index, &f.name, arg_values, call_site),
            // the resolver turns every `Unresolved` into `User` or outright rejects the program,
            // so reaching this would be a bug in the resolver
            Callee::Unresolved => Err(call_site.error(format!(
                "Internal evaluator error: call to '{}' was never resolved.",
                f.name
            ))),
        }
    }

    /// entry point for user-defined function calls:
    /// enforces the recursion limit, then delegates.
    /// this method acts as a guard for the method `call_function_body`
    /// the reason we don't propagate the error with the `?` operator
    /// when calling `call_function_body()` is to avoid leaking depth.
    /// we must subtract 1 from the `call_depth` field, and error propagation would ruin that.
    fn call_user_function(
        &mut self,
        index: usize,
        name: &str,
        arg_values: Vec<Value>,
        call_site: &ExprNode,
    ) -> Result<Value, LangError> {
        if self.call_depth >= MAX_CALL_DEPTH {
            return Err(call_site
                .error(format!(
                    "Stack overflow: recursion exceeded {} nested calls.",
                    MAX_CALL_DEPTH
                ))
                .with_suggestion("Check that your recursive functions have a base case."));
        }
        if self.stack_is_low() {
            return Err(call_site
                .error(format!(
                    "Stack overflow: ran out of stack after {} nested calls.",
                    self.call_depth
                ))
                .with_suggestion(
                    "The function bodies nest too deeply for this much recursion. Simplify them or recurse less.",
                ));
        }
        self.call_depth += 1;
        let result = self.call_function_body(index, name, arg_values, call_site);
        self.call_depth -= 1;
        result
    }

    /// this is the method that `call_user_function` was wrapping.
    /// we can't leak depth here since the wrapping method already handles that for us
    fn call_function_body(
        &mut self,
        index: usize,
        name: &str,
        arg_values: Vec<Value>,
        call_site: &ExprNode,
    ) -> Result<Value, LangError> {
        // no more clone! well... you still see `Rc::clone()`, but that's different from a standard clone.
        // `Rc::clone()` just clones the pointer and bumps the refcounter, but never the data.
        // this is a huge performance gain
        // (the index came from the resolver, which only hands out indices that exist in the table)
        let entry = Rc::clone(&self.functions[index]);

        let entry = entry.as_ref();
        if entry.params.len() != arg_values.len() {
            return Err(call_site.error(fn_arg_count_message(
                name,
                entry.params.len(),
                arg_values.len(),
            )));
        }
        // a brand new environment: functions canNOT see global variables, only
        // their parameters. (recursion still works because the FnTable lives on
        // the Interpreter, not inside any Environment)
        // the resolver gave parameter i slot i, and worked out how many slots the whole body needs
        let mut call_env = Environment::new(entry.frame_size);
        for (slot, (param, value)) in entry.params.iter().zip(arg_values).enumerate() {
            // int -> float coercion at the parameter boundary, had to add this atp
            let value = coerce_value_to_type(value, &param.ty);
            if !value_matches_type(&value, &param.ty) {
                return Err(call_site.error(format!(
                    "'{}' expects {} for parameter '{}', got {}.",
                    name,
                    param.ty,
                    param.name,
                    value_type_name(&value)
                )));
            }
            // params are born mutable (no let/var distinction inside a signature)
            call_env.declare(slot, value, param.ty.clone(), true);
        }
        // errors about the returned value point at the `return` (or the function itself),
        // and say where the call came from, since that's what decided the value
        // (a closure, so the text is only built when there actually is an error, not on every call)
        let called_from = || format!("'{}' was called on line {}.", name, call_site.line);
        match self.exec_block(&entry.body, &mut call_env)? {
            Outcome::Return(Some(v), (line, col)) => {
                let Some(t) = &entry.ret_type else {
                    return Err(LangError::new(
                        line,
                        col,
                        format!(
                            "'{}': returned a value but has no declared return type.",
                            name
                        ),
                    )
                    .with_suggestion(called_from()));
                };
                // int -> float just like above
                let v = coerce_value_to_type(v, t);
                if !value_matches_type(&v, t) {
                    return Err(LangError::new(
                        line,
                        col,
                        format!(
                            "'{}': return type mismatch. expected {}, got {}.",
                            name,
                            t,
                            value_type_name(&v)
                        ),
                    )
                    .with_suggestion(called_from()));
                }
                Ok(v)
            }
            Outcome::Return(None, (line, col)) => {
                if entry.ret_type.is_some() {
                    return Err(LangError::new(
                        line,
                        col,
                        format!("'{}': declared a return type but returned no value.", name),
                    )
                    .with_suggestion(called_from()));
                }
                Ok(Value::Void)
            }
            // falling off the end of a function with a declared return type is a hard error
            // imi has no implicit "return void" on fall-through
            Outcome::Normal => {
                if entry.ret_type.is_some() {
                    return Err(LangError::new(
                        entry.line,
                        entry.col,
                        format!(
                            "'{}': missing return. Execution reached the end of the function without returning a value.",
                            name
                        ),
                    )
                    .with_suggestion(called_from()));
                }
                Ok(Value::Void)
            }
            Outcome::Break | Outcome::Continue => Err(call_site.error(
                "'break'/'continue' escaped a loop without being caught. This means the parser bugged out because it should have rejected it.",
            )),
        }
    }
}
