mod builtins;
mod expressions;
mod functions;
mod indexing;
mod statements;
mod types;
mod value;

pub use types::{coerce_value_to_type, type_name, value_matches_type};
pub use value::{ImiStr, Value};

use crate::ast::FnDecl;
use crate::ast::Stmt;
use crate::ast::StmtNode;
use crate::environment::Environment;
use crate::error::LangError;
use crate::resolver;
use crate::stack::stack_address;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

// the stack went from 8MB to 256MB (32x), but I'm growing the limit to 25x
// in order to leave some headroom for functions that use more stack per call
/// how deep user recursion is allowed to go.
/// (not so) conservative (anymore) on purpose: each call in imi costs a surprising amount of rust stack
/// (eval() itself recurses for every subexpression), and past this limit I'd rather
/// report a clean error than let the process die with a native stack overflow
const MAX_CALL_DEPTH: usize = 512 * 25;

// sadly, MAX_CALL_DEPTH alone wasn't enough to stop crashes in all cases.
// so, for instance,
// 12,000 calls of a function returning `0+(0+(...f(n-1)))` used to overflow the native stack
// before reaching the limit.
/// how much of the stack a call must leave free for the function body it's about to run.
/// the stack a call needs grows with how deeply its body nests.
/// the parser caps nesting at MAX_NESTING levels, and a body nested
/// that deeply was measured at approx. 43MB of stack in a debug build (around 8MB in release),
/// so this covers any single body with room to spare.
/// simple recursion still reaches MAX_CALL_DEPTH (~165MB in debug), so that's good
const STACK_RESERVE: usize = 64 * 1024 * 1024;

/// how statements report control flow to whoever called them.
/// instead of unwinding the rust stack for break/continue/return, every statement
/// returns one of these as a plain value, and exec_stmt/exec_block propagate them
/// upward until the loop or function that owns them consumes them.
/// Return(None) is a bare `return;`, which becomes Value::Void at the call site
#[derive(Debug, Clone, PartialEq)]
enum Outcome {
    Normal,
    Break,
    Continue,
    /// the (line, col) is where the `return` statement is, so errors about the returned value can point at it
    Return(Option<Value>, (usize, usize)),
}

/// functions belong to a different namespace than variables
/// this is particularly relevant since things like:
/// ```text
/// fn foo() {}
///
/// let foo: int;
/// ```
/// are completely fine because the function `foo()` and variable `foo`
/// are in different namespaces and don't collide with each other
///
/// the resolver turns every call into an index into this table, so calling a function no longer
/// looks its name up in a HashMap (which probably cost some performance, though I never benchmarked it).
/// each declaration is wrapped in `Rc` so a call is a refcount bump
/// instead of deep cloning the AST body (functions are read-only once the program starts)
type FnTable = Vec<Rc<FnDecl>>;

/// the interpreter state: the function table, the program timer, the recursion depth,
/// and where the stack started (so it knows when it's running low)
pub struct Interpreter {
    functions: FnTable,
    /// `Instant` is necessary for the function `elapsed()` to be supported
    start: Instant,
    /// current recursion depth, so runaway recursion dies as a LangError
    /// instead of a native stack overflow (which bypasses ALL of our error machinery)
    call_depth: usize,
    /// where the stack was when the interpreter started, see STACK_RESERVE
    stack_base: usize,
}

impl Interpreter {
    /// in here we initialize the function table and start the timer
    /// we will call `self.start.elapsed()` whenever the interpreter
    /// encounters a function call to the builtin function `elapsed()`
    pub fn new() -> Self {
        Self {
            functions: Vec::new(),
            start: Instant::now(),
            call_depth: 0,
            stack_base: stack_address(),
        }
    }

    /// true once a call no longer has STACK_RESERVE left for its body.
    /// abs_diff because the stack grows downwards on every platform rust supports, but why assume
    fn stack_is_low(&self) -> bool {
        self.stack_base.abs_diff(stack_address()) > crate::STACK_SIZE - STACK_RESERVE
    }

    // this interpreter is multi-pass, and this is what each pass does:
    pub fn interpret(&mut self, mut program: Vec<StmtNode>) -> Result<(), LangError> {
        // pass 1: find every function declaration BEFORE running anything.
        // this is hoisting. it's what lets a function defined at the bottom of the
        // file be called from the top. the FnTable living on the interpreter (not
        // inside the environment) is also what makes recursion work for free
        let mut fn_index: HashMap<String, usize> = HashMap::new();
        for stmt in &program {
            if let Stmt::FnDecl(decl) = &stmt.node {
                // same spirit as the parser's duplicate-parameter check: two
                // functions sharing a name would otherwise silently last-wins,
                // with the earlier declaration vanishing with no error at all
                if fn_index.contains_key(&decl.name) {
                    return Err(
                        stmt.error(format!("Function '{}' is already declared.", decl.name))
                    );
                }
                fn_index.insert(decl.name.clone(), fn_index.len());
            }
        }

        // pass 2: match every variable to its declaration and every call to its function
        // (see the new resolver.rs). this is also where undeclared names are reported,
        // still before a single statement runs
        let frame_size = resolver::resolve(&mut program, &fn_index)?;

        // the function declarations move out of the program into the function table,
        // in the same order the resolver numbered them
        let mut top_level = Vec::with_capacity(program.len());
        for stmt in program {
            match stmt.node {
                Stmt::FnDecl(decl) => self.functions.push(Rc::new(decl)),
                _ => top_level.push(stmt),
            }
        }

        // pass 3: run everything that isn't a function declaration.
        // the top-level scope is never closed, so it doesn't go through exec_block
        let mut env = Environment::new(frame_size);
        for stmt in &top_level {
            self.exec_stmt(stmt, &mut env)?;
        }
        Ok(())
    }
}
