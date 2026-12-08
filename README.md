<div align="center">
  <img src="imi-logo.png" alt="imi-lang logo" width="300">
  <h1>imi-lang</h1>
</div>

logo credits to: @metanokia

*this is part of yet another school project...*

imi is a very simple and minimal language following a procedural and imperative paradigm.

here is a little about imi as a language:

* Strongly typed and supports type inference, think of it like the `auto` keyword in C23
* ~it was~ still is a pain to implement
* it is NOT blazingly fast🚫🚀⚡
* functions and variables live in separate namespaces, so a function and a variable can share a name without ever colliding
* if you're used to Rust the syntax will feel familiar
* easy to learn (or so I hope)

## Installation

you'll need cargo installed for this, which comes with the [Rust toolchain](https://rust-lang.org/tools/install/).

easiest way, straight from the repo:

```sh
cargo install --git https://github.com/sunless2day/imi-lang
```

or clone it and install from your local copy instead:

```sh
git clone https://github.com/sunless2day/imi-lang
cd imi-lang
cargo install --path .
```

either way this gives you a binary called `imi`. if running `imi` afterward says command not found, cargo's bin folder probably isn't on your `PATH` yet, add this to your shell config (`.bashrc`, `.zshrc`, whatever you use):

```sh
export PATH="$PATH:$HOME/.cargo/bin"
```

if you're on a Windows (or non-POSIX compliant) system, figure it out yourself.

---

everything you need to know about the language lives in the spec that's part of this repository. I recommend reading it if you want the details of every single thing. everything below this is just a summary of what imi-lang contains and is capable of.

## Running a program

write your program in a file ending in `.imi`, then hand it to the interpreter.

```sh
imi program.imi
```

`imi` only accepts exactly one argument and it has to end in `.imi`. no arguments, more than one, or the wrong extension, all of those are an error.

just know that now, before a single line of your program runs, imi reads through the whole file and checks it. syntax errors, variables that don't exist, calls to functions that don't exist, calls with the wrong number of arguments, unknown methods and a `return` that doesn't fit its function's signature are all reported right away, even if they sit in code that would never run (like inside `if false { ... }`). type errors are still only caught when that code actually runs due to a design flaw with the language (that I'm planning to fix for future releases).

files saved with a byte order mark (looking at you, windows) work fine, and so do both LF and CRLF line endings.

### Running a program with a shebang

on Unix-like systems, you can also run a program directly using a shebang. add this to the very first line of your `.imi` file, with no spaces or blank lines before it:

```text
#!/usr/bin/env imi
```

this assumes `imi` is available in your `PATH` (will be if you followed the instructions above). make the file executable, then run it:

```sh
chmod u+x program.imi
./program.imi
```

the operating system uses the shebang to launch `imi`, and the interpreter ignores that line when reading your code, provided that the shebang has no leading whitespace.

## Types

| Type       | What it is                                                                                                                     |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `int`      | signed 64-bit integer                                                                                                          |
| `float`    | 64-bit floating point number, aka a double                                                                                     |
| `str`      | UTF-8 text, heap allocated. can be indexed with `[]` to pull out a single character                                            |
| `bool`     | just `true` or `false`, nothing fancier                                                                                        |
| `array[T]` | a heap allocated list of `T`. every element must share the same type, and arrays can be nested so `array[array[int]]` is valid |

## Built-in functions

these can't be overridden by user-declared functions (that's an error before the program even runs).

| Function   | What it does                                                                                                                                                                                                                                                                                                                                                            |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `print`    | prints a formatted string to stdout, no newline included. one thing tho, whole `float`s print without their trailing `.0`, so `print("{}\n", 2.0)` prints `2` not `2.0`                                                                                                                                                                                                 |
| `println`  | same as `print` but adds a newline at the end                                                                                                                                                                                                                                                                                                                           |
| `format`   | same formatting rules as `print`/`println`, but hands the result back as a `str` instead of printing it                                                                                                                                                                                                                                                                 |
| `len`      | returns the length of a `str` or `array`, as an `int`. anything else is a runtime error, and the wrong number of arguments is caught before the program runs                                                                                                                                                                                                            |
| `strslice` | grabs a "slice" of a string (the returned string is technically a new string now) and returns it. takes the string, a start index and an end index, start inclusive and end exclusive, so `strslice("hello world", 0, 5)` returns `"hello"`                                                                                                                             |
| `sleep`    | pauses the program for that many seconds, `int` or `float` both work, e.g. `sleep(2.5)` waits two and a half seconds. a negative duration is a runtime error                                                                                                                                                                                                            |
| `typeof`   | returns the type of a value as a `str`, arrays included, e.g. `typeof(true)` is `"bool"` and `typeof([[3, 5], [10, 67]])` is `"array[array[int]]"`                                                                                                                                                                                                                      |
| `elapsed`  | returns wall clock seconds since the program started, as a `float`. call it twice and subtract to time something                                                                                                                                                                                                                                                        |
| `input`    | prints an "optional" prompt (with optional I mean that the string can be empty, the function still needs a single argument of type `str`), then reads a line from stdin as a `str`. the trailing newline is stripped, everything else the user typed is kept as is                                                                                                      |
| `parse`    | turns a `str` into the most specific type it looks like, `int` first, then `float`, then `bool`. numbers have to be written the way you'd write them in imi code (with an optional `-` in front), so `"+5"`, `"1e4"`, `".5"` or `" 5"` don't count. never fails, if nothing matches it just hands back the original string. pair it with `typeof` to check what you got |
| `exit`     | stops the program right there. takes an optional `int` between 0 and 255 as the exit code, 0 if you don't give one                                                                                                                                                                                                                                                      |
| `fread`    | reads a whole file and returns its contents as a `str`. if the file can't be read for any reason, that terminates the program with an explanation of what went wrong                                                                                                                                                                                                    |
| `fwrite`   | writes a str to a file. takes a third argument, "o" to overwrite the file or "a" to append to it, no default, you have to pick one (e.g. `fwrite("path/to/file", "hello, from imi!", "o");`). either mode creates the file if it doesn't exist. same deal as `fread`, any failure terminates the program with an explanation                                            |

note for `fread` and `fwrite`: relative paths are relative to the directory you run `imi` from, not the directory the `.imi` file lives in. so `imi scripts/foo.imi` doing `fread("notes.txt")` looks for `./notes.txt`, not `scripts/notes.txt`. absolute paths work too.

`round`, `floor`, `ceiling` and `truncate` are reserved too. they aren't built-ins yet (they're planned for v2.1), but you already can't name your own functions like that, so nothing breaks once they show up.

ahead are some examples of what imi can do and how it is implemented

## Hello, world

the first program anyone writes in any language, and imi is no exception.

```rust
println("Hello, world!");
```

`println` appends a newline for you. `print` doesn't, so you'd add it yourself:

```rust
print("Hello, world!\n");
```

every statement ends with a `;`, except the ones that end in a block (`if`, `while`, `fn` and bare `{ }` blocks). a lone `;` is an empty statement and just does nothing.

## Comments

`//` comments out the rest of the line, and `/* */` comments out everything in between, across as many lines as you want. block comments can be nested, and a `/*` that's unproperly closed is an error (instead of silently eating the rest of your file).

```rust
// a line comment

/*
   a block comment
   /* with another one inside */
*/
```

## Variables

`let` declares a variable that can't be reassigned. `var` declares one that can.

```rust
let x = 5;
x = 6; // ERROR, x is immutable

var y = 5;
y = 6; // fine
```

imi also supports compound operators such as `+=`, `-=`, `*=`, `/=`, `^=` and `%=`.

```rust
var z = 10;
z += 5; // z is now 15, same as z = z + 5
```

the type can be explicit or left for imi to infer from whatever you initialize it with.

```rust
let a: int = 5; // explicit
let b = 5;       // inferred as int, same thing
```

### Mutability belongs to the binding, not the data

whether something can be changed is a property of the variable holding it, not the value itself. copy a value from a `let` into a `var` and it becomes fully mutable, copy it the other way and it becomes fully frozen. nothing about the value itself remembers where it came from.

```rust
let x = 10;
var y = x;
y = 15; // fine, y is var, doesn't matter that x was let

var m = 10;
let n = m;
n = 15; // ERROR, n is let, doesn't matter that m was var
```

this applies to arrays too, all the way down. a `var` array of arrays is mutable at every level, a `let` one is frozen at every level, and copying one into the other flips that entirely.

### Copying is always by value

assigning a variable to another, or passing it into a function, always gives you a full independent copy. this includes arrays and strings, changing one copy never changes the other, unlike Python or JavaScript. (funnily enough, under the hood imi-lang is a sinner just like them now: copies share the same memory until one of them gets changed, see [copy-on-write](#new-additions-to-imi-lang-imi-v1) further down. you just can't ever catch it doing that from imi code. feel free to clown me)

```rust
let a: array[int] = [1, 2, 3];
var b = a;
b.push(4);
println("{}", len(a)); // 3, a is untouched
println("{}", len(b)); // 4
```

in imi, two variables never point at the same data, ever. (well, secretly they do now, buddy. get whacked, lol)

### Scopes and shadowing

every `{ }` block introduces its own scope. variables declared inside a block are local to that block and can shadow variables with the same name from an outer scope.

a variable can also be redeclared in the same scope using `let` or `var`. the new binding replaces the previous one.

```rust
var a = 10;

{
    let b = a * 2;
    println("{}", b); // prints 20

    var b: str = "imi"; // redeclaring b in the same scope is fine
    println("{}", b); // prints imi
} // b goes out of scope here, a remains accessible

{
    a += 15; // a is mutated in the inner scope
}

println("{}", a); // prints 25

{
    let a = 50; // shadows the a from the outer scope
    println("{}", a); // prints 50
} // the shadowing declaration goes out of scope here

println("{}", a); // the original a is accessible again, prints 25
```

## Arrays

array literals look like `[value, value, ...]`, and every element has to be the same type.

```rust
let a = [1, 2, 3];       // inferred as array[int]
let b = ["a", "b", "c"]; // inferred as array[str]
let c = [1, "two"];      // ERROR, mixed types
```

mixing `int` and `float` in the same literal is the one exception, they all just get promoted to `float`.

```rust
let d = [1, 2.5, 3]; // becomes array[float], really [1.0, 2.5, 3.0]
```

an empty array has nothing to infer a type from, so it needs an explicit one.

```rust
var e: array[int] = []; // fine
var f = [];              // ERROR, can't infer the type
```

empty arrays nested inside another array are fine though, they fit any array type, so the other elements decide.

```rust
var g: array[array[int]] = [[], []]; // fine
var h = [[1, 2], []];                // array[array[int]]
```

once an empty array is stored with a type, it keeps that type. an empty `array[int]` is still an `array[int]`, so it can't be assigned to an `array[str]` just because it happens to be empty.

arrays can be compared with `==` and `!=`, element by element (nested arrays too). the element types have to fit each other, and there's no ordering, so `<` and friends are an error.

```rust
println("{}", [1, 2] == [1, 2]);     // true
println("{}", [[1], [2]] == [[1.0], [2.0]]); // true, int and float compare numerically
println("{}", [1] == ["a"]);         // ERROR, array[int] vs array[str]
println("{}", [1] < [2]);            // ERROR, arrays have no ordering
```

## Strings

string literals go in double quotes, and support the escapes `\n`, `\t`, `\r`, `\\`, `\"` and `\0`. a string can also span multiple lines.

`+` glues two strings together, and `+=` appends to a `var` string. a string plus a number is an error though, I made `format` for that.

```rust
var s = "foo" + "bar";      // "foobar"
s += "!";                   // "foobar!"
let msg = format("{} apples", 3); // "3 apples"
let bad = "apples: " + 3;   // ERROR, str + int
```

indexing a string gives you the character at that position, as a one-character `str` (there's no separate `char` type). indices count characters, not bytes, so emojis and other non-ASCII stuff work the way you'd expect. same goes for `len` and `strslice`.

```rust
let word = "héllo";
println("{}", word[1]);   // é
println("{}", len(word)); // 5, not 6
```

a `var` string can have its characters replaced one at a time, as long as the new value is exactly one character long. `let` strings can't be changed, and compound assignment on a single character (`s[0] += "x"`) isn't a thing.

```rust
var t = "cat";
t[0] = "b";   // t is now "bat"
t[0] = "ch";  // ERROR, has to be one character
```

strings can be compared with `==` and `!=`, but they have no ordering, so `"a" < "b"` is an error.

## Doing some simple math

imi has all the arithmetic operators you'd expect.

```rust
println("{}", 2 + 3);   // 5
println("{}", 10 - 4);  // 6
println("{}", 3 * 3);   // 9
println("{}", 7 % 2);   // 1
println("{}", 2 ^ 8);   // 256, ^ means exponentiation here, not xor
```

`int / int` truncates toward zero, same as Rust or C. to get a real quotient, at least one side has to be a `float`.

```rust
println("{}", 5 / 2);   // 2, truncated
println("{}", 5.0 / 2); // 2.5
```

`%` follows the sign of the dividend, not the divisor, again imitating Rust and C rather than Python.

```rust
println("{}", -7 % 3); // -1
println("{}", 7 % -3); // 1
```

`int` and `float` mix freely in arithmetic. a single `float` coerces the whole expression into that type.

```rust
println("{}", 5 + 2.5); // 7.5
```

some things are errors instead of quietly giving you a weird result:

- **dividing by zero**, and `%` by zero, for `float` as well as `int`. `1.0 / 0.0` is an error, not infinity.
- **no infinity or NaN.** a `float` result that isn't a real, finite number (like `10.0 ^ 400` or `(-8.0) ^ 0.5`) is an error.
- **integer overflow.** an `int` result that doesn't fit in 64 bits is an error, it never wraps around.
- **an `int` to a negative `int` power.** `2 ^ -1` would need a fraction, which an `int` can't hold, so write `2.0 ^ -1` (that's `0.5`).

```rust
println("{}", 10 / 0);                  // ERROR, division by zero
println("{}", 9223372036854775807 + 1); // ERROR, integer overflow
println("{}", 2.0 ^ -1);                // 0.5
```

and a number glued to letters, like `67boo` or `1e10`, is an error too, not a number followed by a name.

comparisons work the way you'd expect too.

```rust
println("{}", 5 > 3);          // true
println("{}", 5 == 5.0);       // true, int and float can be compared directly
println("{}", "cat" == "dog"); // false
println("{}", "5" == 5);       // ERROR, a str and an int can't be compared
```

values of two different types can't be compared at all, not even with `==` (so `"5" == 5` and `1 == true` are errors, not `false`). `int` against `float` is the only exception. if you're comparing user input against a number, `parse` it first.

for logic, imi spells things out instead of using symbols. there's no `&&`, `||` or `!`, just `and`, `or` and `not`.

```rust
let age = 20; // `int` is being inferred from the initializer's type

if age >= 18 and age < 67 {
    println("you're an adult");
}

if not (age < 18) {
    println("same thing, just written differently");
}
```

`not` can come right after another operator, so `a == not b` works and means `a == (not b)`.

normal precedence rules apply too, so `2 + 3 * 4` is `14`, not `20`. use parentheses whenever you want to be explicit about it.

one more gotcha, unary `-` actually binds looser than `^`, so `-5 ^ 2` means `-(5 ^ 2)`, not `(-5) ^ 2`.

```rust
println("{}", -5 ^ 2);   // -25
println("{}", (-5) ^ 2); // 25
```

minus signs can't be stacked either, `--5` is an error. write `-(-5)` like you would in math. (`2 - -3` is fine, that's just a subtraction followed by a negative number)

also there's no unary `+`, writing `+5` isn't valid syntax.

## Control Flow

`if`/`else` and `while` work about how you'd expect.

```rust
let n = 7;

if n % 2 == 0 {
    println("even");
} else {
    println("odd");
}
```

```rust
var i = 0;
while i < 5 {
    println("{}", i);
    i += 1;
}
```

`break` exits a loop, `continue` skips straight to the next iteration.

one thing worth knowing, the condition in an `if` or `while` has to be a `bool`, no exceptions. imi has no concept of "truthiness" like Python or C have, so an `int` such as `0` or `1` can't be used as a condition directly.

```rust
if 0 { }      // will error at runtime, 0 is not a bool
if n != 0 { } // do this instead
```

## Functions

functions can be called and declared anywhere in the file, order doesn't matter. declarations only work at the top level though, not nested inside another function or block. imi knows about every function declaration before it runs anything, so a function can be called before its own declaration even shows up further down.

```rust
println("{}", double(5)); // works fine even though double isn't declared yet

fn double(n: int) -> int {
    return n * 2;
}
```

a function can declare a return type with `->`. if it does, it has to return a value of that type (an `int` is promoted to a `float` if needed), and reaching the end of the function without returning is an error. a function without `->` doesn't give back anything usable, so a bare `return;` is the only `return` it can have, and storing or printing its result is an error.

```rust
fn half(n: float) -> float {
    return n / 2;
}

fn shout(msg: str) {
    if msg == "" {
        return; // leave early, no value
    }
    println("{}!", msg);
}

let h = half(5);     // 2.5, 5 is promoted to 5.0
let x = shout("hi"); // ERROR, shout doesn't return anything
```

parameters are mutable, like `var`s. since arguments are copied in, changing a parameter only changes the function's own copy.

```rust
fn countdown(n: int) {
    while n > 0 {
        println("{}", n);
        n -= 1; // fine, the caller's value is untouched
    }
}
```

declaring two functions with the same name is an error, even if they'd never both actually get called.

```rust
fn greet() {
    println("hi");
}

fn greet() { // ERROR, greet is already declared
    println("hey");
}
```

functions and variables live in completely separate namespaces, so a function and a variable can share the same name without any conflict at all.

```rust
fn foo() {
    println("i'm a function");
}

let foo = 5; // fine, this is a totally different foo

foo();               // calls the function, prints "i'm a function"
println("{}", foo);  // reads the variable, prints 5
```

worth being clear on though, functions aren't values in imi. you can't store one in a variable, pass one as an argument, or return one from another function. `let f = foo;` isn't a thing, a function can only ever be reached by calling it directly by name.

## A few simple programs

### Greeter

```rust
let name = input("Enter your name: ");
println("Hello, {}!", name);
```

note: the first argument to `print`/`println`/`format` must be a string literal. using a string variable, or any other kind of expression, is illegal on purpose. keep that in mind.

and just like rust, `{}` is the only placeholder. values always go in as arguments, so `println("{name}");` is an error, not a way to print `name`. a stray `{` or `}` is an error too, write `{{` or `}}` if you want a literal brace.

### A very simple calculator

```rust
let num1 = parse(input("enter a number: "));
let num2 = parse(input("enter a number again: "));

// uses the typeof function to check if parse was able to do its job
if typeof(num1) != "int" or typeof(num2) != "int" {
    println("both inputs must be of type int!");
    exit(1); // exits with status code 1
}

println("{} + {} = {}", num1, num2, num1 + num2);
```

### FizzBuzz

it can even solve leetcode problems.

```rust
// this is also how you declare a function in imi.
// yes, it looks identical to Rust for comfort
fn fizzbuzz(n: int) -> array[str] {
    var solution: array[str] = [];

    var i = 1;

    while i <= n {
        if i % 3 == 0 and i % 5 == 0 {
            solution.push("fizzbuzz");
        } else if i % 5 == 0 {
            solution.push("buzz");
        } else if i % 3 == 0 {
            solution.push("fizz");
        } else {
            solution.push(format("{}", i));
        }
        i += 1;
    }
    return solution;
}
```

### Nested arrays and strings

arrays can hold other arrays, and strings can be indexed just like arrays.

```rust
var grid: array[array[int]] = [[1, 2, 3], [4, 5, 6]];
grid[1][2] = 42;
println("{}", grid[1][2]); // 42

let word = "hello";
println("{}", word[0]);            // "h"
println("{}", strslice(word, 1, 4)); // "ell"
```

### Array methods

mutable arrays also ship with useful built-in methods: `.push()`, `.pop()`, and `.remove()`.

```rust
var fruits = ["apple", "banana", "cherry"];

fruits.push("strawberry");
// fruits is now ["apple", "banana", "cherry", "strawberry"]

let fruit = fruits.pop();
// `.pop()` removes and returns the last element

let another_fruit = fruits.remove(1);
// `.remove(n)` removes and returns the element at index n

println("{}\n{}\n{}", fruit, another_fruit, fruits);
/*
prints:
strawberry
banana
[apple, cherry]
*/
```

`.push(T)` adds an element T to the end of the array. `.pop()` removes and returns the last element, while `.remove(n)` removes and returns an element at index n.

these methods work on `var` arrays and on temporary arrays that aren't stored anywhere, like `[1, 2, 3].pop()` or `make_list().remove(0)` (the method runs, you get its result, and the changed array is thrown away). using them on a `let` array is yet another runtime error, and so is `.pop()` on an empty array or `.remove(n)` with an index that's out of bounds. any other method name, or the wrong number of arguments, gets caught before the program even runs.

## Welcome to imi-lang v2!

a lot has changed, and I'm here to list most of it.

### 1. new functions, coming soon: `round`, `floor`, `ceiling` and `truncate`

these functions will let you convert a `float` to an `int`. you can also feed them an `int` and get the same thing back (duh).

I got enlightened after hearing about Common Lisp's concept of [*float contagion*](http://www.lispworks.com/documentation/HyperSpec/Body/12_ada.htm). it states that when a rational number (integers are rationals, so basically `int` in imi) and a float are combined in an operation, the rational is converted to a float first, so the types don't conflict.

imi-lang already does this:

- `int` with `int` yields an `int`
- as soon as a `float` is involved, it yields a `float`
- and once an `int` has become a `float`, there's no going back (at least not implicitly)

which reminded me of how `IO` is "contagious" in haskell: once something is in `IO`, it can't get back out. and that was when I stumbled upon haskell's functions for turning floats back into ints, which is part of what led me to the idea for this whole thing.

they aren't in v2 yet, but they're planned for a future update (probably v2.1). the names are already reserved though (there is a clear restriction in the parser for this), so you can't declare your own `round`, `floor`, `ceiling` or `truncate` function, and nothing will break when the real ones show up. soon you'll be able to safely turn floats back into integers! be happy (；¬_¬)

### 2. smaller and faster

a few optimizations were added to imi-lang, both in terms of speed and binary size.

- **a smaller binary.** a few build flags were enough to debloat the final binary from ~770KB to ~530KB. that's just a small detail I wanted to mention: imi-lang is smaller now.
- **a resolver.** it's a little static analysis pass for imi that runs right after the parser, before any imi code is actually executed. it works out ahead of time which declaration every variable refers to and which function every call goes to, which is everything we previously looked up in hashmaps at runtime. hashing a name on every single access to find it in a hashmap is a lot slower than you'd think, so now variables just live in slots of a plain vector, and functions are found by their index, which is noticeably faster.
- **faster strings.** there's now a fast path for ASCII strings: getting the character at a given position used to copy the whole string into a list of characters first, on every single access (O(n)). on ASCII text it's O(1) now, and non-ASCII text remembers where the last lookup landed, so looping over it with `s[i]` only steps one character at a time instead of walking from the start on every access. appending to a string with `+=` also happens in place now, instead of copying the whole string all over again (as long as no other variable shares it ofc).
- **faster arrays.** arrays now remember their element type, so passing a big array to a function no longer means checking every single element's type on every call. that went from O(n) to O(1).

### 3. (breaking) changes

because this is a v2 release, some v1 imi programs are no longer valid. it would've been a big deal if imi-lang was bigger, but the userbase is around 2 people, and I'm one of them... so it doesn't matter tbh. anyway!

what breaks:

- **errors in code that never runs.** the resolver also lets imi catch mistakes like undeclared variables, calls with the wrong number of arguments, unknown methods, or a `return` that doesn't match its function, even in code that never runs (like something inside `if false { ... }`). the previous version only noticed them if that code actually ran.
- **`type` was renamed to `typeof`.** you can already see that in the rest of the readme (and in the spec/source, if you care).
- **`parse` only accepts valid imi numbers now.** it used to rely on the number parsing rust provides, which accepts a lot more than imi does: scientific notation (`"1.5e4"`), a leading `+`, `".5"`, and it could even produce infinity. so that had to go. `parse("1.5e4")` now just gives you the string back.
- **no more infinity or NaN.** a `float` result that isn't a real, finite number (like `10.0 ^ 400` or `(-8.0) ^ 0.5`) is now an error, the same way dividing by zero already was.
- **a `str` and a number can't be compared anymore.** `"5" == 5` used to be `false`, and is now an error, the same way `1 == true` already was. if you compare user input against a number, `parse` it first.
- **`-0` prints as `0`.** `0.0 * -1.0` used to print `-0`, which only ever confused people.
- **empty arrays keep their type.** once `[]` is stored in an `array[int]` variable, it stays an `array[int]`, so it can't be assigned to an `array[str]` anymore just because it happens to be empty.
- **an unclosed `/*` is an error**, instead of silently commenting out the rest of the file.
- **a number glued to letters is an error.** `67boo` is now reported as a malformed number, instead of being read as `67` followed by `boo`. most of the time that split just led to a confusing error talm bout some missing `;`, but it also meant `x == 5or false` quietly worked, because `5or` was read as `5 or`. now you need the space so they count as two separate tokens.
- **a placeholder count mismatch** in `print`/`println`/`format` (like `println("{} {}", 1);`) is caught before the program runs, instead of only when that line runs.

what's new (nothing breaks anything here):

- **empty statements.** a lone `;` is now valid, which I don't know why I never thought about before. C and Rust allow it, so why shouldn't imi-lang?
- **`not` after an operator.** `a == not b` works now, the same way `2.0 ^ -1` always did.
- **arrays support `==` and `!=`**, compared element by element.
- **methods on temporaries**, like `[1, 2, 3].pop()`.
- **files saved with a byte order mark** (I can't handle windows anymore) are accepted now, and a line break inside a string is always `\n`, whether the file uses LF or CRLF line endings.

### 4. a better spec

there are more additions to the spec, and therefore to the implementation itself. I was very focused on the implementation and almost left the spec as an afterthought, but reading through it again made me realize how much it was missing.

so I instructed my LLM of choice to make additions and changes. and yes, I didn't write it all myself. I simply write a draft of my language's rules, let AI refine/rewrite it for me, and then review the result. what? you thought I wrote it alone? check out [`readme.txt`](language-specification/readme.txt).

the spec is a lot more complete now (it even has a full grammar section now), and it no longer depends on this particular implementation (which I thought was fine, but it turns out it isn't). so yeah, in summary: a better spec, with new rules and more edge cases settled.

### 5. bug fixes

as always, more bugs and confusing edge cases were fixed. I believe imi-lang is very robust now, although I've always thought so and ended up finding more bugs than I expected. I'd appreciate an issue if you run into any unexpected bugs.

## new additions to imi-lang! (imi v1)

a friend of mine working on this project as well (their repo is [*here*](https://github.com/max-min-median/uwulang-haskell) btw) suggested a way to optimize the imi interpreter by using references under the hood. I thought about it for a bit and ended up with this:

heap-backed data can now share the same underlying allocation through reference counting until one of the values needs to mutate it. the specific details are in the spec (like always), but in short:

**imi's copy semantics are still intact. the underlying implementation is just free to optimize how those semantics are achieved.**

```rust
let s1 = "hello";
// "hello" is allocated on the heap and s1 holds a reference-counted pointer to it.
// so far, nothing strange.

let s2 = s1;
// instead of eagerly cloning "hello" into a second allocation,
// s2 can share the same underlying string with s1.
```

so now `s1` and `s2` may point to the exact same data on the heap. from imi code, though, they still behave like completely independent values. you can pass them into functions, concatenate them, index them, format them, and so on exactly like before. ideally, you won't notice anything changed except that the interpreter has less unnecessary copying to do.

now you may ask: okay, but what if `s2` is mutable and we try to mutate data that's currently shared by both variables?

```rust
let s1 = "hello";

var s2 = s1;

s2[4] = "👹";
```

at first glance you'd expect `s2` to mutate the same string that `s1` is looking at, which would also change the value behind an immutable binding. that would obviously break imi's existing semantics.

instead, right before the mutation happens, `s2` gets its own private copy of the shared data. the mutation is then performed on that copy, while `s1` keeps pointing at the original `"hello"`.

so after that:

```rust
println("{}", s1); // hello
println("{}", s2); // hell👹
```

this is **copy-on-write**. earlier, heap-backed values were eagerly cloned whenever they were copied, even if neither copy was ever going to be mutated. now the interpreter can share the allocation for as long as that is safe, and only clone when a mutation actually makes it necessary.

arrays use the same idea, including nested arrays. from the language's point of view nothing changed: assignment and function arguments still have value semantics, and mutating one copied value can never mutate another one by accident.

### nicer error messages

errors now show the line they happened on, with a `^` under the spot that caused it:

```text
error at line x, column y: Division by zero is not allowed.
x |     return a / 0;
  |                ^
```

I programmed it so the red/green coloring only shows up when the error is printed to a terminal. redirect stderr to a file or pipe it into another program and you get plain text instead. set the `NO_COLOR` environment variable if you never want colors [(thank whoever this is)](https://no-color.org/).

## What imi can't do (I suppose)

honestly, not much comes to mind. it's turing complete after all. you probably won't be able to write the next big thing with it, for sure.

although, I did wonder if anyone would ever implement imi-lang in imi-lang if `fread()` was ever added to the language. well, `fread()` and `fwrite()` are both a thing now, so that joke's on me.

### Limits of this interpreter

the spec leaves these up to each implementation, so here are imi's own:

- functions can call each other (or themselves) up to 12,800 levels deep. going past that is an error, not a crash
- code can be nested up to 10,000 levels deep (parentheses, blocks, `else if` chains, arrays...). going past that is reported before the program even runs
- `sleep` can wait for anything under 2^64 seconds (about 585 billion years). longer than that is an error

if a recursive function's body is itself nested really deeply, the interpreter can run out of stack a bit before 12,800 calls. that's reported as an error too, not a crash.
