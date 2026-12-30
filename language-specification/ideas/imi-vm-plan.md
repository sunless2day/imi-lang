# imi vm plan (draft)

status: **idea / draft**. only the items marked *decided* are settled, everything else can still change. target: **imi-lang 3.0**.

this is where the design for imi's bytecode virtual machine gets worked out. it's meant to be readable even if you've never built a vm (I hadn't either), so the basics are explained along the way.

## where things stand

| topics                                                       | status                                    | section                                             |
| ------------------------------------------------------------ | ----------------------------------------- | --------------------------------------------------- |
| bytecode vm replaces the evaluator                           | planned for 3.0                           | [the pipeline](#the-pipeline)                       |
| stack-based or register-based                                | *decided*: register                       | [stack vs register](#stack-based-vs-register-based) |
| type errors are caught before running, as their own category | planned                                   | [static typing](#static-typing)                     |
| `parse()` replaced by `parsable` + `parse_*`                 | planned (replaces the old `dynamic` idea) | [replacing `parse()`](#replacing-parse)             |
| `parsable` with a literal kind checked at compile time       | planned                                   | [compiling `parsable`](#compiling-parsable)         |
| `typeof` stays                                               | yes, even though it's mostly obsolete     | [`typeof` in 3.0](#typeof-in-30)                    |
| old evaluator kept behind a cargo flag                       | yes                                       | [the old evaluator](#the-old-evaluator)             |
| shape of `Instr`                                             | *decided*: 8 bytes                        | [shape of `Instr`](#shape-of-instr)                 |
| static rules for untyped `[]`                                | *decided*                                 | [exact static rules](#exact-static-rules)           |
| static rules for int -> float promotion                      | not settled                               | [open questions](#open-questions)                   |
| compiling the 2.2 features                                   | not settled                               | [open questions](#open-questions)                   |

## why

three reasons: chasing more performance, actually learning how language development works past a tree-walker, and making imi a more serious, usable language and not just a toy. most of the easy wins in performance for the tree-walker are already taken. there's still some room left (like allocations on every function call, and types being rebuilt at runtime), but the next big step is compiling programs to bytecode and running them on a virtual machine.

## expected roadmap for future updates

- **2.0:** what we got today
- **2.1:** `round`, `floor`, `ceiling`, `truncate` and `to_float` (see [the rounding draft](imi-rounding.md))
- **2.2:** tuples, `()`, structs, `for` loops and string methods like `split` (see [the new types draft](imi-new-types.md))
- **3.0:** the vm + static type checking

it's 3.0 and not 2.3 / 2.2.1 because moving type errors from runtime to static analysis changes the spec, and some programs that run today won't anymore.

## the pipeline

current design:

```text
lexer -> parser -> resolver -> evaluator (walks the AST)
```

planned design:

```text
lexer -> parser -> resolver -> type checker (new) -> compiler (new) -> vm (replaces the evaluator module)
```

- **type checker:** works out the type of every expression before anything runs, and reports type errors.
- **compiler:** turns the (now type-checked) AST into bytecode.
- **vm:** runs the bytecode.

## how a bytecode vm works

the evaluator walks the AST: to compute `a + b * 2` it recurses into nodes, follows `Box` pointers and passes `Result`s back up every level.

a vm splits that into two steps. first, the compiler turns the AST into a flat list of simple **instructions** (the bytecode). then the vm runs them in a single loop:

```rust
// just some rusty psuedocode
let mut pc = 0;
loop {
    match code[pc] {
        Instr::Add { .. } => { /* ... */ }
        Instr::Jump { target } => { pc = target; continue; }
        // ...
    }
    pc += 1;
}
```

`pc` is the **program counter**: the index of the next instruction to run. it normally goes up by one, and jumps work by setting it to something else. (the name comes from real CPUs, which have a hardware register for exactly this.) picking the right `match` arm for each instruction is called **dispatch**.

no recursion and no pointer-chasing, just "read instruction, execute it, next". it's basically assembly for a made-up CPU. `if` and `while` don't exist anymore at this level, they turn into jumps:

```text
0: LT        r2, r0, r1     ; r2 = i < n
1: JUMP_IF_F r2, 4          ; if r2 is false, pc = 4 (leave the loop)
2: ...body...
3: JUMP      0              ; pc = 0 (check the condition again)
4: ...after the loop...
```

in rust the bytecode can just be a `Vec<Instr>` where `Instr` is an enum, no need for raw bytes. (worth keeping `Instr` small so more of it fits in cache, see [shape of `Instr`](#shape-of-instr))

## stack-based vs register-based

there are two common ways to design the instructions. both run the same kind of loop, the difference is where instructions keep their intermediate values. example: `let c = a + b * 2;`

**stack-based** (CPython, the JVM, WebAssembly): instructions push values onto a stack and pop them off.

```text
LOAD  a      ; stack: [a]
LOAD  b      ; stack: [a, b]
CONST 2      ; stack: [a, b, 2]
MUL          ; stack: [a, b*2]
ADD          ; stack: [a+b*2]
STORE c      ; stack: []
```

**register-based** (Lua 5, Android's Dalvik): each instruction names exactly which slots ("registers") it reads and writes. here `a` is `r0`, `b` is `r1`, `c` is `r2`, and `r3` is a temporary.

```text
MUL r3, r1, #2    ; r3 = b * 2
ADD r2, r0, r3    ; c  = a + r3
```

|                          | stack                                             | register                                                  |
| ------------------------ | ------------------------------------------------- | --------------------------------------------------------- |
| instructions run         | more (6 above)                                    | fewer (2 above)                                           |
| size of each instruction | small                                             | bigger (holds operand numbers)                            |
| compiler                 | easy, walks the AST a lot like the evaluator does | harder, has to decide which register holds each temporary |
| speed                    | slower                                            | usually faster                                            |

register vms usually win because every dispatch has a fixed cost (mostly the `match` jump, which older CPUs especially predicted badly), so fewer instructions = fewer dispatches. "Virtual Machine Showdown: Stack vs Registers" (2005) measured ~47% fewer instructions executed and ~30% faster execution with registers. Lua moved from stack to registers in 5.0 for this reason.

***decided:* register-based.** the resolver already gives every variable a slot and the evaluator reads them as `frame[slot]`, so those slots already are registers. the compiler only has to hand out extra slots for temporaries like `b * 2`. imi has no closures either, which skips a lot of what makes Lua's compiler tricky.

stack-based would be the easier first build and would still clearly beat the tree-walker, but with the slots already there, most of the work that makes registers harder is done.

**the trap:** an instruction that reads a variable straight from its slot sees whatever is in there *when it runs*, not when the variable's turn came. methods can change an array in the middle of an expression:

```rust
var a = [5, 6, 2];
println("{}", a[a.pop()]);   // 2: `a` is read first, so the index applies to the old [5, 6, 2]
```

if the vm runs the `pop` and then indexes into `a`'s slot, it finds `[5, 6]` and reports an out-of-bounds error instead. `a == [a.pop()]` has the same problem. so when a later part of the expression calls a method on the same variable, the compiler has to copy the variable into a temporary first (copying an array is only an `Rc` bump).

### shape of `Instr`

*decided:* 8 bytes, with `u16` registers and `u32` jump targets. both of the big cases fit exactly: three registers (`ADD_INT r2, r0, r1`), or one register and a jump target (`JUMP_IF_F r2, 4`). constants that don't fit live in a table and are loaded by index.

a `const` assertion on `size_of::<Instr>()` keeps it that way, so a variant that's too big fails the build.

## static typing

planned: **type errors move from runtime to static analysis.** the current spec rule ("type violations are detected when the relevant statement or expression is evaluated") was a compromise forced by `parse`'s behavior (its return type depends on the text it gets, see [replacing `parse()`](#replacing-parse)), not something the language needs.

imi has no static type checker today, so this is a new pass (probably right after the resolver). once `parse()` is replaced, every expression in imi has a type that's known before the program runs, 100% deterministic, no `dynamic` anywhere. so every type-bound error can be checked and flagged ahead of time, and most of today's runtime errors move to a new type errors section of the spec.

a rough version of the future spec rule:

> type errors are reported before the program runs, after static errors.

*decided:* they're their own category, so the order becomes lexical, syntax, static, type, runtime. the spec reports a single error per program, and within a category it's the first one in the file. the type checker runs after the resolver, so if both were "static errors", an undeclared function on line 50 would be reported before a wrong type on line 3, which breaks that rule.

side effect: `if false { let x: int = "a"; }` becomes a compile error instead of running fine (today it runs, since the line never executes).

since every type is known, the vm only needs **typed instructions**: `ADD_INT r2, r0, r1` doesn't have to check what `r0` and `r1` are.

one catch: reading an unassigned variable is still a runtime error (`let a: int;`, assigned in only one branch), so there might be nothing in `r0` at all. the compiler knows which variables were declared without an initializer, so only reads of those get an extra "is this assigned?" instruction, and everything else pays nothing.

### replacing `parse()`

`parse` is the one built-in whose result type depends on runtime data: it returns an `int`, `float`, `bool` or `str` depending on what the text looks like. no checker can know the type of `let v = parse(input(...));` before the program runs, so it's the one thing keeping imi from being fully statically typed, and the reason type errors are runtime errors today (see [static typing](#static-typing)).

the plan (breaking, so 3.0): remove `parse` and add four built-ins with fixed return types:

| built-in                | returns | on bad input                       |
| ----------------------- | ------- | ---------------------------------- |
| `parsable(value, kind)` | `bool`  | never fails, it just returns false |
| `parse_int(value)`      | `int`   | runtime error                      |
| `parse_float(value)`    | `float` | runtime error                      |
| `parse_bool(value)`     | `bool`  | runtime error                      |

the pattern is "check, then convert":

```rust
let value = input("Enter a whole number: ");
if not parsable(value, "int") {
    println("input must be a whole number!");
    exit(1);
}
let value = parse_int(value);
println("{} ^ 2 is {}.", value, value ^ 2);
```

that's the same contract imi already uses everywhere else: the failure goes into a separate check instead of into the return value.

| runtime failure         | avoided by checking first with |
| ----------------------- | ------------------------------ |
| index out of bounds     | `len`                          |
| `pop` on an empty array | `len`                          |
| division by zero        | `!= 0`                         |
| a failed parse          | `parsable`                     |

the details:

- **three typed functions, not a type-name argument.** each `parse_*` has one fixed return type, so the checker needs no special rule for them.
- **why `parsable` and not `try_parse`:** it answers a yes/no question instead of attempting the conversion, `if parsable(line, "int")` reads like the question it asks. in rust and C# a "try" name usually means "attempt it and hand back the result", which this doesn't do.
- **`kind` can be any `str` expression, not only a literal.** the return type is always `bool`, so a non-literal `kind` doesn't hurt static typing, and it allows helpers like `ask(prompt, kind)` (example below).
- **valid kinds are exactly `"int"`, `"float"` and `"bool"`.** every string already is a string, so `"str"` is invalid, and there's no `parse_array`, so array types are invalid too.
- **an invalid `kind` is never just `false`**, otherwise a typo like `"itn"` would look exactly like bad user input. written as a literal it's a static error, anything else is checked when the call runs (a runtime error). see [compiling `parsable`](#compiling-parsable).
- **the accepted text is imi's literal syntax, plus an optional leading `-`** that counts as part of the number, same as today's `parse`: no surrounding whitespace, no leading `+`, no scientific notation, no `.5` or `5.`. `int` must fit in an `int`, `float` must be finite, `bool` is exactly `true` or `false`. `parsable(s, k)` is `true` exactly when the matching `parse_*` would succeed, and both should share the same text helpers so they can never disagree.
- **argument counts are static errors** (`parsable` takes 2, each `parse_*` takes 1), like every other built-in. argument types (a non-`str` value) are type errors, also caught before running, since the type checker ships in the same release.
- **`parse_float` accepts int-shaped text** (decided): `"3"` becomes `3.0`, matching int -> float promotion. so `parsable(line, "float")` alone covers "any number", and with the 2.1 rounding functions `round(parse_float(line))` gives an `int` whether the user typed `3` or `3.5`. rule of thumb: `parse_int` for "whole numbers only", `parse_float` (plus `round` if you need an int) for "any number". side note for the spec: a float can't hold every int past 2^53, so huge whole numbers get rounded (`"9007199254740993"` becomes `9007199254740992.0`), and `"99999999999999999999"` fails `parse_int` but works as a float.
- **the removed `parse`:** gone for good, no migration help line and no reserved name. nobody uses imi enough to be attached to it, so it's treated as if it never existed: calling `parse` is just a call to an undeclared function, and users are free to name their own functions `parse`.

a reusable helper, which is why `kind` isn't limited to literals:

```rust
fn ask(prompt: str, kind: str) -> str {
    var line = input(prompt);
    while not parsable(line, kind) {
        line = input("Invalid input, try again: ");
    }
    return line;
}

let age = parse_int(ask("Age: ", "int"));
let price = parse_float(ask("Price: ", "float"));
```

alternatives that were considered and dropped:

- **a `dynamic` type + `typeof` narrowing** (the previous version of this plan): `parse` would return `dynamic`, `let age: int = parse(...)` would compile to a `CHECK int` instruction, untyped results would need generic instructions (`ADD` instead of `ADD_INT`), and a `typeof` check would narrow the value inside an `if`, like TypeScript. way too much checker and vm complexity for one built-in, and it left open what happens when a narrowed `var` gets reassigned.
- **`Option`/`Result`:** needs sum types, which goes against imi's minimal type system.
- **fallback values:** a failure looks the same as real input that happens to equal the fallback.
- **out-parameters:** break "arguments are passed by value".
- **`parse(value, "int")` with the return type taken from the literal:** makes `parse` the only built-in whose return type comes from an argument.

decided:

- **`i64::MIN` is allowed:** `parse_int("-9223372036854775808")` gives an `int`, same as today's `parse`. writing it as a literal stays an error ("Invalid int literal '9223372036854775808'"), since there the `-` is a separate operator applied to a number that's already too big. input text has no operators, so the `-` is just part of the number. imi already accepts other edge cases rust is picky about (like `min % -1` being `0`), so this fits. how it's implemented is my personal battle.
- **error text:** a failed `parse_*` quotes the input, cut to ~40 characters followed by `...`. cut by chars, not bytes, or non-ASCII input panics on the slice.

### compiling `parsable`

`kind` may be a literal or a value only known at runtime, and the compiler can tell which one it got:

- **literal kind** (`parsable(line, "int")`): the resolver checks the literal, right next to the argument counts, so an invalid one is a static error. (the compiler can't be the one to report it: it runs after the type checker, so a type error would be reported before a static one.) the compiler then emits a dedicated instruction (something like `IS_INT r1, r0`). at runtime there's no string validation and no comparing against the 3 valid kinds, just the "does this text look like an int?" check.
- **anything else** (`parsable(line, kind)`): the check is delegated to the vm. a generic instruction compares `kind` against `"int"`, `"float"` and `"bool"` when it runs, and raises a runtime error for anything else.
- **constant propagation (dropped):** letting a `kind` that's known at compile time but isn't a literal also get the fast path. it wouldn't slow anything down at runtime (it's all compiler work, done once), but it's not worth the complexity:
  - the cheap version (`let kind = "int"; parsable(line, kind)`) almost never shows up, you'd just write the literal.
  - the case that would actually matter is a parameter, like `kind` inside `ask(prompt, kind)`. knowing its value there means inlining or specializing `ask` per call site, which is interprocedural analysis, way too much compiler for this.
  - the gain is tiny anyway: comparing against 3 short strings is nothing next to checking the text itself.
  - it blurs the static/runtime line. is `let k = "itn"; parsable(x, k)` a static error? if yes, the spec has to describe what the optimizer can see. if no, the compiler knows about the mistake and stays quiet. "literal = static, anything else = runtime" is simpler.

the old evaluator doesn't need any of this, a plain string comparison there costs nothing measurable.

### `typeof` in 3.0

with every type known before the program runs, `typeof` is mostly obsolete: its main use was finding out what `parse` returned. it stays anyway, it doesn't hurt and it's still nice to have (debugging, learning the language). the compiler can turn the result of every `typeof(x)` into a constant, and its one runtime error, `typeof([])`, becomes a type error along with the rest. (`typeof()` of a `void` value is already gone by then: 2.2 replaces `void` with `()`, and `typeof(())` is `"()"`.)

only the result is a constant though, the argument still has to run like it does today: `typeof(f())` calls `f`, and `typeof(1 / 0)` or an unassigned `typeof(a)` is still a runtime error. the compiler can only skip an argument that does nothing and can't fail, like a literal.

### still runtime, no matter what

the type checker only knows types, not values. anything that depends on the actual values, on which branches ran, or on the outside world stays a runtime error. this isn't the full list, just the big ones:

- out-of-bounds indexes: array and string indexing, `.remove(i)`, `.pop()` on an empty array, `strslice` with bad bounds
- integer overflow, division or modulo by zero, a non-finite float result, `int ^` a negative `int`
- reading a variable before it's assigned
- going past the call-depth limit
- a `parse_*` call on text that doesn't parse as that type
- an invalid non-literal `kind` passed to `parsable`
- the outside world: `fread`/`fwrite` failing, a bad `sleep` duration

plus everything else that will remain as runtime errors, basically any error whose cause is a value and not a type.

### exact static rules

**untyped `[]`** (*decided*): today's rules stay, they just move into the type checker. it takes the type of wherever it lands, storing it without a type is an error, and as a temporary it's fine (`len([])`, `[] == [1]`). the only new part is taking an element out of one: `[].pop()`, `[].remove(0)` and `[][0]` have no type at all, and they always fail at runtime anyway, so they become type errors.

**int -> float promotion** (not settled): including through nested arrays, and through the fields of tuples and structs.

## error locations

instructions stay small; a side table maps each instruction's index to its `(line, col)`. when an error happens, `pc` points at the instruction that failed, so looking up `pc` in the table gives the location. CPython and Lua both do it this way.

## the old evaluator

kept as a dead module behind a compile-time flag (a cargo feature), off by default so release builds aren't bloated with code that never runs. a normal build only has the vm. a build with the flag on is the tree-walker build: it runs programs on the evaluator by default, and only uses the vm when you opt in with `--vm`. handy for comparing the two, for debugging, and for personal use, even in a released binary.

## expectations

going from a tree-walker to bytecode is typically a few times faster. most of the gain is the flat dispatch loop, typed instructions add a smaller bonus. `Rc` refcounting on strings and arrays stays either way.

## open questions

- **exact static typing rules:** int -> float promotion.
- **how the 2.2 features compile:** how tuples and structs are stored, which instructions read and write their fields, and how `for` loops and string methods compile. pattern assignment needs nothing new, it's just single assignments.
