//! measuring how much of the interpreter thread's stack is in use.
//! the parser and the evaluator both recurse, so they both need to know when they're about to run out

/// reports the address of something on the current stack, to measure how much of it is in use.
///
/// puts a throwaway 1-byte marker at the current "top" (actually bottom) of the stack and returns its address.
/// `std::hint::black_box` disallows rustc from compiling it away simply because "it's not used"
///
/// inlining is NOT that big of a deal (without inlining, stack_is_low() would still get the
/// same difference when subtracting), but hey, why not when we could sit in the precise address? ;)
#[inline(always)]
pub(crate) fn stack_address() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker) as *const u8 as usize
}
