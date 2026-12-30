# imi rounding (draft)

status: *decided*, not implemented yet. target: **imi-lang 2.1**.

four built-in functions that turn a `float` into an `int`. the names are already reserved since 2.0, so nothing breaks when they show up.

plus a fifth one for the other direction: [`to_float`](#to_float), which turns an `int` into a `float`.

| built-in      | goes                                   | `2.5` | `-2.5` | `2.4` | `-2.4` |
| ------------- | -------------------------------------- | ----- | ------ | ----- | ------ |
| `round(x)`    | to the nearest int, halves away from 0 | `3`   | `-3`   | `2`   | `-2`   |
| `floor(x)`    | down                                   | `2`   | `-3`   | `2`   | `-3`   |
| `ceiling(x)`  | up                                     | `3`   | `-2`   | `3`   | `-2`   |
| `truncate(x)` | towards 0 (drops the fraction)         | `2`   | `-2`   | `2`   | `-2`   |

- the result is always an `int`. an `int` argument comes back unchanged.
- any other type is a runtime error, and the wrong number of arguments is a static error, like every other built-in.
- `truncate` cuts the same way `int / int` does: `-7 / 2` and `truncate(-7.0 / 2)` are both `-3`.

## halves

`round` goes away from zero, so `2.5` gives `3` and `-2.5` gives `-3`. it's what you learn in school, and what rust and C do.

common lisp and haskell, where the idea for these functions came from, round halves to the nearest *even* number instead, so `2.5` gives `2` there. that's better for statistics, but it's surprising if you don't know about it.

## results that don't fit

a `float` can be a lot bigger than any `int`, so `round(10.0 ^ 300)` is a runtime error. that's the rule imi already has for `int` arithmetic: it never wraps and never saturates.

## `to_float`

`to_float(x)` turns an `int` into a `float`, so `to_float(5)` is `5.0`. today you have to write it yourself:

```rust
fn to_float(integer: int) -> float { return integer; }
```

- it's the same conversion as the `int` -> `float` promotion. it never fails, but an `int` past `2^53` may get rounded, because not all of them have an exact `float`.
- unlike the other four, this name is **not** reserved in 2.0. a program that declares its own `to_float`, like the one above, is an error in 2.1 until that function is removed or renamed.
- *not settled:* what a `float` argument does. it could come back unchanged, like an `int` does in `round`, or be a runtime error, like in the function above.

## implementation notes

- rust's `as i64` saturates, so `1e300 as i64` quietly gives `i64::MAX`. the range has to be checked first.
- the check is `f >= -2^63 and f < 2^63`, with `2^63` written as a float. `f <= i64::MAX as f64` looks right but isn't: `i64::MAX` has no exact float, so it rounds *up* to `2^63` and lets that one through.
- don't write `round` as `floor(x + 0.5)`: it turns `-2.5` into `-2`, and `0.49999999999999994` into `1`. rust's `f64::round` gets both right.
