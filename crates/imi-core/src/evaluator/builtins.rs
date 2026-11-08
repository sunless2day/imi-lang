use super::{
    Interpreter,
    types::{type_name, value_type_name},
    value::{ImiStr, Value, as_f64, count, write_value},
};
use crate::{
    ast::{Builtin, ExprNode},
    error::LangError,
    resolver::builtin_arg_count,
};
use std::{
    io::{self, Write},
    rc::Rc,
    thread,
    time::Duration,
};

impl Interpreter {
    // keeping this as one method seemed like a necessary refactor for this huge mess of a module
    /// the implementation for builtins live inside an isolated method
    /// instead of sharing eval_call with user functions.
    pub(super) fn eval_builtin(
        &mut self,
        builtin: Builtin,
        arg_values: &[Value],
        call_site: &ExprNode,
    ) -> Result<Value, LangError> {
        // the resolver already checked how many arguments each call has, so the arms only
        // check types (any count mismatch they still catch is just a safety net, for why not?)
        // the parser already turned the name into a `Builtin`, so this match is a jump table,
        // not a chain of string comparisons
        match builtin {
            Builtin::Println | Builtin::Print | Builtin::Format => {
                let s = self.do_format(arg_values, call_site)?;
                // println!/print! panic if stdout is closed (e.g. piping into `head`),
                // so we write through io::stdout() and ignore the error instead,
                // a closed stream is not worth crashing the whole interpreter over tbh
                match builtin {
                    Builtin::Format => return Ok(Value::str(s)),
                    Builtin::Println => {
                        let _ = writeln!(io::stdout(), "{}", s);
                    }
                    _ => {
                        let _ = write!(io::stdout(), "{}", s);
                        io::stdout().flush().ok();
                    }
                }
                // functions like print and println have nothing relevant to return,
                // unlike format (that returns a formatted string).
                // we end up returning Void anyway to have something to return (see docs in Value)
                Ok(Value::Void)
            }
            Builtin::Len => match arg_values {
                // both lengths are stored, so this is O(1) for strings too (it used to walk the whole string)
                [Value::Str(s)] => Ok(Value::Int(s.char_len() as i64)),
                [Value::Array(arr)] => Ok(Value::Int(arr.items.len() as i64)),
                [v] => Err(call_site.error(format!(
                    "'len' expects a str or array, found {}.",
                    type_name(v)
                ))),
                _ => Err(arg_count_error(builtin, arg_values, call_site)),
            },
            Builtin::Strslice => match arg_values {
                [Value::Str(s), Value::Int(start), Value::Int(end)] => {
                    let (start, end) = (*start, *end);
                    // no more collecting the whole string into a Vec<char> on every call.
                    // the bounds check uses the cached length, and substring() only walks as far as `end`
                    // (or doesn't, at all, for ASCII strings)
                    if start < 0 || end < start || end as usize > s.char_len() {
                        return Err(call_site.error(format!(
                            "'strslice' range {}..{} out of bounds (str has {}).",
                            start,
                            end,
                            count(s.char_len(), "character")
                        )));
                    }
                    // the conditions above guarantee 0 <= start <= end <= len, so both casts are safe
                    Ok(Value::Str(Rc::new(
                        s.substring(start as usize, end as usize),
                    )))
                }
                [Value::Str(_), a, b] => Err(call_site.error(format!(
                    "'strslice' expects (str, int, int), found ({}, {}).",
                    type_name(a),
                    type_name(b)
                ))),
                [v, _, _] => Err(call_site.error(format!(
                    "'strslice' expects a str as its first argument, found {}.",
                    type_name(v)
                ))),
                _ => Err(arg_count_error(builtin, arg_values, call_site)),
            },

            Builtin::Sleep => match arg_values {
                [v] => {
                    let secs = as_f64(v).map_err(|e| call_site.error(e))?;
                    // from_secs_f64 panics on negative, NaN and absurdly huge values,
                    // and I want every possible error (at the language-level) to be a LangError instead of Rust's runtime panics.
                    // (a manual range check against Duration::MAX would cut it, but MAX rounds UP when turned into an f64,
                    // so the biggest "allowed" value still panicked)
                    let duration = Duration::try_from_secs_f64(secs).map_err(|_| {
                        call_site.error(format!("'sleep' can't sleep for {} seconds.", secs))
                    })?;
                    thread::sleep(duration);
                    Ok(Value::Void)
                }
                _ => Err(arg_count_error(builtin, arg_values, call_site)),
            },
            Builtin::Typeof => match arg_values {
                // `[]` (or `[[], []]`) hasn't been given an element type yet, so there's no fixed type.
                // once it lands in a typed variable or next to a typed element it inherits it
                [Value::Array(arr)] if arr.elem.is_none() => Err(call_site.error(
                    "Cannot determine the element type of an empty array literal. Give it a type first, e.g. 'var x: array[int] = [];'",
                )),
                // a function without a return type hands back void, which is "nothing", not a value with a type
                [Value::Void] => Err(call_site.error(
                    "Cannot get the type of a void value. This call doesn't produce a usable value.",
                )),
                [v] => Ok(Value::str(value_type_name(v))),
                _ => Err(arg_count_error(builtin, arg_values, call_site)),
            },
            Builtin::Elapsed => match arg_values {
                [] => Ok(Value::Float(self.start.elapsed().as_secs_f64())),
                _ => Err(arg_count_error(builtin, arg_values, call_site)),
            },
            Builtin::Input => match arg_values {
                [Value::Str(prompt)] => {
                    // unlike print!, write! gives us the I/O error instead of panicking,
                    // so input() can keep the evaluator's "runtime failures become LangError" rule.
                    // and yes, it is worth raising a LangError over this
                    write!(io::stdout(), "{}", prompt)
                        .map_err(|e| call_site.error(format!("Failed to write prompt: {}", e)))?;
                    io::stdout()
                        .flush()
                        .map_err(|e| call_site.error(format!("Failed to flush stdout: {}", e)))?;

                    let mut input = String::new();
                    io::stdin()
                        .read_line(&mut input)
                        .map_err(|e| call_site.error(format!("Failed to read input: {}", e)))?;

                    // strips the trailing newline, and '\r' too so CRLF on windows (yes, THE windows...) doesn't sneak into the value
                    Ok(Value::str(input.trim_end_matches(['\n', '\r'])))
                }
                [v] => {
                    Err(call_site.error(format!("'input' expects a 'str', got {}.", type_name(v))))
                }
                _ => Err(arg_count_error(builtin, arg_values, call_site)),
            },
            Builtin::Exit => {
                let code = match arg_values {
                    [] => 0,
                    [Value::Int(n)] => {
                        if *n < 0 || *n > 255 {
                            return Err(call_site.error(format!(
                                "'exit' expects a code between 0 and 255, got {}.",
                                n
                            )));
                        }
                        *n as i32
                    }
                    [v] => {
                        return Err(call_site
                            .error(format!("'exit' expects an 'int', got {}.", type_name(v))));
                    }
                    _ => return Err(arg_count_error(builtin, arg_values, call_site)),
                };
                // yeah... this just kills the process. no LangError, no panic, just death.
                // I make an exception from the "every error should be a LangError" rule
                // for this function because it quite literally is a process killer
                io::stdout().flush().ok();
                std::process::exit(code);
            }
            Builtin::Parse => match arg_values {
                // never fails by design:
                // anything it can't parse comes back as the original string.
                // whether that's forgiving or a footgun, it IS the spec
                // (and yes, I wrote it)
                [Value::Str(s)] => Ok(parse_value(s)),
                [v] => {
                    Err(call_site.error(format!("'parse' expects a 'str', got {}.", type_name(v))))
                }
                _ => Err(arg_count_error(builtin, arg_values, call_site)),
            },
            Builtin::Fread => match arg_values {
                // no special error handling beyond what std::fs::read_to_string offers us,
                // it already returns a message containing the reason of why the function failed
                // (file not found, permission denied, not valid UTF-8. etc...)
                [Value::Str(path)] => match std::fs::read_to_string(path.as_str()) {
                    Ok(contents) => Ok(Value::str(contents)),
                    Err(e) => {
                        Err(call_site.error(format!("'fread' failed to read '{}': {}", path, e)))
                    }
                },
                [v] => {
                    Err(call_site.error(format!("'fread' expects a str, found {}.", type_name(v))))
                }
                _ => Err(arg_count_error(builtin, arg_values, call_site)),
            },
            Builtin::Fwrite => match arg_values {
                // "o" overwrites the file (creating it if it's missing), "a" appends to it
                // (also creating it if it's missing). no default mode on purpose, silently
                // overwriting a file is precisely the thing that requires an explicit option
                // same error handling as fread
                [Value::Str(path), Value::Str(contents), Value::Str(mode)] => {
                    let result = match mode.as_str() {
                        "o" => std::fs::write(path.as_str(), contents.as_str()),
                        "a" => std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(path.as_str())
                            .and_then(|mut f| f.write_all(contents.as_str().as_bytes())),
                        _ => {
                            return Err(call_site.error(format!(
                                "'fwrite' expects 'a' or 'o' as its mode, found '{}'.",
                                mode
                            )));
                        }
                    };
                    // the contents stay out of the message, a big write used to dump all of it into stderr
                    match result {
                        Ok(()) => Ok(Value::Void),
                        Err(e) => Err(call_site.error(format!(
                            "'fwrite' failed to write to '{}': {}",
                            path, e
                        ))),
                    }
                }
                [Value::Str(_), Value::Str(_), v] => Err(call_site.error(format!(
                    "'fwrite' expects (str, str, str), found (str, str, {}).",
                    type_name(v)
                ))),
                [Value::Str(_), v, _] => Err(call_site.error(format!(
                    "'fwrite' expects (str, str, str), found (str, {}, ...).",
                    type_name(v)
                ))),
                [v, _, _] => Err(call_site.error(format!(
                    "'fwrite' expects a str as its first argument, got {}.",
                    type_name(v)
                ))),
                // wrong number of arguments. the resolver already catches this, so it's just a safety net
                _ => Err(arg_count_error(builtin, arg_values, call_site)),
            },
        }
    }

    /// positional formatting: every `{}` in the template consumes the next
    /// argument in order. `{{` and `}}` are escapes for literal braces.
    /// the parser already made sure the template is a literal with exactly one argument per `{}`,
    /// so the two count errors below can't actually happen anymore. they stay as a safety net
    fn do_format(&self, args: &[Value], call_site: &ExprNode) -> Result<String, LangError> {
        let Some(Value::Str(template)) = args.first() else {
            // safe (but fragile) since the parser ensures the first argument is a string
            unreachable!("bro, I swear you told me this was safe. damned be the parser");
        };

        let mut result = String::new();
        let mut arg_iter = args[1..].iter();
        let mut chars = template.as_str().chars().peekable();

        while let Some(c) = chars.next() {
            if c == '{' && chars.peek() == Some(&'{') {
                chars.next();
                result.push('{'); // '{{' is an escaped '{'
            } else if c == '{' && chars.peek() == Some(&'}') {
                chars.next();
                match arg_iter.next() {
                    Some(v) => write_value(&mut result, v).map_err(|e| call_site.error(e))?,
                    None => {
                        return Err(call_site.error(format!(
                            "Not enough arguments for format string '{}'.",
                            template
                        )));
                    }
                }
            } else if c == '}' && chars.peek() == Some(&'}') {
                chars.next();
                result.push('}'); // '}}' for symmetry
            } else {
                result.push(c);
            }
        }
        if arg_iter.next().is_some() {
            return Err(call_site.error(format!(
                "Too many arguments for format string '{}'.",
                template
            )));
        }
        Ok(result)
    }
}

/// the safety net's error for a wrong argument count (the resolver already rejects every one).
/// the message comes from the resolver's own check, so the wording only lives in one place
fn arg_count_error(builtin: Builtin, arg_values: &[Value], call_site: &ExprNode) -> LangError {
    // the `_` arms that call this only match counts the resolver rejects, so it's always an Err.
    // if a count and an arm ever disagree, it's still a LangError instead of a panic
    let message = builtin_arg_count(builtin, arg_values.len())
        .err()
        .unwrap_or_else(|| {
            format!(
                "Internal evaluator error: '{}' got a valid argument count but no arm matched it.",
                builtin.name()
            )
        });
    call_site.error(message)
}

/// what `parse` accepts is exactly imi's own number syntax (plus an optional leading '-'),
/// and `true`/`false`. rust's parsers are only used AFTER the shape is checked, so things they'd
/// happily accept on their own ("+5", ".5", "1.5e4", "inf", ...) never make it
fn parse_value(s: &Rc<ImiStr>) -> Value {
    let text = s.as_str();
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    // oh, the beauty and elegance of closures
    let all_digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let parsed = match unsigned.split_once('.') {
        // if it's too large for an `int`, it falls back to the string
        None if all_digits(unsigned) => text.parse::<i64>().ok().map(Value::Int),
        // same for a float too large to be finite
        Some((whole, frac)) if all_digits(whole) && all_digits(frac) => text
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .map(Value::Float),
        _ => match text {
            "true" => Some(Value::Bool(true)),
            "false" => Some(Value::Bool(false)),
            _ => None,
        },
    };
    parsed.unwrap_or_else(|| Value::Str(Rc::clone(s)))
}
