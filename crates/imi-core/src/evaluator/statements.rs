use super::{
    Interpreter, Outcome,
    types::{coerce_value_to_type, infer_type, type_name, value_matches_type},
    value::Value,
};
use crate::{
    ast::{AssignOp, BinaryOp, Expr, ExprNode, Stmt, StmtNode, Type, VarRef},
    environment::Environment,
    error::LangError,
};

impl Interpreter {
    /// executes statements in a fresh scope, stopping at (and propagating) the first
    /// non-Normal Outcome. the scope is popped whether the block finished or broke out
    pub(super) fn exec_block(
        &mut self,
        stmts: &[StmtNode],
        env: &mut Environment,
    ) -> Result<Outcome, LangError> {
        let scope = env.begin_scope();

        let mut outcome = Outcome::Normal;
        let mut error = None;

        for stmt in stmts {
            match self.exec_stmt(stmt, env) {
                Ok(next) => {
                    outcome = next;
                    if !matches!(outcome, Outcome::Normal) {
                        break;
                    }
                }
                Err(err) => {
                    error = Some(err);
                    break;
                }
            }
        }

        // scope is closed even when a statement errors. right now a LangError aborts the whole
        // program anyway, but keeping the scope stack balanced makes this method more correct
        env.end_scope(scope);

        match error {
            Some(err) => Err(err),
            None => Ok(outcome),
        }
    }

    /// the statement dispatcher: each arm evaluates what it needs
    /// and reports its control flow back as an Outcome variant
    pub(super) fn exec_stmt(
        &mut self,
        stmt: &StmtNode,
        env: &mut Environment,
    ) -> Result<Outcome, LangError> {
        let line = stmt.line;
        let col = stmt.col;
        match &stmt.node {
            Stmt::Let { var, ty, init } => {
                self.declare_checked(var, ty, init, false, stmt, env)?;
                Ok(Outcome::Normal)
            }
            Stmt::Var { var, ty, init } => {
                self.declare_checked(var, ty, init, true, stmt, env)?;
                Ok(Outcome::Normal)
            }
            // `s = s + x` gets the same in-place append as `s += x`, see exec_self_append
            Stmt::Assign {
                var,
                op: AssignOp::Assign,
                value,
            } if self_append_operand(var, value).is_some() => {
                self.exec_self_append(var, value, env, line, col)?;
                Ok(Outcome::Normal)
            }
            Stmt::Assign { var, op, value } => {
                let rhs = self.eval(value, env)?;
                let new_value = self.apply_assign_op(env, var, *op, rhs, stmt)?;
                env.assign(var, new_value, line, col)?;
                Ok(Outcome::Normal)
            }
            Stmt::IndexAssign {
                target,
                index,
                op,
                value,
            } => {
                self.exec_index_assign(target, index, *op, value, env)?;
                Ok(Outcome::Normal)
            }
            Stmt::Block(body) => self.exec_block(body, env),
            Stmt::If {
                cond,
                then_block,
                else_block,
            } => {
                if self.eval_bool_condition(cond, env)? {
                    self.exec_block(then_block, env)
                } else if let Some(else_block) = else_block {
                    self.exec_block(else_block, env)
                } else {
                    Ok(Outcome::Normal)
                }
            }
            Stmt::While(cond, body) => {
                while self.eval_bool_condition(cond, env)? {
                    match self.exec_block(body, env)? {
                        Outcome::Break => break,
                        Outcome::Continue | Outcome::Normal => continue,
                        r @ Outcome::Return(..) => return Ok(r),
                    }
                }
                Ok(Outcome::Normal)
            }
            Stmt::Break => Ok(Outcome::Break),
            Stmt::Continue => Ok(Outcome::Continue),
            Stmt::Return(expr) => {
                let v = match expr {
                    Some(e) => Some(self.eval(e, env)?),
                    None => None,
                };
                Ok(Outcome::Return(v, (line, col)))
            }
            Stmt::ExprStmt(expr) => {
                self.eval(expr, env)?;
                Ok(Outcome::Normal)
            }
            // function declarations were all moved into the function table by interpret(),
            // so one never reaches this point. (the parser rejects nested ones)
            Stmt::FnDecl(..) => Ok(Outcome::Normal),
        }
    }

    fn declare_checked(
        &mut self,
        var: &VarRef,
        ty_annotation: &Option<Type>,
        init: &Option<ExprNode>,
        mutable: bool,
        stmt: &StmtNode,
        env: &mut Environment,
    ) -> Result<(), LangError> {
        let value = match init {
            Some(expr) => self.eval(expr, env)?,
            None => Value::Uninitialized,
        };

        let value = if let Some(t) = ty_annotation {
            coerce_value_to_type(value, t)
        } else {
            value
        };

        let ty = match (ty_annotation, &value) {
            (Some(t), v) if !matches!(v, Value::Uninitialized) => {
                if !value_matches_type(v, t) {
                    let actual_type = match infer_type(v) {
                        Ok(inferred) => format!("{}", inferred),
                        Err(e) => return Err(stmt.error(e)),
                    };
                    return Err(stmt.error(format!(
                        "'{}': declared as {} but initialized with {}.",
                        var.name, t, actual_type
                    )));
                }
                t.clone()
            }
            (Some(t), _) => t.clone(),
            (None, v) => infer_type(v).map_err(|e| stmt.error(e))?,
        };

        env.declare(var.slot, value, ty, mutable);
        Ok(())
    }

    fn eval_bool_condition(
        &mut self,
        expr: &ExprNode,
        env: &mut Environment,
    ) -> Result<bool, LangError> {
        // conditions must be strictly bool. no truthiness
        // this is to avoid javascript's bs conversions
        // `while 1 {}` is an error, on purpose
        match self.eval(expr, env)? {
            Value::Bool(b) => Ok(b),
            other => Err(expr.error(format!(
                "Condition must be of type bool, found {}.",
                type_name(&other)
            ))),
        }
    }

    /// this is an optimization for `x = x + e`, without copying `x`
    ///
    /// evaluating it the ordinary way reads `x` first, which clones its `Rc`. by the time `+` runs,
    /// the string has two owners (the variable and that clone), so it can't be appended to in place
    /// and gets copied whole, which made a loop doing `s = s + "x"` O(n²).
    /// `s += "x"` never had that problem because apply_assign_op MOVES the value out instead.
    /// this does the same thing for the spelled-out shape:
    /// 1. check `x` the way reading it would, so an unassigned `x` reports the same error, before `e` runs
    /// 2. evaluate `e`. `x` is still in its slot, so `e` can read it (`s = s + s` works)
    /// 3. move `x` out of its slot, add, and store the result back
    ///
    /// that's the same order as reading `x` before `e`: nothing in `e` can change `x` in between.
    /// strings and numbers have no methods and assignment isn't an expression, and for arrays,
    /// where `e` COULD call `x.pop()`, `+` is an error anyway
    fn exec_self_append(
        &mut self,
        var: &VarRef,
        expr: &ExprNode,
        env: &mut Environment,
        line: usize,
        col: usize,
    ) -> Result<(), LangError> {
        let Expr::Binary { left, right, .. } = &expr.node else {
            unreachable!(
                "only called after self_append_operand matched, so you shouldn't have triggered this"
            );
        };
        if matches!(env.get(var.slot).value, Value::Uninitialized) {
            return Err(left.error(format!(
                "Variable '{}' used before being assigned a value.",
                var.name
            )));
        }
        let rhs = self.eval(right, env)?;
        // if the addition fails, the error ends the program, so nobody reads the placeholder
        let current = std::mem::replace(&mut env.get_mut(var.slot).value, Value::Uninitialized);
        let new_value = self
            .eval_arithmetic(BinaryOp::Add, current, rhs)
            .map_err(|e| left.error(e))?;
        env.assign(var, new_value, line, col)
    }
}

/// if `expr` is `x + something`, where `x` is the same variable `var` is, returns the `something`.
/// two variables that are visible at the same point never share a slot,
/// so an equal slot means it's the same variable
fn self_append_operand<'e>(var: &VarRef, expr: &'e ExprNode) -> Option<&'e ExprNode> {
    match &expr.node {
        Expr::Binary {
            left,
            op: BinaryOp::Add,
            right,
        } => match &left.node {
            Expr::Variable(v) if v.slot == var.slot => Some(right),
            _ => None,
        },
        _ => None,
    }
}
