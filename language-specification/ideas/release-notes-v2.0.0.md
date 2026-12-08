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

so I instructed my LLM of choice to make additions and changes. and yes, I didn't write it all myself. I simply write a draft of my language's rules, let AI refine/rewrite it for me, and then review the result. what? you thought I wrote it alone? check out [`readme.txt`](https://github.com/sunless2day/imi-lang/blob/v2.0.0/language-specification/readme.txt).

the spec is a lot more complete now (it even has a full grammar section now), and it no longer depends on this particular implementation (which I thought was fine, but it turns out it isn't). so yeah, in summary: a better spec, with new rules and more edge cases settled.

### 5. bug fixes

as always, more bugs and confusing edge cases were fixed. I believe imi-lang is very robust now, although I've always thought so and ended up finding more bugs than I expected. I'd appreciate an issue if you run into any unexpected bugs.
