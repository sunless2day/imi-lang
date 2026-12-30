# Language Specification

A small, interpreted programming language: imi-lang.

## 1. Variable Declarations

* `let` declares an **immutable** variable. `var` declares a **mutable** one.
* A type can be explicit (`let x: int = 15;`) or inferred from the initializer (`let y = "hello";`).
* A variable with no initializer must have an explicit type (`let a: int;`), since there is nothing to infer from.
* A variable has a fixed type once it is declared. The type is either explicitly specified or inferred from the initializer. A variable's type cannot change during execution.
* Type violations are detected when the relevant statement or expression is evaluated.
* A declared-but-unassigned variable can be read only after it has actually been assigned a value. Reading it beforehand raises a runtime error explaining that it was used before assignment. This is checked at the moment of every read, not ahead of time, so it works the same whether the assignment happens unconditionally or inside a branch.

```rust
let x: int = 15;
let y = "hello";     // inferred as str
let a: int;          // declared, not yet initialized
a = 50;              // fine now

var w = 14;
w = 40;              // fine, w is mutable
a = 40;              // ERROR — a is immutable
```

### Assignment is by value

At the language level, assignment uses **value semantics**. `let a = b;` gives `a` an independent value: `b` stays valid, and mutating `a` later cannot change `b`, or vice versa. Function arguments follow the same rule.

```rust
let b: str = "hello";
let a = b;   // logically independent; both remain valid
```

Mutating a copy never affects the original:

```rust
let a: array[int] = [1, 2, 3];
var b = a;
b.push(4);

println("{}", len(a)); // 3
println("{}", len(b)); // 4
```

### Mutability belongs to the binding, not the data

`let` and `var` describe a variable, not a value. A value carries no memory of whether it came from a `let` or a `var` — only the binding it currently sits in decides whether it can be changed, checked fresh at the moment of every assignment or mutation.

This means copying data from an immutable binding into a mutable one makes it mutable, and copying from a mutable binding into an immutable one makes it immutable — in both directions the data simply follows the rules of whichever binding now holds it:

```rust
let x: int = 10;
var y = x;
y = 15;       // fine — y is var, regardless of where its initial value came from

var m: int = 10;
let n = m;
n = 15;       // ERROR — n is let, regardless of where its initial value came from
```

This is the same rule Rust itself uses for plain assignment (`let x = 10; let mut y = x;` — `y` is freely reassignable even though `x` was not), and it extends without any special-casing to arrays, including nested ones (see [Arrays](#3-arrays)): an array's own contents carry no mutability of their own, so a `let` array copied into a `var` array becomes fully mutable as part of that `var` array, and a `var` array copied into a `let` array becomes fully frozen as part of that `let` array.

### Redeclaration and shadowing

A declaration in an inner scope may use the same name as a variable in an outer scope; the inner variable then shadows the outer one (see [Scoping](#6-scoping)). Redeclaring a name in the *same* scope is also allowed: the new declaration simply replaces the previous binding. Since the language has no references or closures, the old binding becomes unreachable either way, so "rebind" and "shadow" behave identically in practice.

## 2. Primitive Types

| Type    | Notes                                         |
| ------- | --------------------------------------------- |
| `int`   | Signed 64-bit integer                         |
| `float` | 64-bit floating-point number, always finite   |
| `str`   | Text: a sequence of Unicode characters        |
| `bool`  | `true` / `false`                              |

The language does not implicitly convert values between unrelated types. The single exception is `int` → `float`, described below.

### The `int` → `float` promotion

The only implicit conversion in the language is `int` → `float`. It is applied automatically:

* when a value is bound to a `float`-typed variable — at declaration (`var x: float = 1;`) or later assignment (`x = 2;`),
* when an `int` is pushed onto or written into an `array[float]`, at any nesting depth,
* when an array literal mixes `int` and `float` values (see [Numeric Promotion](#numeric-promotion)),
* when an `int` is passed to a function parameter declared as `float`,
* when an `int` is returned from a function declared to return `float`.

The same coercion is recursive for arrays at typed boundaries. For example, an `array[int]` assigned to an `array[float]` variable, passed to a parameter of type `array[float]`, or returned from a function declared to return `array[float]`, is converted element-by-element to `array[float]`. The same rule applies through nested arrays.

No conversion ever happens in the other direction — a `float` is never implicitly narrowed to an `int`.

```rust
var x: float = 1;    // 1 promoted to 1.0
x = 2;               // promoted again — assignment follows the same rule
```

### String Indexing

A `str` can be indexed with an `int`, yielding the single character at that position as a one-character `str` — the language has no separate `char` type.

* `s[index]` reads a character and works on both `let` and `var` strings.
* `s[index] = value;` writes a character and requires a `var` string. `value` must be a `str` exactly one character long.
* Indices count Unicode scalar values (characters), not bytes — this always matches what [`len`](#len) reports for that string, even when it differs from byte length for non-ASCII text.
* The index must be an `int`. A negative or out-of-bounds index is a runtime error.
* Compound assignment (`s[0] += "x"`) is not supported on a single character — only plain `=` is allowed.
* The same `[]` syntax indexes into a `str` reached through an array, at any nesting depth: `words[0][1]` reads the second character of the first string.
* A character is itself a `str`, so reading may index it again: `s[0][0]` is the same character as `s[0]`. Writing may not: in an assignment, only the last index may land on a `str`, so `s[0][0] = "b"` is a runtime error.

```rust
let s: str = "cat";
let c = s[0];        // "c"
let d = s[0][0];     // "c" too, a character is a str

var t: str = "cat";
t[0] = "b";          // t is now "bat"
t[0] += "x";         // ERROR — compound assignment not supported on a character
t[0][0] = "c";       // ERROR — only the last index of an assignment may land on a str

var words: array[str] = ["cat", "dog"];
words[0][1] = "u";   // words is now ["cut", "dog"]
```

## 3. Arrays

* Arrays are declared as `array[T]`, where `T` is `int`, `float`, `bool`, `str`, or another `array[T]`.
* Arrays may be nested to any depth, up to the implementation's [nesting limit](#nesting-limit).
* Arrays are homogeneous: every element must have the same type.
* An array's element type is fixed when the array is created.
* `let`-declared arrays are fully immutable, including their individual elements. They cannot be structurally modified and their elements cannot be written to.
* `var`-declared arrays allow both structural modification and element assignment.
* This immutability is a property of the binding, not the array's contents (see [Mutability belongs to the binding, not the data](#mutability-belongs-to-the-binding-not-the-data)) — copying a `var` array's value into a `let` binding produces a fully frozen copy, and copying a `let` array's value into a `var` binding produces a fully mutable copy.

```rust
let list1: array[int] = [1, 34, 5, 6, 2, 42345];
var list2: array[str] = ["this", "is", "a growable", "array"];
var matrix: array[array[int]] = [[1, 2], [3, 4]];
```

### Array type inference

When an array's type is inferred, every element must have the same type. The type of an empty array cannot be inferred, so an explicit type is required:

```rust
var x: array[int] = [];
```

An untyped empty literal `[]` is compatible with any `array[T]` type, since it has no elements to contradict `T`. Once it is bound somewhere typed (a variable, a parameter, a return value, an array element), it takes on that type and keeps it, even while it stays empty. A typed empty array is therefore *not* compatible with every array type:

```rust
var a: array[int] = [];   // fine, [] becomes an empty array[int]
var b: array[str] = a;    // ERROR — a is an array[int], even though it is empty
typeof(a)                 // "array[int]"

fn names() -> array[str] {
    return [];            // fine, [] becomes an empty array[str]
}
let n = names();          // n is array[str]
```

Untyped empty literals nested inside an array literal follow the same idea. They are skipped when the element type is determined, and the remaining elements decide it:

```rust
var grid: array[array[int]] = [[], []]; // fine, the annotation gives the type
var rows = [[1, 2], []];                // array[array[int]]
var empty = [[], []];                   // ERROR — no element has an inferable type
```

### Numeric Promotion

If an array literal contains a mix of `int` and `float` values, the `int`s are automatically promoted to `float`s, making the array homogeneous of type `array[float]`. This applies recursively to nested arrays.

```rust
let a = [1, 2, 3];          // array[int]
let b = [1.0, 2.0, 3.0];    // array[float]
let c = [1, 2.0, 3];        // array[float] (1 and 3 promoted)
let d = [[1, 2], [3.0, 4]]; // array[array[float]]
```

Similarly, if a variable is explicitly declared as `array[float]` (or `array[array[float]]`), any `int` elements in the initializer are promoted. Pushing an `int` to an `array[float]` or assigning an `int` to an index of an `array[float]` will also automatically promote the value.

### Eager Homogeneity Checking

Homogeneity is enforced eagerly at the moment an array literal is constructed, even if the array is used transiently and never assigned to a variable.

```rust
let e = [1, "hello"];       // ERROR — elements have different types
let f = [1, true, "str"][0]; // ERROR — array is heterogeneous
```

### Methods

The following methods are available on `var` arrays:

* `.push(value)` — appends an element to the end of the array. Produces no usable value.
* `.pop()` — removes and returns the last element.
* `.remove(index)` — removes and returns the element at `index`. `index` must be an `int` within bounds.

Calling these methods on a `let` array is an error.

Methods may also be called on a temporary array, one that is not stored in any variable, such as an array literal or the result of a function call. The method runs on the temporary, its result is returned, and the changed array is then dropped:

```rust
let last = [1, 2, 3].pop();     // 3
let first = make_list().remove(0);
```

Calling `.pop()` on an empty array is a runtime error.

`.remove` with an out-of-bounds index is a runtime error. `push` and `remove` take exactly one argument, and `pop` takes none. Calling a method other than these three, or with the wrong number of arguments, is a [static error](#static-errors), reported before the program runs.

### Equality

Arrays support `==` and `!=`. Two arrays are equal when they have the same length and their elements are equal in order. Nested arrays are compared the same way, all the way down.

* Element types must be comparable: the same type, or `int` against `float` (which compare numerically, as everywhere else). An untyped empty `[]` can be compared with any array. Comparing arrays whose element types don't fit is a runtime error, the same as comparing `1 == true` would be. This is decided by the arrays' types, not their contents: an empty `array[int]` and an empty `array[str]` can't be compared either, even though neither has an element to disagree with.
* Arrays have no ordering. Using `<`, `>`, `<=`, or `>=` on arrays is a runtime error.
* Comparing an array with a value that isn't an array is a runtime error.

```rust
[1, 2] == [1, 2]                 // true
[[1], [2]] == [[1.0], [2.0]]     // true
[] == [1]                        // false
[1] == ["a"]                     // ERROR — array[int] and array[str] can't be compared
[1] < [2]                        // ERROR — arrays have no ordering
```

### Indexing

* `arr[index]` reads an element and works on both `let` and `var` arrays.
* `arr[index] = value;` writes an element and requires a `var` array.
* The index must be an `int`.
* A negative index is invalid.
* An out-of-bounds index is a runtime error.
* Values assigned to an array element must match the array's element type, after `int` → `float` promotion when applicable.
* Compound assignment works on elements of a `var` array, including nested ones: `matrix[0][1] += 2;`.
* Indexing into a `str` uses the same `[]` syntax and follows the same shape of rules — see [String Indexing](#string-indexing).

```rust
let x: array[int] = [1, 2, 3];
let first = x[0];   // fine
x[0] = 5;           // ERROR — x is immutable

var y: array[int] = [1, 2, 3];
y[0] = 5;            // fine
y.push(10);          // fine

var matrix: array[array[int]] = [[1, 2], [3, 4]];
let val = matrix[0][1];     // 2
matrix[0][1] = 5;           // fine
matrix[1].push(10);         // fine
```

## 4. Lexical Structure

### Source text

A source file is UTF-8 text. If it starts with a UTF-8 byte order mark, the mark is ignored.

### Identifiers

Identifiers consist of ASCII letters, digits, and underscores, but must begin with an ASCII letter or underscore.

```text
name
_counter
value123
```

Identifiers are case-sensitive.

Keywords cannot be used as ordinary identifiers.

### Keywords

The following words are reserved keywords:

```text
let
var
fn
return
if
else
while
continue
break
and
or
not
true
false
array
int
float
str
bool
```

### Integer literals

Integer literals consist of one or more decimal digits.

```text
0
42
123456
```

They represent signed 64-bit `int` values.

A numeric literal outside the representable range of `int` is a lexical error.

### Floating-point literals

Floating-point literals consist of decimal digits, a decimal point, and at least one digit after the decimal point.

Both sides of the point need at least one digit: `1.` and `.5` are not float literals, and are syntax errors. Write `1.0` and `0.5` instead.

```text
3.14
0.5
100.25
```

Scientific notation is not supported. A number immediately followed by a letter or `_`, such as `1e10` or `123abc`, is a lexical error rather than a number followed by an identifier.

A floating-point literal too large to be represented as a finite `float` is a lexical error.

### String literals

Strings are enclosed in double quotes.

The following escape sequences are supported:

```text
\n   newline
\t   tab
\r   carriage return
\\   backslash
\"   double quote
\0   null character
```

An invalid escape sequence is an error.

An unterminated string literal is an error.

Strings may contain newline characters. A line break inside a string literal is always a single newline (`\n`), whether the source file uses LF or CRLF line endings. An explicit `\r` escape is kept as written.

### Comments

Single-line comments begin with `//` and continue until the end of the line.

Block comments begin with `/*` and end with `*/`.

Block comments may be nested.

A block comment that is still open at the end of the file is a lexical error, reported at the `/*` that opened it.

```rust
// This is a comment.

/*
   This is a block comment.

   /*
      Nested block comment.
   */
*/
```

Whitespace and comments have no effect on program execution.

### Shebang

A source file may begin with a shebang line, such as `#!/usr/bin/env imi`.

* `#!` must be the first two characters of the file, with no preceding whitespace, blank lines, or comments. Only a byte order mark may come before it, since that is ignored (see [Source text](#source-text)).
* The interpreter ignores everything from the initial `#!` up to the first newline (`\n`), or the end of the file if there is no newline. Both LF and CRLF line endings are supported.
* The shebang still counts as line 1 when reporting errors; code on the following line starts at line 2.
* `#!` elsewhere does not start a comment. Outside strings and comments, it is a lexical error.
* The interpreter does not parse or execute the contents of the shebang.

For example, `hello.imi` may contain:

```text
#!/usr/bin/env imi
println("Hello!");
```

On Unix-like systems, with `imi` available in `PATH`, the file can be run directly after making it executable:

```sh
chmod +x hello.imi
./hello.imi
```

The operating system uses the shebang to select the interpreter. Running `imi hello.imi` directly also works. The CLI still requires the `.imi` file extension.

## 5. Program Structure

There is no `main` function. A program is simply a sequence of top-level statements, which are executed from top to bottom.

Function declarations are processed before execution begins, so functions can be called before their declaration appears in the file:

```rust
print("{}", add(1, 2));

fn add(a: int, b: int) -> int {
    return a + b;
}
```

The following rules apply:

* Function declarations are allowed only at the top level, not inside a block, loop, or another function.
* A function declaration always includes its full body. There is no separate prototype declaration.
* Function declarations are registered before top-level statements execute.
* The position of a function declaration in the file therefore does not affect whether it can be called.
* Top-level variables are not implicitly global.
* Functions cannot access variables from the scope in which they were called.
* Statements that are not block-shaped — declarations, assignments, expression statements, `return`, `break`, `continue` — must end with a semicolon. `if`, `while`, bare blocks, and function declarations are not semicolon-terminated.
* Newlines are otherwise insignificant.
* A lone `;` is an empty statement and does nothing. It is allowed anywhere a statement is, so a `;` after a block, as in `if c { ... };`, is fine too.
* Assignments, including compound assignments like `x += 1`, are statements, not expressions. They produce no value, so `a = b = 3;` and `let x = (y = 1);` are syntax errors.

Function names and variable names belong to separate namespaces. A name followed by `(` always refers to a function, and any other use of a name always refers to a variable, so the two never collide:

```rust
fn f() -> int { return 1; }

let f = 10;          // fine, a variable named f
println("{}", f());  // calls the function: 1
println("{}", f);    // reads the variable: 10
```

Since functions are not values (see [Functions](#9-functions)), `let g = f;` reads a *variable* named `f`, and is an error if there is none (a [static error](#static-errors), reported before the program runs).

### Nesting limit

How deeply code may be nested is *implementation-defined* (see [Implementation Limits](#implementation-limits)). Every nesting construct counts toward the same limit: parentheses, blocks, `else if` chains, array literals and array types, calls, and chains of operators or indexing. Going past the limit is an error reported before the program runs, never a crash. Anything within an implementation's limit must run without crashing it.

## 6. Scoping

Every `{ }` block — including `if`/`else`/`while` bodies and standalone blocks — introduces its own scope.

* Reading a variable checks the current scope first, then walks outward through enclosing scopes until it finds the variable.
* Assigning to an existing variable (`x = 5;`) works the same way and modifies the binding where it was found.
* Declaring a variable with `let` or `var` always creates a new binding in the current scope.
* A declaration in an inner scope may use the same name as a variable in an outer scope. The inner variable then shadows the outer variable.
* Redeclaring a variable name in the same scope is allowed. The new declaration replaces the previous binding with that name in that scope.
* A name refers to the closest declaration that comes *before* it in the source. In `let x = x + 1;`, the `x` on the right is the outer `x` (or undeclared, if there is none), because the initializer is evaluated before the new `x` exists.
* A `while` body is a fresh scope on every iteration. A variable declared in one iteration is gone in the next, and a `let a: int;` in the body is unassigned again at the start of each iteration.
* Which declaration a name refers to is decided by the source alone, never by which branches run. A variable used where no declaration of it is visible (one that was never declared, or whose block has already ended) is therefore an error on every possible run, and it is reported before the program starts, even if that code would never execute (see [Static Errors](#static-errors)).

```rust
let c = true;
if c {
    let x = 1;
}
println("{}", x);    // ERROR before anything runs — x's block has ended, whatever c is
```

* Whether a variable has been *assigned* is a different question: it depends on which branches actually ran, so it is still checked at runtime, at the moment of each read (see [Variable Declarations](#1-variable-declarations)).

```rust
let c = false;
let a: int;
if c {
    a = 1;
}
println("{}", a);    // ERROR at runtime, only because c was false
```

```rust
let x = 123;

{
    let y = x;
    print("{}", y);
}

// y is no longer available here.
// x is still available.

var z = 10;

{
    z = 20;            // modifies the outer z
}

print("{}", z);        // 20

{
    var z = 30;        // shadows the outer z
    print("{}", z);    // 30
}

print("{}", z);        // 20
```

### Function scope

Function calls are a hard scope boundary.

A function body can access its parameters and its own local variables, but it cannot access variables from the scope in which the function was called.

```rust
let x = 10;

fn test() {
    print("{}", x);    // ERROR — x is not visible inside the function
}
```

This rule applies regardless of how deeply nested the call site is. Since it depends only on the source, the error above is reported before the program runs, even if `test` is never called.

## 7. Control Flow

```rust
var i = 0;

while i <= 100 {
    i += 1;
}

if x == 4 {
    // ...
} else if x == 5 {
    // ...
} else {
    // ...
}
```

* No parentheses are required around conditions.
* A condition must evaluate to `bool`.
* There is no truthy/falsy coercion. For example, `if 0 { }` is an error.
* `break;` exits the nearest enclosing loop.
* `continue;` skips to the next iteration of the nearest enclosing loop.
* `break` and `continue` may only be used inside loops. Using either outside a loop is a syntax error.
* `return` used outside a function is a syntax error, caught while parsing — the same way `break`/`continue` outside a loop are.
* Mutating a `let` variable is an error. This also applies when attempting to use a `let` variable as a loop counter.

## 8. Operators

### Comparison

```text
== != > < <= >=
```

### Logical

```text
and or not
```

Logical operators are word-based only. The symbols `&&`, `||`, and `!` are not supported.

The operands of `and`, `or` and `not` must be `bool`; anything else is a runtime error. Since `and` and `or` short-circuit (see [Evaluation order](#evaluation-order)), an operand that is never evaluated is never checked either: `true or 5` is `true`. The result of `and` and `or` is therefore always a `bool`.

### Arithmetic

```text
+ - * / ^ %
```

### Compound assignment

```text
+= -= *= /= ^= %=
```

### Precedence

Operators are ordered from tightest to loosest:

```text
a[i]  f(x)  a.m(x)      (postfix — tightest)
^
- (unary minus)
* / %
+ -
== != < > <= >=
not
and
or                      (loosest)
```

Postfix operations bind tighter than everything. Unary minus sits between `^` and `* / %` — looser than `^` (see [Unary negation](#unary-negation)), tighter than multiplication.

A prefix operator (`-` or `not`) that appears where an operand is expected always starts that operand, even right after an operator that binds tighter than it: `2 ^ -1` is `2 ^ (-1)`, and `true == not false` is `true == (not false)`. Precedence only decides how far that operand reaches. The `-` in `2 ^ -1 ^ 2` reaches over `1 ^ 2`, since `^` binds tighter than unary minus, so the whole expression is `2 ^ -(1 ^ 2)`. The `not` in `a == not b and c` stops at `and`, since `and` binds looser than `not`, so the expression is `(a == (not b)) and c`.

Exponentiation is right-associative: `2 ^ 3 ^ 2` is `2 ^ (3 ^ 2)`, i.e. `512`. All other binary operators are left-associative.

Raising an `int` to a negative `int` exponent is a runtime error: `2 ^ -1` is rejected. Use floats for negative exponents — `2.0 ^ -1` evaluates to `0.5`. This follows from the [rule above](#numeric-behavior): `int ^ int` always produces an `int`, and a negative exponent would need a fractional result, which an `int` can't hold.

Parentheses override precedence as usual:

```rust
(3 + 4) * 2
```

evaluates to `14`.

### Comparisons

Comparisons do not chain.

```rust
1 < 2 < 3
```

is invalid.

Use:

```rust
1 < 2 and 2 < 3
```

instead.

### Evaluation order

Expressions are evaluated left to right. This matters whenever the parts have side effects, such as calls that print:

* The two operands of a binary operator: left first, then right. This holds for `^` too, even though it groups right-to-left: in `f() ^ g() ^ h()`, the calls run in the order `f`, `g`, `h`.
* The arguments of a call, the arguments of a method call, and the elements of an array literal: first to last.
* An index chain such as `m[i()][j()]`: first the array being indexed (`m`), then each index in turn, and each index is applied as soon as it is evaluated. If `i()` is out of bounds, that is an error before `j()` runs.
* An assignment to an index, `a[i()] = v();`, and its compound forms: the index first, then the value being assigned. Only after both is the index checked against the array (and, for a compound assignment, the current element read), so both see the array as the value left it. On a one-element array, `a[0] = a.pop();` is an out-of-bounds error, since the `pop` already emptied it, and with `var a = [5, 7];`, `a[0] += a.remove(0);` leaves `a` as `[12]`.

`and` and `or` short-circuit. The right operand only runs when it can still change the result: `false and f()` never calls `f`, and neither does `true or f()`.

```rust
fn p(n: int) -> int {
    print("{} ", n);
    return n;
}

let x = p(1) + p(2) * p(3);   // prints: 1 2 3
let a = [p(4), p(5)];         // prints: 4 5
```

### Unary negation

Unary `-` binds looser than `^`.

```rust
-5 ^ 2
```

means:

```text
-(5 ^ 2)
```

and therefore evaluates to `-25`.

To negate the number before exponentiation:

```rust
(-5) ^ 2
```

evaluates to `25`.

Unary `-` cannot be applied directly to another unary `-`. Stacked signs such as `--5` or `- -5` are a syntax error; the inner negation must be parenthesized instead:

```rust
--5      // ERROR — stacked unary minus
-(-5)    // 5
2 - -3   // 5, a binary minus followed by a single unary minus
```

Unlike unary minus, `not` may be stacked: `not not x` is allowed. (`--x` is rejected because it looks like the decrement operator of other languages, and `not not` has no such look-alike.)

There is no unary `+` operator.

### Numeric behavior

* The type of an arithmetic result depends only on the types of its operands, never on their values.
* Arithmetic involving two `int` values produces an `int`.
* `int / int` is integer division: the quotient is truncated toward zero. `5 / 2` is `2`, and `-7 / 2` is `-3`.
* To obtain a `float` quotient, at least one operand must be a `float`: `5.0 / 2` is `2.5`.
* `%` produces the remainder, with the sign of the dividend: `-7 % 3` is `-1`, and `7 % -3` is `1`.
* `int` and `float` values may be mixed in arithmetic without an explicit conversion; the result is a `float`.
* `+` concatenates two `str` values.
* Adding a `str` to a number is an error.
* Values of two different types can't be compared, not even with `==` or `!=`: `"5" == 5` and `1 == true` are runtime errors, not `false`. The only exception is `int` against `float`.
* `int` and `float` values may be compared with each other. The `int` is converted to a `float` first, the same promotion arithmetic uses, so `9007199254740993 == 9007199254740992.0` is `true`: the `int` has no exact `float` equivalent and rounds to that value.
* `str` values support equality and inequality comparisons with other `str` values.
* Ordering one `str` against another using `<`, `>`, `<=`, or `>=` is an error. Strings do not have lexicographic ordering.
* `bool` values support equality and inequality comparisons.
* Ordering `bool` values is not supported.
* Division by zero is a runtime error, for `float` as well as `int` operands. `1.0 / 0.0` is an error, not infinity.
* Modulo by zero is a runtime error, for `float` as well as `int` operands.
* A `float` result that isn't a finite number is a runtime error: one too large in magnitude to represent (`10.0 ^ 400`), or one that isn't a real number at all (`(-9.0) ^ 0.5`). imi has no infinity or NaN, so every `float` value is a finite number.
* Arrays support `==` and `!=` but no ordering (see [Equality](#equality)).

```rust
let quotient = 5 / 2;        // 2
let precise = 5.0 / 2;       // 2.5
let joined = "foo" + "bar";  // "foobar"
let a = 5 == 5.0;            // true
let b = "5" == 5;            // ERROR — a str and an int can't be compared
let c = "5" < 5;             // ERROR
```

### Integer overflow

`int` values are signed 64-bit integers.

An arithmetic operation whose result cannot be represented by an `int` is a runtime error.

Integer arithmetic does not wrap or saturate.

Exponents follow the same rule: `1 ^ 4294967296` is `1` and `(-1) ^ 4294967297` is `-1`, since those results fit in an `int`, while `2 ^ 4294967296` is an overflow error.

This includes division: the smallest `int`, `-9223372036854775808`, divided by `-1` would be `9223372036854775808`, which doesn't fit, so it is a runtime error. The same remainder, `-9223372036854775808 % -1`, is `0`. That is the true result, and it fits in an `int`, so it is not an error.

```rust
let min = -9223372036854775807 - 1;
let q = min / -1;    // ERROR — integer overflow
let r = min % -1;    // 0
```

## 9. Functions

```rust
fn add(a: int, b: int) -> int {
    return a + b;
}

fn log_message(msg: str) {
    print("{}", msg);
}
```

* A function may declare a return type using `->`.
* A function without a declared return type produces `void` when called — a value meant only to be discarded. Assigning it to a variable or formatting it is a runtime error.
* A function with a declared return type must return a value of that type.
* Reaching the end of a function with a declared return type without returning is a runtime error, reported at the function's declaration.
* Returning a value whose type does not match the declared return type after the allowed `int` → `float` promotion is a runtime error, reported at that `return`.
* A bare `return;` is allowed only inside a function without a declared return type, and `return` with a value only inside a function with one. A mismatch is a [static error](#static-errors), reported before the program runs, since both are visible in the source.
* A bare `return;` exits the function immediately.
* Calling a function that doesn't exist (neither declared anywhere in the program nor a [built-in](#10-built-ins)) is a [static error](#static-errors), reported before the program runs.
* Calling a function with the wrong number of arguments is a [static error](#static-errors), reported before the program runs: both the number of arguments and the number of parameters are visible in the source.
* Calling a function with an argument whose type does not match the corresponding parameter after the allowed `int` → `float` promotion is a runtime error.
* Function parameters and return values use the same [`int` → `float` promotion](#the-int--float-promotion) as assignment and array writes. This also applies recursively through arrays. No other implicit conversion is performed at function boundaries.
* Two parameters of the same function may not share a name; duplicates are a syntax error.
* Parameters are mutable, like `var` bindings. Assigning to a parameter only changes the function's own copy, since arguments are passed by value.
* Arguments are passed by value: the function gets its own independent copy, and changing it never affects the caller's value.
* A function call is an expression and may be used anywhere an expression is allowed.
* Recursion is supported. The maximum call depth is *implementation-defined* (see [Implementation Limits](#implementation-limits)). Exceeding it is an error reported when it happens, not a crash.
* If an implementation runs out of resources for nested calls before reaching that depth (possible when deeply nested function bodies recurse), that is also an error, not a crash.

```rust
let result = add(1, 2) + 3;

fn add_two(a: float) -> float {
    return a + 2;
}

let promoted = add_two(10); // 10 is promoted to 10.0; result is float 12.0

fn countdown(n: int) {
    while n > 0 {
        println("{}", n);
        n -= 1;             // fine, parameters are mutable
    }
}

fn ten() -> float {
    return 10;              // returned int is promoted to float 10.0
}
```

Functions are not values.

They cannot be:

* stored in variables,
* passed as arguments,
* returned from functions,
* used to create closures.

A function call always resolves the function by name.

There is no function type.

### Function names

The following names are reserved for built-in functions and cannot be used for user-defined functions:

```text
print
println
format
len
strslice
sleep
typeof
elapsed
input
parse
exit
fread
fwrite
round
floor
ceiling
truncate
```

`round`, `floor`, `ceiling` and `truncate` are reserved for built-ins planned for a future version. They aren't built-ins yet, so calling one is a [static error](#static-errors) like calling any other undeclared function, but no user function may use these names either.

## 10. Built-ins

Every built-in except `print`, `println` and `format` takes a fixed number of arguments (`exit` takes zero or one). Calling a built-in with the wrong number of arguments is a [static error](#static-errors), reported before the program runs, even in code that never executes. An argument of the wrong *type* is still a runtime error.

`print`, `println`, `sleep` and `fwrite` produce no usable value (`void`, the same as a function without a declared return type, see [Functions](#9-functions)). Using their result, for example by assigning it to a variable, is a runtime error. `exit` never returns at all.

### `print`

```text
print(fmt, args...)
```

Formats the given values using `{}` placeholders and prints the resulting string without automatically adding a newline.

The first argument must be a string literal written directly in the call — not a variable, not a function call, not any other expression, even if it evaluates to a `str`. This is a syntax error caught while parsing, the same way misplaced `break`/`continue` are — it is reported regardless of whether that call is ever reached during execution, and regardless of what any variable involved holds. There is no shorthand for printing a single non-`str` value directly.

```rust
let score: int = 5;
println("{}", score);      // correct — score fills a placeholder

let fmt = "{}";
println(fmt, score);       // ERROR — first argument must be a literal, not a variable

println(score);            // ERROR — first argument must be a str literal
```

The number of `{}` placeholders must exactly match the number of additional arguments. Both counts are visible in the source, so a mismatch is a syntax error caught while parsing, even in a call that never runs. `{{` and `}}` escapes are not placeholders and don't count.

```rust
if false {
    println("{} {}", 1);   // ERROR — 2 placeholders but 1 argument
}
```

To print a literal `{` or `}`, write it doubled as `{{` or `}}`. Any other `{` or `}` is a syntax error caught while parsing, like the string-literal rule above. This includes braces with something inside them: values are always passed as arguments, never named inside the template.

```rust
println("{{{}}}", 5);      // prints: {5}
println("literal: {{}}");  // prints: literal: {}
println("bad: {");         // ERROR — unmatched '{'
println("{x}");            // ERROR — '{x}' is not a placeholder
```

### `println`

```text
println(fmt, args...)
```

Works like `print`, but adds a newline after the formatted output.

`float` values are rendered as the shortest decimal number that reads back as exactly the same `float`, never in scientific notation, and without a trailing `.0` — `println("{}", 2.0)` prints `2`, not `2.0`. `-0.0` prints as `0`, since it is equal to `0.0` anyway.

```rust
println("{}", 0.1 + 0.2);    // 0.30000000000000004
println("{}", 10.0 ^ 22);    // 10000000000000000000000
println("{}", 0.0 * -1.0);   // 0
```

Arrays are rendered as their elements, separated by `,`, inside `[` and `]`. Nested arrays are rendered the same way, and strings inside arrays appear without quotes:

```rust
println("{}", [1, 2.5]);              // [1, 2.5]
println("{}", [["a", "b"], ["c"]]);   // [[a, b], [c]]
println("{}", [1.0, 2.0]);            // [1, 2]
```

### `format`

```text
format(fmt, args...)
```

Works like `print`, but returns the formatted result as a `str` instead of printing it.

```rust
let name = "world";
let greeting = format("hello, {}!", name);
```

### `len`

```text
len(value)
```

Returns the length of the supplied value as an `int`.

* For a `str`, the number of characters (Unicode scalar values, not bytes).
* For an `array`, the number of elements.

```rust
len("hello")        // 5
len([10, 20, 30])   // 3
```

Calling `len` on any other type is a runtime error. Calling it with an argument count other than 1 is a [static error](#static-errors).

### `strslice`

```text
strslice(value, start, end)
```

Returns the portion of a `str` from `start` (inclusive) up to `end` (exclusive), as a new `str`.

* `value` must be a `str`, and `start`/`end` must both be `int`.
* Indices count Unicode scalar values (characters), not bytes — the same units as [`len`](#len) and [string indexing](#string-indexing), so `strslice(s, 0, len(s))` always returns a full copy of `s`.
* `start` must be `>= 0`, `end` must be `>= start`, and `end` must be `<= len(value)`. Violating any of these is a runtime error.
* `start == end` returns `""`.

```rust
let s = "hello world";
let greeting = strslice(s, 0, 5);   // "hello"
let rest = strslice(s, 6, len(s));  // "world"
let empty = strslice(s, 3, 3);      // ""
```

Calling `strslice` with the wrong argument types is a runtime error. Calling it with an argument count other than 3 is a [static error](#static-errors).

### `sleep`

```text
sleep(seconds)
```

Pauses execution for the specified number of seconds.

The argument may be an `int` or `float`.

The duration must be zero or positive; a negative value is a runtime error. The longest possible duration is *implementation-defined* (see [Implementation Limits](#implementation-limits)), and a longer one is a runtime error too.

### `typeof`

```text
typeof(value)
```

Returns the type name of the supplied value as a `str`. For arrays, this includes the inner element type.

Examples:

```rust
typeof(5)                 // "int"
typeof(5.0)               // "float"
typeof("hello")           // "str"
typeof(true)              // "bool"
typeof([1, 2, 3])         // "array[int]"
typeof([[1.0], [2.0]])    // "array[array[float]]"
```

An empty array answers with the type it was given: after `var a: array[int] = [];`, `typeof(a)` is `"array[int]"`. An untyped empty literal has no element type yet, so `typeof([])` (and `typeof([[], []])`) is a runtime error. `typeof()` of a `void` value, such as the result of a function without a return type, is also a runtime error.

```rust
typeof([[1], []])         // "array[array[int]]", the [1] decides the type
typeof([])                // ERROR — the element type is unknown

fn g() {}
typeof(g())               // ERROR — g() produces no value
```

### `elapsed`

```text
elapsed()
```

Returns the time elapsed since the program started, as a `float` in seconds.

Takes no arguments.

`elapsed()` measures wall-clock time since the interpreter was created. To measure a smaller interval, call it twice and subtract:

```rust
let start = elapsed();
// ... do some work ...
let delta = elapsed() - start;
print("took {} seconds", delta);
```

### `input`

```text
input(prompt)
```

Prints `prompt` to standard output without a trailing newline, then blocks until a full line is read from standard input.

The argument must be a `str`.

The returned `str` has all trailing newline and carriage-return characters removed — other leading or trailing whitespace the user typed is preserved.

If standard input has already reached its end (for example, it is a file that has been fully read, or the user pressed Ctrl-D), `input` returns `""`.

```rust
let name = input("What is your name? ");
println("Hello, {}!", name);
```

### `parse`

```text
parse(value)
```

Attempts to convert a `str` into the most specific type it looks like, in this order:

1. If the text is an optional `-` followed by one or more digits, and the value fits in an `int`, returns an `int`.
2. Otherwise, if the text is an optional `-` followed by one or more digits, a `.`, and one or more digits, and the value is a finite `float`, returns a `float`.
3. Otherwise, if the text is exactly `"true"` or `"false"`, returns the corresponding `bool`.
4. Otherwise, returns the original `str` unchanged.

These are the same forms imi accepts for number literals in source code (see [Integer literals](#integer-literals) and [Floating-point literals](#floating-point-literals)), plus an optional leading `-`. Nothing else is accepted: no leading `+`, no whitespace around the number, no scientific notation, and no `.5` or `5.`. A number too large for its type also falls back to the `str`.

`parse` never raises an error on unparseable input; it falls back to returning the input string as-is. Combined with a declared type, an unexpected shape surfaces as an ordinary type-mismatch runtime error instead:

```rust
let age: int = parse(input("Enter your age: "));   // runtime error if the input isn't a whole number
let half = parse("-0.5");                          // -0.5 (float)
let sci = parse("1.5e4");                          // "1.5e4" (str), scientific notation isn't accepted
let raw = parse("hello");                          // "hello" (str), no error
```

Since `parse`'s result type depends on the shape of the input, `typeof()` can be used to check what it actually returned before relying on it — useful when the expected type isn't known ahead of time, or to detect the str-fallback case:

```rust
let value = parse(input("Enter a value: "));
if typeof(value) == "str" {
    println("Could not parse '{}' as a number or bool.", value);
} else {
    println("Parsed as {}: {}", typeof(value), value);
}
```

### `exit`

```text
exit()
exit(code)
```

Immediately terminates the program.

`code` is optional and must be an `int` between `0` and `255` inclusive. If omitted, the program exits with code `0`.

`exit` does not return; any code after the call, in the current function or any caller, does not run. This applies no matter how deeply nested the call is — inside a loop, inside a function, inside a conditional.

```rust
fn require_positive(n: int) {
    if n < 0 {
        println("Error: expected a positive number, got {}.", n);
        exit(1);
    }
}

require_positive(-5);
println("This line never runs.");
```

### `fread`

```text
fread(path)
```

Reads the entire contents of the file at `path` and returns it as a `str`.

`path` must be a `str`. If the file cannot be read, for any reason (it doesn't exist, permission is denied, its contents aren't valid UTF-8, and so on), this is a runtime error that terminates the program, reporting the underlying reason.

A relative `path` is resolved against the current working directory of the process running the interpreter, **not** the directory containing the source file. Running `imi scripts/foo.imi` from `/home/user` makes `fread("notes.txt")` look for `/home/user/notes.txt`, not `/home/user/scripts/notes.txt`. Absolute paths are used as-is.

```rust
let contents = fread("notes.txt");
println("{}", contents);
```

### `fwrite`

```text
fwrite(path, contents, mode)
```

Writes `contents` to the file at `path`. `mode` selects what happens to any existing content at that path, and must be exactly `"o"` or `"a"`:

* `"o"` overwrites the file, replacing its entire previous contents. Creates the file if it doesn't exist.
* `"a"` appends `contents` to the end of the file instead of replacing anything. Also creates the file if it doesn't exist.

There is no default mode. `mode` is a required argument specifically so that destroying a file's previous contents is never something that happens by accident, only as an explicit, visible choice at the call site.

`path` is resolved the same way as for `fread`: relative to the current working directory, not the source file's directory.

`path`, `contents`, and `mode` must all be `str`. Any `mode` other than `"o"` or `"a"` is a runtime error. If the write itself fails, for any other reason (the containing directory doesn't exist, permission is denied, and so on), that is also a runtime error that terminates the program, reporting the underlying reason.

```rust
fwrite("output.txt", "hello from imi\n", "o"); // output.txt now contains just this line
fwrite("output.txt", "a second line\n", "a");  // output.txt now contains both lines
fwrite("output.txt", "oops", "w");             // ERROR, 'w' is not a valid mode
```

## 11. Errors

Errors fall into four categories: lexical, syntax, static, and runtime errors. The categories describe *when* an error is reported, not how an implementation finds it. This distinction matters for anyone implementing the language, not just for users — a lexical, syntax, or static error must be reported before a single statement runs, even in code that would never actually execute (an unreachable branch, a function that's never called), while a runtime error can only be reported once the relevant expression or statement is actually evaluated, since it depends on values that only exist during execution.

When a program has errors of several categories, they are reported in this order: lexical errors first, then syntax errors, then static errors. A syntax error is reported even if a static error comes earlier in the file.

Separately from these four categories, every implementation has limits on how deeply code may nest and how deeply calls may recurse. Exceeding them is an error too (see [Implementation Limits](#implementation-limits)).

All errors report the line and column at which the relevant construct occurs, whenever that information is available. Lines and columns are counted from 1, and columns count characters (Unicode scalar values), the same unit as [string indexing](#string-indexing), not bytes.

A program reports at most one error. An implementation stops at the first error it finds: by category, in the order above, and within a category at the one that comes first in the source (duplicate function names are the exception, see [Static Errors](#static-errors)). A runtime error is reported when it happens, and any output the program printed before it stays printed.

An error is written to standard error, and the process then exits with status `1`. The exact wording of error messages is *implementation-defined*, but every message must say what went wrong, along with the line and column.

### Lexical Errors

Detected while turning source text into tokens, before parsing begins.

* A character that doesn't start any valid token.
* Outside strings, comments, and the initial [shebang](#shebang), a `!` not immediately followed by `=` — `!=` is the only valid operator containing `!` (see [Logical](#logical)).
* A numeric literal with more than one decimal point.
* A numeric literal immediately followed by a letter or `_`, such as `1e10` (scientific notation is not supported) or `123abc`.
* An integer literal outside the range of a signed 64-bit integer.
* A floating-point literal too large to be a finite `float` (see [Floating-point literals](#floating-point-literals)).
* An invalid escape sequence inside a string literal (see [String literals](#string-literals) for the supported set).
* An unterminated string literal.
* An unterminated block comment (see [Comments](#comments)).

### Syntax Errors

Detected while parsing, before execution begins.

Most syntax errors share one shape: the parser expected a specific token at a specific position and found something else — a missing `;`, `(`, `)`, `{`, `}`, `[`, `]`, `:`, or identifier. These aren't enumerated individually here, since they follow directly from the [grammar](#12-grammar) — any conforming parser produces the same set purely by implementing that grammar.

Beyond that generic case, the following are also syntax errors — including several that sound semantic but are deliberately caught before execution rather than during it:

* `break` or `continue` outside a loop (see [Control Flow](#7-control-flow)).
* `return` outside a function (see [Functions](#9-functions)).
* A function declaration that isn't at the top level (see [Program Structure](#5-program-structure)).
* A function declaration reusing a [reserved built-in name](#function-names).
* Two parameters of the same function sharing a name (see [Functions](#9-functions)).
* A variable declaration with neither a type annotation nor an initializer (see [Variable Declarations](#1-variable-declarations)) — note that despite living among otherwise runtime-checked type rules, this specific check is a syntax error.
* An assignment target that is not a variable or an index expression (e.g. `5 = 3;`).
* Chained comparison operators (see [Comparisons](#comparisons)).
* A trailing comma in an argument list, a parameter list, or an array literal, such as `f(1,)` or `[1, 2,]` (see [Grammar](#12-grammar)).
* Stacked unary minus, such as `--x` (see [Unary negation](#unary-negation)).
* The first argument to `print`, `println`, or `format` not being a string literal (see [`print`](#print)) — checked against the argument's syntactic shape, not its runtime type, so a `str`-typed variable in that position is still rejected.
* A `{` or `}` in that string literal that is not part of a `{}` placeholder or a `{{`/`}}` escape (see [`print`](#print)).
* A `print`, `println`, or `format` call whose number of `{}` placeholders doesn't match the number of additional arguments (see [`print`](#print)).

### Static Errors

Errors in a syntactically valid program that can be found from the source text alone: names that don't refer to any declaration (see [Scoping](#6-scoping)), calls that don't match what they call, and `return` statements that don't match their function. They are reported before execution begins. These depend only on the source text, so they are exact: anything reported here would fail on every possible run of the program, whatever its input. How an implementation finds them is up to it — for example, in a separate pass over the program before running it, or while parsing — as long as they are reported before the first statement runs.

* Using — reading or assigning to — a variable with no visible declaration. This includes a variable whose block has already ended, a top-level variable used inside a function (see [Function scope](#function-scope)), and a variable used in its own initializer with no outer declaration of the same name (`let x = x + 1;`).
* Calling a function that is neither declared anywhere in the program nor a built-in.
* Calling a function or built-in with the wrong number of arguments (see [Functions](#9-functions) and [Built-ins](#10-built-ins)).
* Calling a method other than `push`, `pop` or `remove`, or calling one of them with the wrong number of arguments (see [Methods](#methods)).
* A bare `return;` inside a function with a declared return type, or `return` with a value inside a function without one (see [Functions](#9-functions)).
* Two top-level functions sharing the same name.

Duplicate function names are checked first, so they are reported even if another static error appears earlier in the file.

Reading a variable that is declared but not yet assigned is *not* a static error. Whether it has been assigned depends on which branches ran, so it stays a [runtime error](#runtime-errors).

### Runtime Errors

Detected during execution, once the relevant expression or statement actually runs.

**Variables and assignment**
* reading a variable before it has been assigned a value,
* assigning a value of the wrong type to a variable,
* modifying a `let` variable after it has been initialized.

**Functions** (see [Functions](#9-functions) for the exact rules)
* calling a function with an argument of the wrong type,
* a function with a declared return type reaching its end without returning, or returning a value of the wrong type.

**Arithmetic and comparison**
* division or modulo by zero,
* a negative exponent applied to an `int` (see [Numeric behavior](#numeric-behavior)),
* a `float` result that is not a finite number (see [Numeric behavior](#numeric-behavior)),
* integer overflow in `+`, `-`, `*`, `/`, or `^` (for `/`, only the smallest `int` divided by `-1`),
* adding a `str` to a non-`str`,
* ordering one `str` against another with `<`, `>`, `<=`, or `>=`,
* comparing a `str` with a number, with any comparison operator including `==` and `!=` (see [Numeric behavior](#numeric-behavior)),
* ordering `bool` values with anything other than `==`/`!=`,
* ordering arrays with `<`, `>`, `<=`, or `>=`, or comparing two arrays whose element types can't be compared (see [Equality](#equality)),
* applying arithmetic or comparison to two otherwise incompatible types.

**Control flow**
* using a value where a `bool` condition is required (`if`/`while`),
* a non-`bool` operand of `and`, `or` or `not` that actually gets evaluated (see [Logical](#logical)),
* using a `void` value where a real value is required.

**Arrays**
* constructing a heterogeneous array literal, even one that's never bound to a variable (see [Eager Homogeneity Checking](#eager-homogeneity-checking)),
* indexing an array with a negative or out-of-bounds index,
* pushing, or index-assigning, a value of the wrong type into an array,
* popping from an empty array,
* removing at an out-of-bounds index,
* structurally modifying, or writing to an index of, a `let` array.

**Strings** (see [String Indexing](#string-indexing) for the exact rules)
* indexing a string with a negative or out-of-bounds index,
* assigning through an index into a character, such as `s[0][0] = "b"` — in an assignment, only the last index may land on a `str`,
* assigning something other than a single one-character `str` to a string index,
* using compound assignment on a string index,
* calling `push`, `pop` or `remove` on a `str` — arrays have methods, strings don't (any other method name is a [static error](#static-errors)),
* writing to an index of a `let` string.

**Indexing in general**
* indexing a value that is neither an array nor a string.

**Built-ins**
* sleeping for a negative duration, or for longer than the implementation allows (see [Implementation Limits](#implementation-limits)),
* an `exit` code outside `0`–`255`,
* an `fwrite` mode that isn't `"o"` or `"a"`,
* `typeof()` of an untyped empty array literal, or of a `void` value.

**Environment**
* an underlying I/O failure unrelated to program logic — e.g. `input()` failing to read or flush its prompt, or `fread`/`fwrite` failing to read or write a file. These can occur even in a program with no bugs, since they stem from the surrounding environment rather than anything the program did. `print`/`println` deliberately ignore stdout write/flush failures rather than turning them into runtime errors.

### Implementation Limits

Some limits depend on the machine and on how the language is implemented, so the specification doesn't fix them. They are *implementation-defined*: each implementation chooses its own values and must document them. Whatever the values, reaching a limit is always an error with a message, never a crash.

* **Nesting depth** (see [Nesting limit](#nesting-limit)). Code nested deeper than the implementation's limit is rejected before the program runs. Like a syntax error, it's reported before any static error. It isn't a syntax error, though: the code itself is valid imi, the implementation just can't handle that much nesting.
* **Sleep duration** (see [`sleep`](#sleep)). A `sleep` longer than the implementation's maximum duration is a runtime error, reported when that call runs.
* **Call depth** (see [Functions](#9-functions)). Exceeding the implementation's maximum call depth, or running out of resources for nested calls before reaching it, is reported at the moment it happens while the program runs, since it depends on values (the same recursive function may stay well within the limit for one input and exceed it for another).

## 12. Grammar

This is the complete syntax of imi, written in EBNF. A program is valid syntax exactly when it can be derived from `program` below. The restrictions listed after the grammar also apply.

Notation: `"..."` is a token written exactly as shown, `|` separates alternatives, `[ x ]` means `x` is optional, `{ x }` means `x` may appear zero or more times, and `( ... )` groups. `IDENT`, `INT`, `FLOAT` and `STRING` are the tokens described in [Lexical Structure](#4-lexical-structure). Whitespace and comments may appear between any two tokens and are otherwise ignored.

```text
program        = { top_level } ;
top_level      = fn_decl | statement ;

fn_decl        = "fn" IDENT "(" [ param { "," param } ] ")" [ "->" type ] block ;
param          = IDENT ":" type ;
type           = "int" | "float" | "str" | "bool" | "array" "[" type "]" ;

statement      = ";"
               | ( "let" | "var" ) IDENT [ ":" type ] [ "=" expression ] ";"
               | if_statement
               | "while" expression block
               | "break" ";"
               | "continue" ";"
               | "return" [ expression ] ";"
               | block
               | expression assign_op expression ";"
               | expression ";" ;
if_statement   = "if" expression block [ "else" ( if_statement | block ) ] ;
block          = "{" { statement } "}" ;
assign_op      = "=" | "+=" | "-=" | "*=" | "/=" | "^=" | "%=" ;

expression     = and_expr { "or" and_expr } ;
and_expr       = comparison { "and" comparison } ;
comparison     = additive [ ( "==" | "!=" | "<" | ">" | "<=" | ">=" ) additive ] ;
additive       = multiplicative { ( "+" | "-" ) multiplicative } ;
multiplicative = unary { ( "*" | "/" | "%" ) unary } ;
unary          = "not" comparison
               | "-" ( "not" comparison | power )
               | power ;
power          = postfix [ "^" unary ] ;
postfix        = primary { "[" expression "]" | "." IDENT "(" [ arguments ] ")" } ;
primary        = INT | FLOAT | STRING | "true" | "false"
               | IDENT [ "(" [ arguments ] ")" ]
               | "(" expression ")"
               | "[" [ arguments ] "]" ;
arguments      = expression { "," expression } ;
```

A few consequences worth spelling out, since they follow from the grammar rather than from a rule of their own:

* `fn_decl` only appears in `top_level`, so a function declaration inside a block is a syntax error.
* The operand of `not` is a whole `comparison`, which is what makes `not` bind looser than comparisons: `not a == b` is `not (a == b)`. Because `not` is part of `unary`, it can also start the operand of any binary operator: `a == not b` is `a == (not b)` (see [Precedence](#precedence)).
* `comparison` allows at most one comparison operator, so comparisons can't be chained.
* After a unary `-` comes either `not` or a `power`, and a `power` can't start with `-`, so stacked unary minus (`--x`) is rejected, while `not not x` is allowed.
* The exponent of `^` is a `unary`, so it may start with `-` and is right-associative: `2 ^ -1` and `2 ^ 3 ^ 2` both parse.
* Every list (`arguments`, parameters) separates its items with commas and has nothing after the last item, so a trailing comma is a syntax error.
* A name directly followed by `(` is a function call, anything else is a variable (see [Program Structure](#5-program-structure)). A method name must always be followed by its argument list.
* The two `expression` alternatives of `statement` overlap: a statement that starts with an expression is an assignment if an `assign_op` follows that expression, and an expression statement otherwise.

These restrictions apply on top of the grammar. Each one is a syntax error, and each is described in more detail in the section it links to:

* The left side of an assignment must be a variable or an index expression (`x`, `a[i]`, `m[i][j]`), see [Syntax Errors](#syntax-errors).
* Comparisons can't be chained through a `not` either: `not a == b == c` is a syntax error, even though the grammar alone would read it as `(not (a == b)) == c` (see [Comparisons](#comparisons)).
* A `let` or `var` declaration needs a type annotation, an initializer, or both (see [Variable Declarations](#1-variable-declarations)).
* `break` and `continue` may only appear inside a loop, and `return` only inside a function (see [Control Flow](#7-control-flow)).
* Two parameters of the same function may not share a name, and a function may not use a [reserved built-in name](#function-names).
* The first argument of `print`, `println` and `format` must be a string literal, with valid placeholders that match the number of remaining arguments (see [`print`](#print)).
