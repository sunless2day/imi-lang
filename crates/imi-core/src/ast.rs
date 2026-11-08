// in this module, spanned wraps around multiple types
// which is proof of why using generics earlier was a good idea

use crate::{evaluator::ImiStr, token::Spanned};
use std::rc::Rc;

#[derive(Debug, Clone)]
pub enum Literal {
    Int(i64),
    Float(f64),
    /// built once by the parser, so evaluating the literal is just a refcount bump
    Str(Rc<ImiStr>),
    Bool(bool),
    /// an array literal is simply a list of expressions
    Array(Vec<ExprNode>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Int,
    Float,
    Str,
    Bool,
    /// classic recursive type error
    /// an enum variant can't contain itself directly because the size would be infinite
    /// but storing it as a heap pointer solves the issue because pointers have a known, finite size
    Array(Box<Self>),
}

// the three operator enums below are `Copy` now. they're tiny tags with no data inside,
// so handing them around by value is just as cheap as a reference (cheaper, even), and it means
// the evaluator's functions take a plain `BinaryOp` instead of a `&BinaryOp` everywhere
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Mod,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AssignOp {
    Assign,
    AddEq,
    SubEq,
    MulEq,
    DivEq,
    PowEq,
    ModEq,
}

pub type ExprNode = Spanned<Expr>;

/// simply stores a variable's name as it appears in the source and the slot it lives in
///
/// the parser only knows the name of a variable but never which declaration it belongs to.
/// the resolver (see resolver.rs) then works out which declaration the name refers to
/// and stores that declaration's slot, an index into the frame of the imi function the
/// variable appears in (or of the top-level code, if it's outside any function).
/// at runtime a variable is then just `frame[slot]`, instead of hashing its name and searching
/// every enclosing scope on every single read (which is expensive, duh)
///
/// a name that doesn't refer to any declaration (meaning, using a variable that was never declared)
/// makes the resolver reject the whole program before it runs, so it never reaches the evaluator.
/// so by the time the evaluator sees a VarRef, `slot` is always valid,
/// and reading a variable doesn't even need to check for that.
/// (between parsing and resolving it's UNRESOLVED, see why down below)
#[derive(Debug, Clone)]
pub struct VarRef {
    pub name: String,
    pub slot: usize,
}

impl VarRef {
    // (I thought of using a sumtype but this is a simpler fix ngl)
    /// a number so astronomically large that it can only be a placeholder.
    /// no frame is ever this big, so if the resolver ever misses a VarRef,
    /// `frame[slot]` panics, since `usize::MAX` can't be a valid index
    pub const UNRESOLVED: usize = usize::MAX;

    pub fn new(name: String) -> Self {
        Self {
            name,
            slot: Self::UNRESOLVED,
        }
    }
}

/// thanks to Rust's macro rules (which also happen to have a confusing syntax for me),
/// we can generate 3 things from a single template:
/// - the `Builtin` enum, with one variant per builtin
/// - `Builtin::ALL`, a constant slice containing every variant
/// - `Builtin::name()`, a method that returns a variant's name as it's written in imi
///
/// to add/remove a builtin you simply have to modify the `builtins!` call, which keeps all 3 in sync
macro_rules! builtins {
    ($($variant:ident => $name:literal),* $(,)?) => {
        // (I'm guessing that this used to cost some performance, though I never benchmarked it)
        /// every builtin function. the parser recognizes them by name, so calling one at runtime
        /// is a jump straight to its code instead of a string comparison against the list of names
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Builtin {
            $($variant),*
        }

        impl Builtin {
            pub const ALL: &[Self] = &[$(Self::$variant),*];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name),*
                }
            }
        }
    };
}

builtins! {
    Print => "print",
    Println => "println",
    Format => "format",
    Len => "len",
    Strslice => "strslice",
    Sleep => "sleep",
    Typeof => "typeof",
    Elapsed => "elapsed",
    Input => "input",
    Parse => "parse",
    Exit => "exit",
    Fread => "fread",
    Fwrite => "fwrite",
}

impl Builtin {
    /// helps us keep users from declaring a function with a builtin's name
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|b| b.name() == name)
    }

    /// names that aren't builtins YET, but are planned to be. user functions can't occupy them now,
    /// so adding the real builtins later doesn't break programs that happened to use these names
    /// (why would you name your functions this? even better yet, who even is using this language?)
    pub const RESERVED: &[&str] = &["round", "floor", "ceiling", "truncate"];
}

/// where a call goes, decided before the program runs instead of on every call
#[derive(Debug, Clone, Copy)]
pub enum Callee {
    Builtin(Builtin),
    /// an index into the interpreter's function table
    User(usize),
    /// what the parser sets every call that isn't a builtin to. the resolver then either turns it
    /// into `User`, or rejects the program for calling an undeclared function, so the evaluator never sees it
    Unresolved,
}

/// a function name at a call site, plus what the parser and resolver worked out it refers to
#[derive(Debug, Clone)]
pub struct FnRef {
    pub name: String,
    pub callee: Callee,
}

// kinda ironic that you'd have to write boilerplate in order to write LESS boilerplate.
/// either way, we have a macro just like the one for `Builtin`.
/// it creates:
/// - an enum with the declared variants
/// - a method that yields a variant matching its literal name
/// - a method that returns the variant the same way it is called in imi as a literal
/// - a method that returns the argument count the imi method expects
macro_rules! methods {
    ($($variant:ident => $name:literal, $args:literal);* $(;)?) => {
        /// imagine I wrote the same explanation I did for `Builtin`
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Method {
            $($variant),*
        }

        impl Method {
            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)*
                    _ => None,
                }
            }

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name),*
                }
            }

            pub fn arg_count(self) -> usize {
                match self {
                    $(Self::$variant => $args),*
                }
            }
        }
    };
}

methods! {
    Push => "push", 1;
    Pop => "pop", 0;
    Remove => "remove", 1;
}

/// a name field is kept since unknown method calls must be addressed by name when reporting an
/// error
#[derive(Debug, Clone)]
pub struct MethodRef {
    pub name: String,
    pub method: Option<Method>,
}

impl MethodRef {
    pub fn new(name: String) -> Self {
        Self {
            method: Method::from_name(&name),
            name,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Expr {
    Literal(Literal),
    Variable(VarRef),
    Unary(UnaryOp, Box<ExprNode>),
    /// for example: `a + b`
    Binary {
        left: Box<ExprNode>,
        op: BinaryOp,
        right: Box<ExprNode>,
    },
    /// functions can only be called by name (there is no function type in imi),
    /// so the callee is a name (resolved ahead of time), not an expression
    Call(FnRef, Vec<ExprNode>),
    /// (target, index), for example: `arr[i]`
    Index(Box<ExprNode>, Box<ExprNode>),
    /// for example: `arr.push(x)`, where `arr` is the target
    MethodCall {
        target: Box<ExprNode>,
        method: MethodRef,
        args: Vec<ExprNode>,
    },
}

/// a parameter is just an identifier and a type, like `a: int`
#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: Type,
}

pub type StmtNode = Spanned<Stmt>;

/// note that some parts are wrapped around an `Option<T>` precisely because they are optional
//
// v2.0 rewrite note: every variant here (and in `Expr`) with more than two fields used to be a plain tuple,
// like `IndexAssign(ExprNode, ExprNode, AssignOp, ExprNode)`. good luck remembering which ExprNode is which
// a month later (I sure didn't). so they got named fields instead, and now whatever matches on them
// actually says what it's grabbing. the two-field ones like `While(cond, body)` stayed as they were,
// those are still easy enough to read.
//
// I'll be honest tho, part of the point was the rewrite itself. you WILL forget how your own code works
// after some time (it happens to everyone, it's normal), and going back to restructure it keeps your brain
// acquainted with how everything fits together. it's also how you stumble upon new ways to declare things
//
// clippy kept nagging that `ExprStmt` ended in the enum's name... silly clippy
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone)]
pub enum Stmt {
    /// declares an immutable variable (assigning to it after it's initialized is an error)
    Let {
        var: VarRef,
        ty: Option<Type>,
        init: Option<ExprNode>,
    },
    /// declares a mutable variable
    Var {
        var: VarRef,
        ty: Option<Type>,
        init: Option<ExprNode>,
    },
    /// for example: `x += 2`
    Assign {
        var: VarRef,
        op: AssignOp,
        value: ExprNode,
    },
    /// for example: `arr[i] += 2`, where `arr` is the target and `i` the index
    IndexAssign {
        target: ExprNode,
        index: ExprNode,
        op: AssignOp,
        value: ExprNode,
    },
    Block(Vec<StmtNode>),
    If {
        cond: ExprNode,
        then_block: Vec<StmtNode>,
        else_block: Option<Vec<StmtNode>>,
    },
    While(ExprNode, Vec<StmtNode>),
    Continue,
    Break,
    Return(Option<ExprNode>),
    ExprStmt(ExprNode),
    FnDecl(FnDecl),
}

/// a function declaration. a function may return nothing, so the return type is optional
#[derive(Debug, Clone)]
pub struct FnDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub ret_type: Option<Type>,
    pub body: Vec<StmtNode>,
    /// how many variable slots a call to this function needs. filled in by the resolver
    pub frame_size: usize,
    /// where the function's name is in the source, for errors about the function as a whole
    /// (like reaching the end of its body without returning)
    pub line: usize,
    pub col: usize,
}

// I moved this block of code here instead of copy-pasting the same thing in different places
/// a little helper later used in the evaluator module
/// it simply maps an assignment operator to its respective operation... yeah, that's it
impl AssignOp {
    pub fn to_binary_op(self) -> Option<BinaryOp> {
        match self {
            Self::AddEq => Some(BinaryOp::Add),
            Self::SubEq => Some(BinaryOp::Sub),
            Self::MulEq => Some(BinaryOp::Mul),
            Self::DivEq => Some(BinaryOp::Div),
            Self::PowEq => Some(BinaryOp::Pow),
            Self::ModEq => Some(BinaryOp::Mod),
            Self::Assign => None,
        }
    }
}

// since we're getting new error messages now,
// I'm implementing the fmt method for our binary operator
/// (so an error says `5 * 3`, not `5 Mul 3`)
impl std::fmt::Display for BinaryOp {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let s = match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Pow => "^",
            Self::Mod => "%",
            Self::Eq => "==",
            Self::NotEq => "!=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::LtEq => "<=",
            Self::GtEq => ">=",
            Self::And => "and",
            Self::Or => "or",
        };
        write!(f, "{}", s)
    }
}

/// this is necessary for better error messages
impl std::fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Int => write!(f, "int"),
            Self::Float => write!(f, "float"),
            Self::Str => write!(f, "str"),
            Self::Bool => write!(f, "bool"),
            // rust infers inner's type as &Box<Type> so it naturally allows nesting
            Self::Array(inner) => write!(f, "array[{}]", inner),
        }
    }
}
