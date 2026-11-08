//! this module is the runtime's storage, I suppose (beatrice reference)
//! the evaluator will need to store things like variable states somewhere...
//! this is the place!

use crate::error::LangError;
use crate::{
    ast::{Type, VarRef},
    evaluator::{Value, coerce_value_to_type, type_name, value_matches_type},
};

pub struct Binding {
    pub value: Value,
    pub ty: Type,
    /// true if declared with `var`, false if declared with `let`
    /// (this is how my interpreter tells a let/var declaration apart)
    pub mutable: bool,
    /// sometimes an immutable variable can be declared and not initialized right away,
    /// the interpreter must know if it was initialized or not so something like:
    /// ```text
    ///  let x: int;
    ///
    ///  x = 15;
    /// ```
    /// won't raise a mutability error.
    /// the interpreter must know if a variable was initialized or not
    /// in order to safely "mutate" the state of an uninitialized variable
    pub is_initialized: bool,
}

impl Binding {
    /// what a slot holds before its declaration runs. the resolver guarantees nothing ever
    /// reads a slot before its declaration, so the type here never matters either
    fn empty() -> Self {
        Self {
            value: Value::Uninitialized,
            // just a dummy value
            ty: Type::Int,
            mutable: false,
            is_initialized: false,
        }
    }
}

// this used to be a Vec<HashMap<String, Binding>>, one map per scope,
// searched by name on every read (which was so expensive, gosh).
/// the resolver (new system to figure out scopes) now works out ahead of time which slot
/// each variable lives in, so a frame is just a `Vec` indexed by that slot.
///
/// scopes still need to be closed at runtime, tho. when a block ends, its variables have to let go of
/// their values, because of imi's CoW adaptation. if a finished block's `let copy = big_array;`
/// kept its reference alive, the next mutation of `big_array` would have to clone the whole array
/// just because a dead variable still shared it... pointless cloning, in other words
pub struct Environment {
    slots: Vec<Binding>,
    /// every slot declared so far, in order. a block remembers how long this was when it started,
    /// and frees everything declared after that point when it ends
    declared: Vec<usize>,
}

impl Environment {
    /// `frame_size` comes from the resolver: the most slots this code ever has in use at once
    pub fn new(frame_size: usize) -> Self {
        Self {
            slots: (0..frame_size).map(|_| Binding::empty()).collect(),
            declared: Vec::new(),
        }
    }

    /// marks the start of a block, so `end_scope` knows where to start cleaning from
    pub fn begin_scope(&self) -> usize {
        self.declared.len()
    }

    /// ends the block that `begin_scope` returned `start` for,
    /// dropping the values of everything declared inside it
    pub fn end_scope(&mut self, start: usize) {
        for slot in self.declared.drain(start..) {
            // overwriting the value makes Rust drop the old one first, which gives up its share
            // of any Rc it held (and frees the data, if that was the last share)
            self.slots[slot].value = Value::Uninitialized;
        }
    }

    pub fn declare(&mut self, slot: usize, value: Value, ty: Type, mutable: bool) {
        let is_initialized = !matches!(value, Value::Uninitialized);
        self.slots[slot] = Binding {
            value,
            ty,
            mutable,
            is_initialized,
        };
        self.declared.push(slot);
    }

    // slots always come from the resolver, which sized the frame to fit all of them,
    // so indexing here can't go out of bounds
    pub fn get(&self, slot: usize) -> &Binding {
        &self.slots[slot]
    }

    pub fn get_mut(&mut self, slot: usize) -> &mut Binding {
        &mut self.slots[slot]
    }

    /// this function takes a variable and a value (and also a line and column in case it needs to report
    /// an error) to assign the value to that variable. if the variable was declared, is mutable and the
    /// value to-be-assigned is of the same type, then the assignment is performed and its state is set
    /// to `initialized`. if the variable is immutable then it checks if it was already initialized and
    /// if not it assigns the value to the variable and sets its initialization state to true. if it
    /// was an initialized immutable then it returns an error.
    /// (assigning to an undeclared variable can't happen here, the resolver rejects it before the program runs)
    pub fn assign(
        &mut self,
        var: &VarRef,
        value: Value,
        line: usize,
        col: usize,
    ) -> Result<(), LangError> {
        let binding = &mut self.slots[var.slot];

        // assigning to an initialized `let` is the only failure that doesn't depend on the value
        if !binding.mutable && binding.is_initialized {
            return Err(LangError::new(
                line,
                col,
                format!(
                    "Cannot assign to '{}'. It was declared with 'let' and is already initialized.",
                    var.name
                ),
            ));
        }

        // int->float is imi's only implicit conversion (an untyped `[]` getting its element type
        // isn't one, nothing about the value changes, it's just inference),
        // and an assignment is handled the same way as a declaration, push and index assignment
        // (without this, `var x: float = 1;` works but a later `x = 2;` errors)
        let value = coerce_value_to_type(value, &binding.ty);
        if !value_matches_type(&value, &binding.ty) {
            return Err(LangError::new(
                line,
                col,
                format!(
                    "Cannot assign {} to '{}'. It was declared as {}.",
                    type_name(&value),
                    var.name,
                    binding.ty
                ),
            ));
        }
        binding.value = value;
        binding.is_initialized = true;
        Ok(())
    }
}
