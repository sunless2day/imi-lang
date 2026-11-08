// before this pass existed, every single read hashed the variable's name and searched a stack
// of HashMaps, one per enclosing block, which was most of what made the interpreter slow.
//! I introduce... the resolver!! a pass that runs after parsing and before anything executes.
//!
//! it walks the AST once and answers, for every variable in the program, "which declaration does
//! this name refer to?". the answer gets written into the AST as a slot number, so the evaluator can
//! store each function's variables in a plain `Vec` (its frame) and read a variable as `frame[slot]`.
//!
//! this is completely fine because imi is a very simple language and has no closures,
//! and a function can't see the variables of whoever called it.
//! so every name can be matched to its declaration just by reading the source, without running anything.
//!
//! the scoping rules are the same ones the evaluator used to apply at runtime:
//! - every block is a new scope, and a name refers to the closest declaration that comes BEFORE it.
//!   statements in a block always run top to bottom, so "declared earlier in the source" is exactly
//!   "already declared when this line runs". (a `while` body is a fresh scope on every iteration,
//!   which matches too: a declaration from the previous iteration is never visible)
//! - redeclaring a name in the same scope replaces the old binding, so it reuses its slot
//! - a declaration's initializer is resolved BEFORE the new name exists, so in `let x = x + 1;`
//!   the `x` on the right is the outer one (or undeclared, if there is none)
//!
//! it's also where undeclared names get caught. if a name has no visible declaration here,
//! it won't have one at runtime either, on any path through the program.
//! scope is decided by where things sit in the source, not by which branch runs. so reporting it
//! now is precise and not a wrong call, and the evaluator never has to check for it again.
//! wrong argument counts and unknown method names get caught here too, for the same reason:
//! how many arguments a call passes, and which method it names, are right there in the source.
//! argument TYPES still stay a runtime check, since those depend on values
//! (whether a variable has been ASSIGNED is a different story. that depends on which branches ran,
//! so it sadly stays a runtime check)

use crate::{
    ast::{Builtin, Callee, Expr, ExprNode, Literal, Method, Stmt, StmtNode},
    error::LangError,
};
use std::collections::{HashMap, HashSet};

/// resolves the whole program in place, and returns how many slots the top-level code needs.
/// `functions` maps every top-level function name to its index in the interpreter's function table
///
/// fails with a LangError if the program uses a variable or calls a function that was never declared
/// (for example, a function body reading a top-level variable, which functions aren't supposed to see)
pub fn resolve(
    program: &mut [StmtNode],
    functions: &HashMap<String, usize>,
) -> Result<usize, LangError> {
    let top_level_names: HashSet<String> = program
        .iter()
        .filter_map(|stmt| match &stmt.node {
            //                                                   trust me, this clone is harmless
            Stmt::Let { var, .. } | Stmt::Var { var, .. } => Some(var.name.clone()),
            _ => None,
        })
        .collect();

    // every function's parameter count, in program order, which is the same order the
    // interpreter numbers them in. so `param_counts[index]` belongs to `Callee::User(index)`
    let param_counts: Vec<usize> = program
        .iter()
        .filter_map(|stmt| match &stmt.node {
            Stmt::FnDecl(decl) => Some(decl.params.len()),
            _ => None,
        })
        .collect();

    let mut top_level = Resolver::new(functions, &param_counts, None);
    for stmt in program.iter_mut() {
        let line = stmt.line;
        match &mut stmt.node {
            // each function gets its own resolver too, which is precisely the "functions can't see
            // the caller's variables" rule, none of the top-level names exist in there
            Stmt::FnDecl(decl) => {
                let mut r = Resolver::new(functions, &param_counts, Some(&top_level_names));
                r.current_fn = Some((decl.name.clone(), decl.ret_type.is_some()));
                // parameters live in the function's outermost scope, and the body is a block
                // nested inside it, so `let a = a * 2;` in the body shadows parameter `a`
                for param in &decl.params {
                    r.declare(&param.name, line);
                }
                r.block(&mut decl.body)?;
                decl.frame_size = r.max_slots;
            }
            _ => top_level.stmt(stmt)?,
        }
    }
    Ok(top_level.max_slots)
}

/// a name in scope: where it lives, and where it was declared (for error messages)
struct Decl {
    slot: usize,
    line: usize,
}

struct Resolver<'a> {
    functions: &'a HashMap<String, usize>,
    /// how many parameters each function takes, indexed like `functions`
    param_counts: &'a [usize],
    /// one map per open block, innermost last, from a name to its declaration
    scopes: Vec<HashMap<String, Decl>>,
    /// the slot the next new declaration gets
    next_slot: usize,
    /// the most slots that were ever in use at once, which is the frame size this code needs
    max_slots: usize,
    /// names whose block already ended, and the line they were declared on.
    /// nothing reads these, they only make "undeclared" errors say WHY
    ended: HashMap<String, usize>,
    /// the top-level variable names, when resolving a function body (None for top-level code).
    /// also only for error messages
    outside: Option<&'a HashSet<String>>,
    /// the function being resolved (its name, and whether it declares a return type).
    /// None for top-level code, since the parser already rejects `return`
    current_fn: Option<(String, bool)>,
}

impl<'a> Resolver<'a> {
    fn new(
        functions: &'a HashMap<String, usize>,
        param_counts: &'a [usize],
        outside: Option<&'a HashSet<String>>,
    ) -> Self {
        Self {
            functions,
            param_counts,
            scopes: vec![HashMap::new()],
            next_slot: 0,
            max_slots: 0,
            ended: HashMap::new(),
            outside,
            current_fn: None,
        }
    }

    fn declare(&mut self, name: &str, line: usize) -> usize {
        // `scopes` always holds at least the outermost scope (block() pushes and pops in pairs)
        let Some(scope) = self.scopes.last_mut() else {
            unreachable!("the outermost scope can't be popped!!");
        };
        if let Some(decl) = scope.get_mut(name) {
            decl.line = line;
            return decl.slot;
        }
        let slot = self.next_slot;
        scope.insert(name.to_string(), Decl { slot, line });
        self.next_slot += 1;
        self.max_slots = self.max_slots.max(self.next_slot);
        slot
    }

    fn lookup(&self, name: &str) -> Option<usize> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).map(|decl| decl.slot))
    }

    /// returns the slot that `name` refers to. if there is none, returns an "undeclared" error at `line`/`col`.
    /// if a function body is reaching for a top-level variable, the error also explains that
    /// functions can't see those. `message` is the error itself, since reading and assigning word it differently
    fn resolve_name(
        &self,
        name: &str,
        (line, col): (usize, usize),
        message: String,
    ) -> Result<usize, LangError> {
        if let Some(slot) = self.lookup(name) {
            return Ok(slot);
        }
        let err = LangError::new(line, col, message);
        Err(if let Some(&line) = self.ended.get(name) {
            err.with_suggestion(format!(
                "'{}' was declared on line {}, but the block it was declared in has already ended.",
                name, line
            ))
        } else if self.outside.is_some_and(|names| names.contains(name)) {
            err.with_suggestion(format!(
                "Functions can't see variables declared outside them. Pass '{}' in as a parameter instead.",
                name
            ))
        } else {
            err
        })
    }

    /// a block's slots are handed back once it ends, so sibling blocks (say, two branches of an `if`,
    /// or two loops in a row) share the same slots and the frame stays small
    fn block(&mut self, stmts: &mut [StmtNode]) -> Result<(), LangError> {
        self.scopes.push(HashMap::new());
        let first_free = self.next_slot;
        for stmt in stmts {
            self.stmt(stmt)?;
        }
        if let Some(scope) = self.scopes.pop() {
            self.ended
                .extend(scope.into_iter().map(|(name, decl)| (name, decl.line)));
        }
        self.next_slot = first_free;
        Ok(())
    }

    fn stmt(&mut self, stmt: &mut StmtNode) -> Result<(), LangError> {
        let (line, col) = (stmt.line, stmt.col);
        match &mut stmt.node {
            Stmt::Let { var, init, .. } | Stmt::Var { var, init, .. } => {
                if let Some(init) = init {
                    self.expr(init)?;
                }
                var.slot = self.declare(&var.name, line);
            }
            // this whole resolver checks things in the order they show up in the source.
            // the target before the value, a return's shape before its value, and (down in expr())
            // a call's name and argument count before its arguments. that way the error that comes first
            // in the file is the one that gets reported (the spec says so, go read section 11)
            Stmt::Assign { var, value, .. } => {
                let message = format!("Cannot assign to undeclared variable '{}'.", var.name);
                var.slot = self.resolve_name(&var.name, (line, col), message)?;
                self.expr(value)?;
            }
            Stmt::IndexAssign {
                target,
                index,
                value,
                ..
            } => {
                self.expr(target)?;
                self.expr(index)?;
                self.expr(value)?;
            }
            Stmt::Block(body) => self.block(body)?,
            Stmt::If {
                cond,
                then_block,
                else_block,
            } => {
                self.expr(cond)?;
                self.block(then_block)?;
                if let Some(else_block) = else_block {
                    self.block(else_block)?;
                }
            }
            Stmt::While(cond, body) => {
                self.expr(cond)?;
                self.block(body)?;
            }
            Stmt::ExprStmt(value) => self.expr(value)?,
            Stmt::Return(value) => {
                // whether a `return` carries a value, and whether its function declares a return type,
                // are both right there in the source. only the value's TYPE has to wait for runtime
                if let Some((name, has_ret_type)) = &self.current_fn {
                    match (value.is_some(), *has_ret_type) {
                        (false, true) => {
                            return Err(LangError::new(
                                line,
                                col,
                                format!(
                                    "'{}': declared a return type but returned no value.",
                                    name
                                ),
                            ));
                        }
                        (true, false) => {
                            return Err(LangError::new(
                                line,
                                col,
                                format!(
                                    "'{}': returned a value but has no declared return type.",
                                    name
                                ),
                            ));
                        }
                        _ => {}
                    }
                }
                if let Some(value) = value {
                    self.expr(value)?;
                }
            }
            Stmt::Break | Stmt::Continue => {}
            // the parser only accepts function declarations at the top level,
            // and resolve() handles those before they ever reach this method
            Stmt::FnDecl(_) => {}
        }
        Ok(())
    }

    fn expr(&mut self, expr: &mut ExprNode) -> Result<(), LangError> {
        let (line, col) = (expr.line, expr.col);
        match &mut expr.node {
            Expr::Literal(Literal::Array(items)) => {
                for item in items {
                    self.expr(item)?;
                }
            }
            Expr::Literal(_) => {}
            Expr::Variable(var) => {
                let message = format!("Undeclared variable '{}'.", var.name);
                var.slot = self.resolve_name(&var.name, (line, col), message)?;
            }
            Expr::Unary(_, operand) => self.expr(operand)?,
            Expr::Binary { left, right, .. } => {
                self.expr(left)?;
                self.expr(right)?;
            }
            Expr::Call(f, args) => {
                // builtins were already recognized by the parser (insane macro hack in ast.rs btw)
                if let Callee::Unresolved = f.callee {
                    let Some(&index) = self.functions.get(&f.name) else {
                        return Err(LangError::new(
                            line,
                            col,
                            format!("Call to undeclared function '{}'.", f.name),
                        ));
                    };
                    f.callee = Callee::User(index);
                }
                let got = args.len();
                match f.callee {
                    Callee::User(index) if got != self.param_counts[index] => {
                        return Err(LangError::new(
                            line,
                            col,
                            fn_arg_count_message(&f.name, self.param_counts[index], got),
                        ));
                    }
                    Callee::Builtin(b) => builtin_arg_count(b, got)
                        .map_err(|message| LangError::new(line, col, message))?,
                    _ => {}
                }
                for arg in args.iter_mut() {
                    self.expr(arg)?;
                }
            }
            Expr::Index(target, index) => {
                self.expr(target)?;
                self.expr(index)?;
            }
            Expr::MethodCall {
                target,
                method,
                args,
            } => {
                self.expr(target)?;
                let got = args.len();
                let message = match method.method {
                    Some(m) if got == m.arg_count() => None,
                    Some(Method::Pop) => Some(format!("'pop' expects 0 arguments, got {}.", got)),
                    Some(m) => Some(format!(
                        "'{}' expects exactly 1 argument, got {}.",
                        m.name(),
                        got
                    )),
                    None => Some(format!(
                        "Unknown method '{}'. The only methods are push, pop and remove, and only arrays have them.",
                        method.name
                    )),
                };
                if let Some(message) = message {
                    return Err(LangError::new(line, col, message));
                }
                for arg in args.iter_mut() {
                    self.expr(arg)?;
                }
            }
        }
        Ok(())
    }
}

/// the message for a user function called with the wrong number of arguments.
/// the evaluator's safety net uses it too, so the wording only lives here
pub(crate) fn fn_arg_count_message(name: &str, params: usize, got: usize) -> String {
    let s = if params == 1 { "" } else { "s" };
    format!("'{name}' expects {params} argument{s}, got {got}.")
}

/// the valid argument counts for each builtin, each one matches an inclusive (min, max) range.
/// if you wonder why I didn't put a `_` to avoid the boilerplate,
/// it's so a new builtin can't sneak in without me settling a count
const fn builtin_arg_range(b: Builtin) -> Option<(usize, usize)> {
    // I'm using ranges since some functions (only `exit()` for now)
    // have a variable length of valid argument counts.
    // some functions in the future could have variable argument length, so this design is easily
    // expandable
    match b {
        // the parser already matched these against their format string's placeholders
        Builtin::Print | Builtin::Println | Builtin::Format => None,
        Builtin::Elapsed => Some((0, 0)),
        Builtin::Exit => Some((0, 1)),
        Builtin::Len
        | Builtin::Sleep
        | Builtin::Typeof
        | Builtin::Input
        | Builtin::Parse
        | Builtin::Fread => Some((1, 1)),
        Builtin::Strslice | Builtin::Fwrite => Some((3, 3)),
    }
}

// this runs at compile time, so a backwards range (where min > max) fails the build.
// for some reason for loops aren't allowed in const code yet, hence the awkward use of a while loop
const _: () = {
    let mut i = 0;
    while i < Builtin::ALL.len() {
        if let Some((min, max)) = builtin_arg_range(Builtin::ALL[i])
            && min > max
        {
            panic!("{}", Builtin::ALL[i].name());
        }
        i += 1;
    }
};

/// checks a builtin call's argument count, which is all in the source.
pub(crate) fn builtin_arg_count(b: Builtin, got: usize) -> Result<(), String> {
    let Some((min, max)) = builtin_arg_range(b) else {
        return Ok(());
    };
    if (min..=max).contains(&got) {
        return Ok(());
    }
    // this can't possibly underflow,
    // the compile-time check above already rejects any min > max
    let count = match max - min {
        0 => min.to_string(),
        1 => format!("{min} or {max}"),
        _ => format!("{min} to {max}"),
    };
    let s = if (min, max) == (1, 1) { "" } else { "s" };
    Err(format!(
        "'{}' expects {count} argument{s}, got {got}.",
        b.name()
    ))
}
