# imi new types (draft)

status: **idea / draft**. only the items marked *decided* are settled, everything else can still change. target: **imi-lang 2.2**, with the checks moving to compile time in **3.0**.

three new things, designed together because they lean on each other:

- **tuples** `(T1, T2, ...)`: fixed-size, mixed types, no names. mainly for returning more than one value.
- **unit** `()`: the empty tuple. replaces `void` and becomes a real value.
- **structs** `struct Name { ... }`: named fields, like C. for data that sticks around.

## where things stand

| topics                                                 | status            | section                                           |
| ------------------------------------------------------ | ----------------- | ------------------------------------------------- |
| tuple syntax `(T1, T2, ...)`, fixed shape, mixed types | *decided*         | [tuple basics](#tuple-basics)                     |
| tuples matched by shape                                | *decided*         | [matching by shape](#matching-by-shape)           |
| tuple fields read with `.0`, `.1`, ...                 | *decided*         | [field access](#field-access)                     |
| comparing different shapes is an error                 | *decided*         | [equality](#equality)                             |
| no ordering (`<`, `>`) on tuples                       | *decided*         | [equality](#equality)                             |
| writing fields of `var` tuples                         | *decided*         | [mutability](#mutability)                         |
| `int` → `float` promotion inside tuples                | *decided*         | [promotion](#promotion)                           |
| 1-tuples don't exist                                   | *decided*         | [1-tuples](#1-tuples)                             |
| `typeof` gives the shape, `len` gives the arity        | *decided*         | [small stuff](#small-stuff)                       |
| destructuring, tuples only, with `_` and nesting       | *decided*         | [destructuring](#destructuring)                   |
| destructuring in plain assignment `(a, b) = (b, a);`   | *decided*         | [destructuring](#destructuring)                   |
| compound destructuring `(a, b) += (1, 1);`             | *decided*         | [compound destructuring](#compound-destructuring) |
| pattern assignment = one assignment after another      | *decided*         | [evaluation order](#evaluation-order)             |
| rest pattern `..`, once per pattern, anywhere          | *decided*         | [rest pattern](#rest-pattern)                     |
| `_` is reserved                                        | *decided*         | [the `_` placeholder](#the-_-placeholder)         |
| `let _ = rhs;` throws a value away                     | *decided*         | [the `_` placeholder](#the-_-placeholder)         |
| `_` can't be a parameter name                          | *decided*         | [the `_` placeholder](#the-_-placeholder)         |
| `()` replaces `void` and is a storable value           | *decided*         | [unit](#unit-)                                    |
| `-> ()` is the same as no arrow                        | *decided*         | [unit](#unit-)                                    |
| `()` can be ordered (`() < ()` false, `() <= ()` true) | *decided*         | [unit](#unit-)                                    |
| structs with named fields, C-style                     | *decided*         | [structs](#structs)                               |
| empty structs allowed                                  | *decided*         | [empty structs](#empty-structs)                   |
| struct literals need `( )` right before a block        | *decided*         | [structs in conditions](#structs-in-conditions)   |
| fields can be tuple-typed, but no tuple structs        | *decided*         | [structs](#structs)                               |
| structs are nominal (the name is the identity)         | *decided*         | [nominal typing](#nominal-typing)                 |
| struct declarations top-level only, hoisted            | *decided*         | [declaring](#declaring)                           |
| literal rules (all fields, any order, source order)    | open, leaning yes | [building a struct](#building-a-struct)           |
| recursive structs (direct or mutual) are an error      | *decided*         | [recursion](#recursion)                           |
| `len` on structs is an error, printing shows fields    | *decided*         | [struct small stuff](#struct-small-stuff)         |
| lands in 2.2, checked at compile time in 3.0           | *decided*         | [2.2 vs 3.0](#22-vs-30)                           |

---

# tuples

## tuple basics

*decided:*

```rust
let pair: (int, str) = (1, "one");
let mixed = (3.5, true, [1, 2, 3]);   // inferred as (float, bool, array[int])

fn min_max(xs: array[int]) -> (int, int) {
    // ...
    return (low, high);
}
```

- the shape (how many fields, and the type of each) is fixed when the tuple is created and can never change. no pushing, no popping.
- fields can be any type, including arrays, structs and other tuples. arrays can hold tuples too: `array[(int, str)]`.
- a trailing comma, like `(1, 2,)`, is a syntax error, same as in array literals and argument lists.

## matching by shape

*decided:* two tuples with the same shape are the same type, no matter where or how they were built. this is called **structural typing**: a tuple has no name, so its shape *is* its identity.

```rust
let a = (1, "x");
let b: (int, str) = (2, "y");
a == b       // fine, both are (int, str), so this is just false
```

tuples with different shapes are not the same type, so `(int, str)` and `(str, int)` are different, and so are `(int, int)` and `(int, int, int)`.

## field access

*decided:* `t.0`, `t.1`, ... like rust.

```rust
let p = (10, "ten");
println("{}", p.0);   // 10
println("{}", p.1);   // ten

let nested = ((1, 2), 3);
println("{}", nested.0.1);   // 2
```

using `.` and not `[]` actually makes more sense. `[]` takes any expression (`arr[i + 1]`), but `.` only takes a literal number. so the syntax tells the reader "this position is fixed and known ahead of time", which is exactly what's true for tuples (rust and swift do it this way for the same reason). it also means `t.i` can't be valid, and an out-of-range index like `p.5` can be caught before the program runs once 3.0 has static types.

## destructuring

*decided:* only tuples can be destructured (structs can't). the pattern on the left must have exactly the same shape as the tuple on the right, field count included, otherwise it's an error. the only exception is the [rest pattern](#rest-pattern) `..`.

```rust
let (lo, hi) = min_max(nums);
var (name, score) = ("isma", 0);

let (_, _, msg) = check();          // check() -> (int, bool, str), only msg is kept
let ((a, b), c) = ((1, 2), 3);      // nested patterns are fine

let (x, y) = (1, 2, 3);             // ERROR, the pattern has 2 fields, the tuple has 3
let (p, p) = (1, 2);                // ERROR, the same name twice in one pattern
```

- `_` skips a field without binding anything (see [the `_` placeholder](#the-_-placeholder)).
- `let (...)` makes every name immutable, `var (...)` makes every name mutable.

*decided:* destructuring also works in plain assignment, which gives a swap without a temp variable:

```rust
var a = 1;
var b = 2;
(a, b) = (b, a);    // a is 2, b is 1
```

- the right side is evaluated completely first, then the values are assigned left to right. that's what makes the swap work (the exact order is in [evaluation order](#evaluation-order)).
- every target has to be assignable, so a `let` variable in there is an error, same as `x = ...` on a `let`.
- like every assignment it's a statement, so `let t = ((a, b) = (1, 2));` is still a syntax error.

### compound destructuring

*decided:* the compound operators (`+=`, `-=`, `*=`, `/=`, `^=`, `%=`) work with patterns too. each target gets combined with the matching field of the right side:

```rust
var a = 1;
var s = "hi";
(a, s) += (2, "!");          // a is 3, s is "hi!"
(a, s) += step;              // the right side can be any tuple expression
((a, b), c) -= ((1, 2), 3);  // nested patterns are fine
(a, _) += (1, 2);            // field 1 is evaluated, then skipped
(a, ..) *= (2, "x", true);   // .. works too, a is doubled
```

- same shape rules as plain destructuring: the pattern has to match the tuple exactly, apart from `..`.
- every pair is checked on its own, with the normal rules for that operator (promotion included). `(a, s) += ("x", 1)` is an error at the first pair.
- every target has to be assignable, and the same plain name twice (`(a, a) += ...`) is an error, like in `let` patterns.
- it does **not** give tuples operators. `t += (1, 1)` on a whole tuple and `(a, b) + (1, 1)` as an expression are still errors. the pattern form is a statement that's just shorthand for several assignments.
- if a pair fails halfway through, the targets before it have already been updated. in 2.2 that's a runtime error that ends the program anyway, and in 3.0 it's caught before anything runs.

### evaluation order

*decided:* an assignment to a pattern means exactly the same as writing the single assignments one after another, for `=` and every compound operator:

```rust
(t0, t1) op= rhs;

// is the same as
let tmp = rhs;
t0 op= tmp.0;
t1 op= tmp.1;
```

so each target (index expressions included) is only evaluated when its turn comes, after the targets before it have been assigned. every single step then follows the normal rules for that assignment.

```rust
var i = 0;
var arr = [0, 0, 0];
(i, arr[i]) += (1, 10);       // i is 1 by the time arr[i] runs, so arr is [0, 10, 0]
(arr[0], arr[0]) += (1, 2);   // arr[0] gets +1, then +2
(arr[0], arr[0]) = (1, 2);    // last write wins, arr[0] is 2
```

why: one rule for every assignment, aliasing needs no special case (it falls out of the order), and it's what rust and python do. the other options were evaluating every target first and then writing (go does this, but then `(arr[0], arr[0]) += (1, 2)` loses the `+1`), or making aliased targets an error (which can't ever be checked at compile time, since indices are runtime values). the cost is that `(i, arr[i])` sees the new `i`, which can surprise people.

note: this is a different order from a single indexed assignment. `a[i()] = v();` evaluates the index first and then the value, but in `(a[i()], b) = (v(), w());` the whole right side runs first, so `v` and `w` are called before `i`.

### rest pattern

*decided:* `..` skips any number of fields (zero included). it can go anywhere in a pattern (start, middle or end), but a pattern can have only one `..`. that's the same rule as rust's tuple patterns.

```rust
let (first, ..) = (1, "a", true, 2.0);         // first = 1
let (.., last) = (1, "a", true, 2.0);          // last = 2.0
let (first, .., last) = (1, "a", true, 2.0);   // first = 1, last = 2.0
let (a, b, ..) = (1, 2);                       // fine, .. matches nothing
let (.., x, ..) = t;                     // ERROR, two `..`
let (a, b, c, ..) = (1, 2);              // ERROR, 3 named fields but the tuple has 2
```

- names before the `..` bind from the front, names after it bind from the back. with only one `..` that's never ambiguous, and it always works because a tuple's length is always known.
- works in assignment and nested patterns too: `(a, ..) = t;`, `let ((x, ..), y) = ...`. each nested pattern gets its own single `..`.
- the skipped fields can't be given a name (rust only has `rest @ ..` in slice patterns, not tuple ones).

### open destructuring questions

- can the targets of an assignment be more than plain names, like `(arr[0], t.1) = (5, 6);`? leaning yes: anything that can go on the left of a plain `=` can go in the pattern.
- can a whole pattern carry a type annotation, `let (a, b): (int, float) = (1, 2);`? leaning yes, it's handy for promotion.
- `for` loops are also in 2.2 and their syntax isn't settled. something like `for (i, x) in ...` would reuse the same pattern syntax, so the two should be designed together.

## equality

*decided:* comparing two tuples with different shapes is an error (a compile error in 3.0). comparing two things that can never be equal is almost always a bug, and imi already makes `1 == "a"` and `[1] == ["a"]` errors. same shape with different values is just `false`.

```rust
(1, "a") == (1, "a")     // true
(1, "a") == (2, "a")     // false
(1, "a") == (1, 2, 3)    // ERROR, different shapes
```

*decided:* no ordering. `(1, 9) < (2, 0)` is an error. rust orders tuples left to right, but then every field would need a type that can be ordered against the matching field on the other side, and arrays have no ordering either. it can always be added later, but removing it can't.

## mutability

*decided:* same rules as arrays. a `var` tuple lets you write fields, a `let` tuple is fully frozen, nested stuff included. writing a field never changes the tuple's type or shape, only the values in it.

```rust
var t = (1, [1, 2]);
t.0 = 5;          // fine
t.0 += 1;         // fine
t.1[0] = 9;       // fine
t.1.push(3);      // fine
t.0 = "five";     // ERROR, field 0 is int

let u = (1, 2);
u.0 = 5;          // ERROR, u is let
```

## promotion

*decided:* like arrays, tuples promote `int` → `float` field by field, recursively:

```rust
let t: (float, str) = (1, "a");   // 1 becomes 1.0
(1, 2) == (1.0, 2)                // true, compared numerically
```

related: an untyped `[]` inside a tuple can't be inferred, same as `[[], []]` today. `let t = (1, []);` is an error, `let t: (int, array[int]) = (1, []);` is fine.

## 1-tuples

*decided:* there are no 1-tuples, they're useless. `(x)` stays plain parentheses around an expression, and `(x,)` is a syntax error (trailing comma). in a type, `(int)` is an error too (leaning), since it would only look like a 1-tuple.

## small stuff

*decided:*

- **`typeof`** returns the shape in type syntax: `typeof((1, [true]))` is `"(int, array[bool])"`.
- **`len(t)`** returns the number of fields: `len((1, "a", 2.0))` is `3`.

leaning:

- **printing** works like arrays, with `(` `)` instead of `[` `]` and strings without quotes: `println("{}", (1, "a"));` prints `(1, a)`.
- **iterating:** tuples can't be looped over, since the fields have different types. that's what arrays are for.

---

# unit `()`

*decided:* `()`, the empty tuple, replaces `void`. it's both a type and the one value of that type, and unlike `void` you can store it, pass it around and print it. this is how rust does it.

```rust
fn greet(name: str) {
    println("hi {}", name);
}

let nothing: () = greet("isma");   // fine, nothing is ()
let also = println("x");           // fine, also is ()
println("{}", nothing);            // ()
typeof(nothing)                    // "()"
len(nothing)                       // 0, it's the 0-tuple
() == ()                           // true
() < ()                            // false
() <= ()                           // true
```

*decided:* `()` can be ordered, like in rust. it only has one value, so it's always equal to itself: `<` and `>` give `false`, `<=` and `>=` give `true`. this is the one exception to "tuples have no ordering". `()` is special anyway (it's built in, every function without `->` returns it, and it replaces `void`), and with no fields there's nothing to type-check. comparing `()` with anything that isn't `()` is still an error.

- a function without a `->` returns `()`. so do `print`, `println`, `sleep` and `fwrite`. `exit` still never returns at all.
- writing `-> ()` means exactly the same as leaving the arrow off.
- in such a function, both `return;` and `return ();` are allowed, and so is `return f();` when `f` also returns `()`. right now `return <value>;` in a function without `->` is a static error. that rule becomes "the value has to be `()`", which is a runtime check in 2.2 and a static one in 3.0.
- a function with a real return type (`-> int`) still errors when it reaches its end without returning, same as now.
- `void` was never something you could write in imi source, only a word in the spec, so nothing breaks. using the result of a void call simply stops being an error. the spec mentions `void` at lines 740, 821, 968, 1209 and 1234 (as of 2.0), and those need rewriting.

---

# structs

*decided:* structs work like C: a name, plus named fields with types. that's it. no methods, no tuple structs (`struct P(int, int)`), no generics, and no destructuring. a field can have any type, including tuples, arrays and other structs.

```rust
struct Player {
    name: str,
    score: int,
    pos: (float, float),
    inventory: array[str]
}
```

## declaring

*decided:* a struct is declared with the `struct` keyword. a statement that starts with `struct` is always a declaration.

*decided:* declarations are top-level only and hoisted like functions, so a struct can be used before it's declared and two structs can mention each other in any order.

maybe in 3.0: allowing structs (and functions) to be declared inside blocks. it can't affect performance, since names are all resolved at compile time, and it wouldn't break anything, since it only allows more programs.

leaning:

- struct names live in their own namespace, next to the function and variable namespaces. a type position (`let p: Player`) or a literal (`Player { ... }`) always means the struct.
- two structs with the same name, or the same field twice in one struct, are errors.
- a trailing comma after the last field is a syntax error, like parameter lists.

## building a struct

the value is built with rust's syntax, no keyword:

```rust
let p = Player {
    name: "isma",
    score: 0,
    pos: (0.0, 0.0),
    inventory: []
};

println("{}", p.name);     // isma
println("{}", p.pos.1);    // 0
```

leaning:

- every field has to be given exactly once. a missing field, an extra field, or the same field twice is an error. there are no default values.
- fields can be given in any order, but they're evaluated in the order they're written in the literal.
- no field shorthand (`Player { name, score }`) for now. the condition rule below would allow adding it later.

## empty structs

*decided:* a struct can have no fields at all, as a "labelled unit type". it has exactly one value, so two of them are always equal. what it's for is being a distinct type you can require:

```rust
struct Confirmed {}

fn launch(token: Confirmed) {
    // ...
}

launch(Confirmed {});
Confirmed {} == Confirmed {}    // true
```

these get a lot more useful if imi ever gets enums ("one of several states"), but they're fine on their own too.

**open, leaning error:** ordering. `Idle {} <= Idle {}` would make as much sense as `() <= ()`, but empty structs are user-defined structs, not a built-in, so they follow the struct rule: no ordering.

## structs in conditions

*decided:* in the expression right before a block (`if`, `else if`, `while`, and later the iterable of a `for`), a struct literal has to be wrapped in `( )`. that's rust's rule.

```rust
let s = Idle {};                            // fine
if state == (Idle {}) { ... }               // fine
if state == Idle {} { ... }                 // ERROR
if is_idle(Idle {}) { ... }                 // fine, it's already inside the call's ( )
while pts[0] == (Point { x: 0.0, y: 0.0 }) { ... }
```

why: conditions don't need parentheses in imi, and `if done {}` (an empty block) is already valid. so in `if state == Idle {} {`, the parser can't tell whether `{}` is an empty `Idle` or the `if`'s body. anywhere else, `Name {` can only start a struct literal, since no other valid code has an identifier followed directly by `{`.

the restriction stops applying inside any `()`, `[]` or call arguments, because the block can't start until those close.

## nominal typing

*decided:* tuples are structural (the shape is the identity). structs are **nominal**: the *name* is the identity. two structs with identical fields are still different types:

```rust
struct Point { x: float, y: float }
struct Vec2  { x: float, y: float }

let p = Point { x: 1.0, y: 2.0 };
let v: Vec2 = p;          // ERROR, a Point is not a Vec2
p == Vec2 { x: 1.0, y: 2.0 }   // ERROR, different types
```

that's the whole point of naming a type. it's also what makes empty structs useful at all: `Confirmed {}` and `Cancelled {}` have the same (empty) shape, so under structural typing they would be the same type.

## struct equality, mutability, promotion

leaning, all following tuples:

- two values of the same struct are compared field by field. different structs is an error (see above). no ordering.
- a `var` struct lets you write fields (`p.score += 1;`, `p.inventory.push("map");`), a `let` struct is fully frozen. writing a field never changes the struct's type.
- `int` → `float` promotion works field by field: `Point { x: 1, y: 2 }` stores `1.0` and `2.0`.
- assignment and arguments are by value, like everything else: copying a struct copies all of it.

## recursion

*decided:* a struct that contains itself can never be built, because imi has no null or `Option` to end the chain. so it's an error. the general rule:

> a struct is an error if it can reach itself through its fields without going through an array.

```rust
struct Node { value: int, next: Node }      // ERROR, impossible to construct
struct A { b: B }
struct B { a: A }                           // ERROR, same thing through two structs
struct P { pair: (int, P) }                 // ERROR, a tuple holds its fields directly
```

- tuples don't break the chain, nested ones included (`((P, int), str)`), since the tuple holds the struct directly.
- arrays do, since an array can start out empty. that's true even if only one step of a bigger cycle goes through an array.
- empty structs have no fields, so they can't be part of a cycle.

```rust
struct Tree { value: int, children: array[Tree] }   // fine

let leaf = Tree { value: 1, children: [] };
let root = Tree { value: 0, children: [leaf] };

struct X { y: Y }
struct Y { xs: array[X] }                           // fine, the cycle goes through an array
```

rust has the same error (E0072, "recursive type has infinite size"), but for a different reason. in rust it's about memory layout, the size would be infinite. imi values live behind the interpreter's own heap types, so size isn't the problem. the problem is that no value can ever be built.

how I think it could be checked: building a graph where every struct points to the structs it directly contains (looking inside tuple types, stopping at `array[...]`), then look for cycles with a depth-first search. if the search reaches a struct that's still on the current path, the part of the path from that struct back to it is the cycle. structs are top-level and hoisted, so the whole graph is known before the program runs, and this is a static error already in 2.2.

how it's reported:

- the error names the path, like `A.b -> B.a -> A`.
- every cycle is reported once, not once per struct in it.
- a struct that only *contains* a recursive one (`struct D { a: A }`) gets no error of its own. it can't be built either, but fixing the cycle fixes it too, so the extra error would just be noise.
- unknown struct names in field types are checked first, so the cycle check only ever sees real structs.

if imi ever gets enums or an `Option` (probably won't), those would break the chain too (they have a case without the struct in it), so the rule would become "through an array or anything with an empty case".

## struct small stuff

*decided:*

- **`len(p)`**: error. unlike a tuple's arity, a struct's field count isn't something you'd ask for. (if it ever existed, it would just return the number of fields.)
- **printing**: every field with its value, rust's debug style: `Player { name: isma, score: 0, pos: (0, 0), inventory: [] }`, and `Confirmed {}` for an empty struct.

leaning:

- **`typeof(p)`**: `"Player"`, the struct's name.

---

# the `_` placeholder

*decided:* `_` becomes reserved. you can't have a variable called just `_`, and you can't read it. it only means "skip this field" in a pattern. names like `_x` or `__count` are still normal identifiers.

```rust
let (_, hi) = min_max(nums);   // fine
let _ = f();                   // fine, the result is thrown away
println("{}", _);              // ERROR, _ can't be read
```

*decided:* `let _ = rhs;` throws away a value on purpose, whatever the right side is (a function's return value, or anything else). it's just a pattern that is nothing but a `_`. the right side is still evaluated completely, so its side effects happen as usual, only the result isn't bound to anything. `f();` on its own already does the same, `let _ =` just says "I know this returns something and I don't want it".

why it has to be special: imi allows redeclaring a name in the same scope. if `_` were a normal name, `let (_, _, msg)` would quietly bind `_` twice. then `let (a, a) = ...` couldn't be an error either.

technically this breaks code that uses `_` as a variable name, but 2.2 already adds new reserved words (`struct`, and `for` with the loops), and no imi program in the repo uses `_` as a name.

*decided:* `_` can't be a parameter name, so `fn launch(_: Confirmed)` is an error. parameters aren't patterns in imi, and allowing it would just add special cases (`fn f(_: int, _: int)` would have to dodge the duplicate parameter rule) for no real gain. rust needs it for trait methods, closures and unused-variable warnings, and imi has none of those. a parameter that's never read can just have a normal name, like `token: Confirmed`. if imi ever gets function values, this could be allowed later without breaking anything.

---

## 2.2 vs 3.0

*decided:* all of this lands in 2.2 along with the other planned features. in 2.2 the shape and type checks happen at runtime, like everything else in 2.x. in 3.0, once type checking is static, they become compile-time errors and cost nothing at runtime. the syntax and meaning don't change between the two, only *when* errors get reported.

some checks only depend on what's written in the source, so they can be static errors already in 2.2 (the resolver could do them): an unknown struct name, a missing or extra field in a literal, the same name twice in a pattern, reading `_`, and a recursive struct (direct or mutual).

## implementation notes

just so they don't get lost:

- `t.0.1` is a lexer trap: `0.1` gets lexed as one float. rust hit the exact same thing. simplest fix in a hand-written lexer: if the last token was a `.`, read only the digits and don't take the fraction.
- `.` is currently method-call only in the parser. after this: `.` followed by a number is a tuple field, `.name(` is a method call, and `.name` without a `(` is a struct field. no clash, since method names can't start with a digit and functions aren't values.
- `()` as an expression needs its own case where the parser handles `(`. today empty parentheses are a syntax error.
- the struct literal rule is one flag in the parser: "struct literals are not allowed here". it gets set while parsing an `if`/`while` condition, cleared when entering `(`, `[` or call arguments, and restored when leaving them.
- `(a, b) = ...` starts like an expression statement. parse the left side as an expression, and if a `=` (or a compound operator) follows, turn it into a pattern (and error if it isn't a valid one).
- pattern assignment is pure desugaring: one hidden temp for the right side, then ordinary single assignments. the 3.0 VM doesn't need a new instruction for it.
- new reserved words: `struct` and `_`. new token: `..`.
- if `for` ever gets ranges like `0..10`, the lexer has to make sure `0..` isn't read as the start of a float. that can't happen in patterns, since a number never comes right before `..` there.
