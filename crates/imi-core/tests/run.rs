//! ignore this (or don't, idrc), just tests to ensure things work the way they're supposed to

#[test]
fn a_valid_program_runs() {
    assert!(imi_core::run("var x = 1; x += 1;").is_ok());
}

#[test]
fn division_by_zero_points_at_the_zero() {
    let err = imi_core::run("let x = 10;\nlet y = x / 0;").unwrap_err();
    assert_eq!(err.location, Some((2, 13)));
}

#[test]
fn errors_come_with_a_suggestion_when_there_is_one() {
    let err = imi_core::run("let x = 1 ! 2;").unwrap_err();
    assert_eq!(err.suggestion.as_deref(), Some("Did you mean '!='?"));
}

// typed arrays: an array remembers its element type, even while it's empty
#[test]
fn a_typed_empty_array_keeps_its_type_through_a_return() {
    // this used to fail with "Cannot infer the element type of an empty array literal"
    let src = "fn none() -> array[str] { return []; } let r = none(); let t: str = typeof(r);";
    assert!(imi_core::run(src).is_ok());
}

#[test]
fn an_empty_array_of_one_type_is_not_an_array_of_another() {
    let err = imi_core::run("var a: array[int] = [];\nvar b: array[str] = a;").unwrap_err();
    assert_eq!(err.location.map(|(line, _)| line), Some(2));
    assert!(
        err.message
            .contains("declared as array[str] but initialized with array[int]")
    );
}

#[test]
fn an_untyped_empty_literal_still_fits_any_array_type() {
    let src = "var g: array[array[float]] = [[], []]; g[0].push(1); var e: array[bool] = [];";
    assert!(imi_core::run(src).is_ok());
}

// scoping rules, which the resolver now works out before the program runs. great, innit?
#[test]
fn a_name_refers_to_the_closest_earlier_declaration() {
    // inside the block, the first read still sees the outer x: the inner one isn't declared YET
    let src = "let x = 1; { let a: int = x; let x = \"s\"; let b: str = x; } let c: int = x;";
    assert!(imi_core::run(src).is_ok());
}

#[test]
fn an_undeclared_variable_is_an_error_even_if_it_never_runs() {
    let err = imi_core::run("if false { let y = nope; }").unwrap_err();
    assert!(err.message.contains("Undeclared variable 'nope'"));
    let err = imi_core::run("let a = 1;\nlet y = nope;").unwrap_err();
    assert_eq!(err.location, Some((2, 9)));
    assert!(err.message.contains("Undeclared variable 'nope'"));
}

#[test]
fn undeclared_names_are_reported_before_anything_runs() {
    // this first statement would fail at runtime,
    // but the undeclared name below it gets caught before it because the resolver runs first
    let err = imi_core::run("let a = 1 / 0;\nnope = 2;").unwrap_err();
    assert_eq!(err.location.map(|(line, _)| line), Some(2));
    assert!(
        err.message
            .contains("Cannot assign to undeclared variable 'nope'")
    );
    let err = imi_core::run("let a = 1 / 0;\nfn f() { g(); }").unwrap_err();
    assert_eq!(err.location.map(|(line, _)| line), Some(2));
    assert!(err.message.contains("Call to undeclared function 'g'"));
}

#[test]
fn wrong_argument_counts_and_methods_are_reported_before_anything_runs() {
    for (src, msg) in [
        (
            "fn f(a: int) {} if false { f(1, 2); }",
            "'f' expects 1 argument, got 2.",
        ),
        (
            "fn g(a: int, b: int) {} if false { g(1); }",
            "'g' expects 2 arguments, got 1.",
        ),
        (
            "if false { let x = len(1, 2); }",
            "'len' expects 1 argument, got 2.",
        ),
        (
            "if false { let t = elapsed(1); }",
            "'elapsed' expects 0 arguments, got 1.",
        ),
        (
            "if false { exit(1, 2); }",
            "'exit' expects 0 or 1 arguments, got 2.",
        ),
        (
            "var a: array[int] = []; if false { a.frobnicate(); }",
            "Unknown method 'frobnicate'.",
        ),
        (
            "var a: array[int] = []; if false { a.push(1, 2); }",
            "'push' expects exactly 1 argument, got 2.",
        ),
        (
            "var a: array[int] = []; if false { let x = a.pop(1); }",
            "'pop' expects 0 arguments, got 1.",
        ),
    ] {
        let err = imi_core::run(src).unwrap_err();
        assert!(err.message.contains(msg), "{}", err.message);
    }
    // argument TYPES still depend on values, so a wrong type in code that never runs is sort of "fine"
    assert!(
        imi_core::run("fn f(a: int) {} if false { f(\"I am so tired, I need to take a break\"); }")
            .is_ok()
    );
}

#[test]
fn a_variable_past_its_block_is_undeclared() {
    let err = imi_core::run("if true {\n let x = 1;\n}\nlet y = x;").unwrap_err();
    assert_eq!(err.location, Some((4, 9)));
    assert!(err.message.contains("Undeclared variable 'x'"));
    assert!(err.suggestion.unwrap().contains("declared on line 2"));
}

#[test]
fn an_unassigned_variable_is_still_only_an_error_if_it_runs() {
    assert!(imi_core::run("let a: int;\nif false { let b = a; }").is_ok());
    let err = imi_core::run("let a: int;\nlet b = a;").unwrap_err();
    assert!(err.message.contains("used before being assigned"));
}

#[test]
fn a_loop_body_starts_fresh_every_iteration() {
    // the second iteration must not see the value assigned during the first one
    let src = "var i = 0; while i < 2 { let a: int; if i == 0 { a = 7; } let b = a; i += 1;}";
    let err = imi_core::run(src).unwrap_err();
    //                          hehe, 67
    assert_eq!(err.location, Some((1, 67)));
    assert!(err.message.contains("used before being assigned"));
}

#[test]
fn functions_cannot_see_top_level_variables() {
    let err = imi_core::run("let x = 10;\nfn f() -> int { return x; }\nlet y = f();").unwrap_err();
    assert_eq!(err.location.map(|(line, _)| line), Some(2));
    assert!(err.message.contains("Undeclared variable 'x'"));
    assert!(err.suggestion.unwrap().contains("as a parameter"));
}

// arrays support == and != (element by element), but no ordering
#[test]
fn arrays_compare_element_by_element() {
    let src = "
        let a: bool = [1, 2] == [1, 2];
        let b: bool = [1, 2] != [1, 3];
        let c: bool = [[1], [2]] == [[1.0], [2.0]];
        let d: bool = [] == [1];
        if not (a and b and c and not d)
        { let failed: int = \"check failed\"; }";
    assert!(imi_core::run(src).is_ok());
}

#[test]
fn arrays_have_no_ordering_and_need_comparable_elements() {
    for (src, msg) in [
        ("let r = [1] < [2];", "Arrays have no ordering"),
        (
            "let r = [1] == [\"a\"];",
            "Cannot compare array[int] and array[str].",
        ),
        ("let r = [1] == 1;", "Cannot compare array and int."),
    ] {
        let err = imi_core::run(src).unwrap_err();
        assert!(err.message.contains(msg), "{}", err.message);
    }
}

// a placeholder/argument count mismatch is a static error since both counts are right there in the source
#[test]
fn a_placeholder_count_mismatch_is_caught_before_running() {
    for src in [
        "if false { println(\"{} {}\", 1); }",
        "if false { let s = format(\"{}\", 1, 2); }",
    ] {
        let err = imi_core::run(src).unwrap_err();
        assert!(err.message.contains("placeholder"), "{}", err.message);
    }
}

// typeof() needs to know the element type, which an untyped empty literal doesn't have yet
#[test]
fn type_of_an_untyped_empty_literal_is_an_error() {
    for src in ["let t = typeof([]);", "let t = typeof([[], []]);"] {
        let err = imi_core::run(src).unwrap_err();
        assert!(
            err.message.contains("Cannot determine the element type"),
            "{}",
            err.message
        );
    }
    assert!(imi_core::run("let t: str = typeof([[1], []]);").is_ok());
}

#[test]
fn type_of_a_void_value_is_an_error() {
    let err = imi_core::run("fn g() {}\nlet t = typeof(g());").unwrap_err();
    assert_eq!(err.location.map(|(line, _)| line), Some(2));
    assert!(
        err.message.contains("Cannot get the type of a void value."),
        "{}",
        err.message
    );
}

// methods work on temporaries too. the method's result is what you get, the changed copy is dropped
#[test]
fn methods_work_on_temporaries() {
    let src = "
        fn f() -> array[int] { return [4, 5]; }
        let a = [1, 2, 3].pop();
        let b = f().remove(0);
        let c = [[7, 8]][0].pop();
        [].push(\"x\");
        if a != 3 or b != 4 or c != 8
        { let failed: int = \"check failed\"; }";
    assert!(imi_core::run(src).is_ok());
    for (src, msg) in [
        ("[1].push(\"a\");", "Cannot push str to an array of int."),
        ("let s = \"ab\".pop();", "Strings have no methods."),
        (
            "let x = [1, 2][0].pop();",
            "Cannot call an array method on a value of type int.",
        ),
    ] {
        let err = imi_core::run(src).unwrap_err();
        assert!(err.message.contains(msg), "{}", err.message);
    }
}

// an unterminated block comment is a lexical error, not the rest of the file being commented out
#[test]
fn an_unterminated_block_comment_is_an_error() {
    let err = imi_core::run("println(\"before\");\n/* never closed").unwrap_err();
    assert!(
        err.message.contains("Unterminated block comment."),
        "{}",
        err.message
    );
    assert_eq!(err.location, Some((2, 1)));
}

// deep nesting works up to a limit, and past it is an error instead of a native rust crash.
// (these used to need their own big-stack thread, but run() spawns its own now)
fn nested(open: &str, inner: &str, close: &str, levels: usize) -> String {
    format!("{}{}{}", open.repeat(levels), inner, close.repeat(levels))
}

#[test]
fn a_thousand_levels_of_nesting_work() {
    let programs = [
        format!("let x = {};", nested("(", "1", ")", 1000)),
        format!("let x = {};", nested("[", "1", "]", 1000)),
        nested("{", "let x = 1;", "}", 1000),
        format!(
            "fn id(x: int) -> int {{ return x; }}\nlet x = {};",
            nested("id(", "1", ")", 1000)
        ),
        format!("let x = {}1;", "1 + ".repeat(1000)),
        format!("var a: {} = [];", nested("array[", "int", "]", 1000)),
    ];
    for src in programs {
        if let Err(e) = imi_core::run(&src) {
            panic!("{}", e.message);
        }
    }
}

#[test]
fn valid_code_right_under_the_nesting_limit_still_runs() {
    // nested arrays and calls are the heaviest shapes for the parser to processs (~25KB of stack per level in a
    // debug build), so these are the first to break if anything makes the parser's frames bigger.
    // 9998 levels is valid code (barely scratching the limit), so it has to run, not crash and not hit "nested too deeply" early
    let programs = [
        format!("let x = {};", nested("[", "1", "]", 9998)),
        format!(
            "fn id(x: int) -> int {{ return x; }}\nlet x = {};",
            nested("id(", "1", ")", 9998)
        ),
    ];
    for src in programs {
        if let Err(e) = imi_core::run(&src) {
            panic!("{}", e.message);
        }
    }
}

#[test]
fn absurd_nesting_is_an_error() {
    let programs = [
        format!("let x = {};", nested("(", "1", ")", 200_000)),
        format!("let x = {};", nested("[", "1", "]", 200_000)),
        nested("{", "let x = 1;", "}", 200_000),
        format!("let x = {}1;", "1 + ".repeat(200_000)),
        format!("let x = {}true;", "not ".repeat(200_000)),
        format!("let x = {}1;", "1 ^ ".repeat(200_000)),
    ];
    for src in programs {
        let err = imi_core::run(&src).unwrap_err();
        assert!(err.message.contains("nested too deeply"), "{}", err.message);
    }
}

#[test]
fn deep_bodies_in_deep_recursion_run_out_of_stack_with_an_error() {
    // 12000 calls is under the recursion limit, but not with a body this deep
    let src = format!(
        "fn f(n: int) -> int {{ if n == 0 {{ return 0; }} return {}; }} let x = f(12000);",
        nested("0 + (", "f(n - 1)", ")", 1000)
    );
    let err = imi_core::run(&src).unwrap_err();
    assert!(err.message.contains("ran out of stack"), "{}", err.message);
}

// floats are always finite, anything that would be infinity or NaN is an error instead
#[test]
fn non_finite_float_results_are_errors() {
    for src in [
        "let x = 10.0 ^ 400;",
        "let x = (0.0 - 8.0) ^ 0.5;",
        "let big = 10.0 ^ 308; let x = big * 10.0;",
        "var x = 10.0 ^ 300; x *= x;",
    ] {
        let err = imi_core::run(src).unwrap_err();
        assert!(
            err.message.contains("is not a finite number"),
            "{}",
            err.message
        );
    }
    let huge = format!("let x = 1{}.0;", "0".repeat(400));
    let err = imi_core::run(&huge).unwrap_err();
    assert!(
        err.message.contains("Float literal is too large"),
        "{}",
        err.message
    );
}

// a huge int exponent only has an answer for bases 0, 1 and -1. everything else overflows
#[test]
fn huge_int_exponents() {
    let src = "
        if 1 ^ 4294967296 != 1
        or 0 ^ 4294967296 != 0
        or (0 - 1) ^ 4294967296 != 1
        or (0 - 1) ^ 4294967297 != 0 - 1
        { let failed: int = \"check failed\"; }";
    assert!(imi_core::run(src).is_ok());
    let err = imi_core::run("let x = 2 ^ 4294967296;").unwrap_err();
    assert!(err.message.contains("Integer overflow"), "{}", err.message);
}

// parse accepts exactly imi's own literal syntax (plus a leading '-'), and true/false
#[test]
fn parse_only_accepts_imi_literal_syntax() {
    let huge = format!("1{}.0", "0".repeat(400));
    let cases = [
        ("42", "int"),
        ("-7", "int"),
        ("3.5", "float"),
        ("-0.5", "float"),
        ("true", "bool"),
        ("false", "bool"),
        ("+5", "str"),
        (".5", "str"),
        ("5.", "str"),
        ("1.5e4", "str"),
        ("1e4", "str"),
        (" 5", "str"),
        ("inf", "str"),
        ("nan", "str"),
        ("", "str"),
        ("-", "str"),
        ("1.2.3", "str"),
        ("99999999999999999999", "str"),
        (huge.as_str(), "str"),
    ];
    for (input, ty) in cases {
        let src = format!(
            "if typeof(parse(\"{}\")) != \"{}\" {{ let failed: int = \"check failed\"; }}",
            input, ty
        );
        assert!(
            imi_core::run(&src).is_ok(),
            "parse({:?}) should be {}",
            input,
            ty
        );
    }
}

// errors about a returned value point at the `return`, not at the call
#[test]
fn return_errors_point_at_the_return() {
    let err = imi_core::run("fn f() -> int {\n return \"x\";\n}\nlet x = f();").unwrap_err();
    assert_eq!(err.location.map(|(line, _)| line), Some(2));
    assert!(
        err.message.contains("return type mismatch"),
        "{}",
        err.message
    );
    assert!(err.suggestion.unwrap().contains("called on line 4"));
    // falling off the end has no `return` to point at, so it points at the function's name
    let err = imi_core::run("fn f() -> int { let a = 1; } let x = f();").unwrap_err();
    assert_eq!(err.location, Some((1, 4)));
    assert!(err.message.contains("missing return"), "{}", err.message);
}

// whether a `return` has a value is visible in the source, so a mismatch is caught before running
#[test]
fn return_shape_mismatches_are_reported_before_anything_runs() {
    let err = imi_core::run("fn f() -> int {\n if false { return; }\n return 1;\n}").unwrap_err();
    assert_eq!(err.location.map(|(line, _)| line), Some(2));
    assert!(
        err.message
            .contains("declared a return type but returned no value"),
        "{}",
        err.message
    );
    let err = imi_core::run("fn g() {\n    return 5;\n}").unwrap_err();
    assert_eq!(err.location.map(|(line, _)| line), Some(2));
    assert!(
        err.message
            .contains("returned a value but has no declared return type"),
        "{}",
        err.message
    );
}

// a byte order mark at the very start of a file is ignored, shebang or not
#[test]
fn a_leading_byte_order_mark_is_ignored() {
    // I love it when windows just randomly decides to mark its files with BOMs
    assert!(imi_core::run("\u{feff}let x = 1;").is_ok());
    assert!(imi_core::run("\u{feff}#!/usr/bin/env imi\nlet x = 1;").is_ok());
}

// a line break inside a string is "\n" even in a file saved with CRLF (thank you, windows) line endings
#[test]
fn crlf_line_breaks_inside_strings_become_newlines() {
    let src = "let s = \"a\r\nb\";\r\nif len(s) != 3 or s != \"a\\nb\" { let failed: int = \"check failed\"; }\r\n";
    assert!(imi_core::run(src).is_ok());
    // an explicit \r escape is still kept
    assert!(
        imi_core::run("let s = \"a\\r\\nb\"; if len(s) != 4 { let failed: int = \"x\"; }").is_ok()
    );
}

// and/or short-circuit, and a skipped operand is never type-checked
#[test]
fn skipped_operands_are_never_checked() {
    assert!(imi_core::run("let a: bool = true or 5; let b: bool = false and 5;").is_ok());
    let err = imi_core::run("let c = false or 5;").unwrap_err();
    assert!(
        err.message.contains("'or' requires bool"),
        "{}",
        err.message
    );
}

// a lone `;` is an empty statement, anywhere a statement can go
#[test]
fn empty_statements_are_allowed() {
    assert!(imi_core::run(";; let x = 1;;; if true { ; }; fn f() { ; }; f(); {;}").is_ok());
    // they don't throw off line numbers either
    let err = imi_core::run(";\n;;;\n;;let y = 1 / 0;").unwrap_err();
    assert_eq!(err.location.map(|(line, _)| line), Some(3));
}

// a `not` where an operand is expected starts that operand, the same way `-` does in `2 ^ -1`
#[test]
fn not_after_an_operator_starts_the_operand() {
    // `a == not b and c` parses as `(a == (not b)) and c`, so this is true == true
    let src = "if not (true == not false) or (false == not false and false) \
               { let failed: int = \"check failed\"; }";
    assert!(imi_core::run(src).is_ok());
    // it's an operand like any other, so a wrong type is still only a runtime error
    assert!(imi_core::run("if false { let x = 1 + not true; }").is_ok());
    let err = imi_core::run("let x = -not true;").unwrap_err();
    assert!(err.message.contains("Cannot negate"), "{}", err.message);
}

// `1.` isn't a float, and the error says so instead of asking for a method name
#[test]
fn an_unfinished_float_literal_says_so() {
    let err = imi_core::run("let x = 1.;").unwrap_err();
    assert_eq!(err.location, Some((1, 9)));
    assert!(
        err.message.contains("'1.' is not a valid float literal"),
        "{}",
        err.message
    );
    // but a dot after anything that isn't an int literal is still a method call missing its name
    // (which means that I might bring new methods for other types like `str`)
    let err = imi_core::run("let x = 1; x.;").unwrap_err();
    assert!(
        err.message.contains("Expected identifier"),
        "{}",
        err.message
    );
}

// a str and a number can't be compared, not even for equality. it's a runtime error like any other type mismatch
#[test]
fn a_str_and_a_number_cannot_be_compared() {
    for src in ["let b = \"5\" == 5;", "let b = 5.0 != \"x\";"] {
        let err = imi_core::run(src).unwrap_err();
        assert!(err.message.contains("Cannot compare"), "{}", err.message);
    }
    let err = imi_core::run("let b = \"5\" < 5;").unwrap_err();
    assert!(
        err.message.contains("Cannot order a string and a number"),
        "{}",
        err.message
    );
    // it depends on values, so code that never runs is fine
    assert!(imi_core::run("if false { let b = \"5\" == 5; }").is_ok());
}

// -0.0 prints as plain 0, on its own and inside arrays
#[test]
fn negative_zero_prints_as_zero() {
    let src = "
        let z = 0.0 * -1.0;
        if format(\"{} {}\", z, [z, 1.5]) != \"0 [0, 1.5]\"
        { let failed: int = \"check failed\"; }";
    assert!(imi_core::run(src).is_ok());
}

// round, floor, ceiling and truncate are reserved for future built-ins, so no user function can take them
#[test]
fn future_built_in_names_are_reserved() {
    for name in ["round", "floor", "ceiling", "truncate"] {
        let src = format!("fn {}(x: float) -> int {{ return 0; }}", name);
        let err = imi_core::run(&src).unwrap_err();
        assert!(err.message.contains("reserved"), "{}", err.message);
    }
    // variables live in their own namespace, so those names are still fine there
    assert!(imi_core::run("let round = 1; let floor = 2.5;").is_ok());
}

// `s = s + x` behaves exactly like before, it just appends in place now, like `s += x`
#[test]
fn self_append_keeps_the_same_behavior() {
    let src = "var s = \"ab\"; s = s + \"c\"; s = s + s; var n = 1; n = n + 2; \
               var f: float = 1; f = f + 1; \
               if s != \"abcabc\" or n != 3 or f != 2.0 or typeof(f) != \"float\" \
               { let failed: int = \"check failed\"; }";
    assert!(imi_core::run(src).is_ok());
    // a copy taken before still has the old value (value semantics)
    let src = "var s = \"a\"; let t = s; s = s + \"b\"; if t != \"a\" or s != \"ab\" { let failed: int = \"x\"; }";
    assert!(imi_core::run(src).is_ok());
    // an unassigned variable is reported before the right side runs, same as reading it first
    let err = imi_core::run("var s: str; s = s + format(\"{}\", 1 / 0);").unwrap_err();
    assert!(
        err.message.contains("used before being assigned"),
        "{}",
        err.message
    );
    // type errors and `let` still behave the same
    let err = imi_core::run("var n = 1; n = n + \"x\";").unwrap_err();
    assert!(
        err.message.contains("Cannot add int and str"),
        "{}",
        err.message
    );
    let err = imi_core::run("let s = \"a\"; s = s + \"b\";").unwrap_err();
    assert!(
        err.message.contains("declared with 'let'"),
        "{}",
        err.message
    );
}

#[test]
fn out_of_bounds_messages_count_correctly() {
    let err = imi_core::run("let a = [1]; let b = a[5];").unwrap_err();
    assert!(
        err.message.contains("array has 1 element)"),
        "{}",
        err.message
    );
    let err = imi_core::run("let a = [1, 2]; let b = a[5];").unwrap_err();
    assert!(
        err.message.contains("array has 2 elements)"),
        "{}",
        err.message
    );
    let err = imi_core::run("let s = \"x\"; let c = s[3];").unwrap_err();
    assert!(
        err.message.contains("str has 1 character)"),
        "{}",
        err.message
    );
}

#[test]
fn an_error_without_a_location_says_so() {
    let err = imi_core::LangError::without_location("nope");
    assert_eq!(err.to_string(), "error: nope");
}

#[test]
fn mutating_an_unassigned_var_is_used_before_assigned() {
    for src in [
        "var a: array[int];\na.push(1);",
        "var a: array[int];\na[0] = 1;",
        "var s: str;\ns[0] = \"x\";",
    ] {
        let err = imi_core::run(src).unwrap_err();
        assert_eq!(err.location, Some((2, 1)), "{src}");
        assert!(
            err.message.contains("used before being assigned"),
            "{src}: {}",
            err.message
        );
    }
    let err = imi_core::run("let a: array[int];\na.push(1);").unwrap_err();
    assert!(err.message.contains("Cannot mutate 'a'"), "{}", err.message);
}

#[test]
fn an_index_chain_is_checked_as_it_goes() {
    // j() divides by zero on purpose. if THAT'S the error we get, j() ran when it shouldn't have
    let j = "fn j() -> int { return 1 / 0; }\n";
    for src in [
        "var m = [[1]];\nm[5][j()] = 1;",
        "var m = [[1]];\nm[5].push(j());",
    ] {
        let err = imi_core::run(&format!("{j}{src}")).unwrap_err();
        assert!(
            err.message.contains("Index 5 out of bounds"),
            "{}",
            err.message
        );
        assert_eq!(err.location, Some((3, 3)), "{src}");
    }
}

#[test]
fn an_index_that_is_gone_mid_chain_is_an_error_not_a_crash() {
    // the middle index pops `m`, so the first index (1) is already gone by the time we write.
    // this would crash if the bounds check trusted the old indices instead of double checking them
    // (gotta be paranoid. don't trust your predecessors)
    let src = "
        var m = [[[1]], [[2]]];
        m[1][m.pop()[0][0] - 2][0] = 5;";
    let err = imi_core::run(src).unwrap_err();
    assert!(
        err.message.contains("Index 1 out of bounds"),
        "{}",
        err.message
    );
}

#[test]
fn static_errors_are_reported_in_source_order() {
    for (src, msg) in [
        ("nope = other;", "undeclared variable 'nope'"),
        ("var a = [1];\na.foo(nope);", "Unknown method 'foo'"),
        (
            "fn f(a: int) {}\nf(1, nope);",
            "'f' expects 1 argument, got 2",
        ),
        ("let x = len(1, nope);", "'len' expects 1 argument, got 2"),
        (
            "fn g() {\nreturn nope;\n}",
            "returned a value but has no declared return type",
        ),
    ] {
        let err = imi_core::run(src).unwrap_err();
        assert!(err.message.contains(msg), "{src}: {}", err.message);
    }
}

// error messages that used to say the wrong thing (or way too much)

#[test]
fn a_non_template_first_argument_says_what_it_is() {
    for (src, what) in [
        ("println(5);", "not an int."),
        ("let s = \"{}\";\nprintln(s);", "not a variable."),
        (
            "fn f() -> str { return \"x\"; }\nprint(f());",
            "not a function call.",
        ),
        ("let x = format(\"a\" + \"b\");", "not an expression."),
    ] {
        let err = imi_core::run(src).unwrap_err();
        assert!(err.message.contains(what), "{src}: {}", err.message);
        assert!(
            err.suggestion
                .as_deref()
                .is_some_and(|s| s.contains("(\"{}\", value)")),
            "{src}: {:?}",
            err.suggestion
        );
    }
}

#[test]
fn displaying_void_is_a_proper_sentence() {
    let err = imi_core::run("fn g() {}\nprintln(\"{}\", g());").unwrap_err();
    assert!(
        err.message.contains("void value. This call"),
        "{}",
        err.message
    );
}

#[test]
fn a_failed_fwrite_does_not_dump_the_contents() {
    let src = "fwrite(\"/no-such-imi-dir/out.txt\", \"secret contents\", \"o\");";
    let err = imi_core::run(src).unwrap_err();
    assert!(
        err.message.contains("/no-such-imi-dir/out.txt"),
        "{}",
        err.message
    );
    assert!(!err.message.contains("secret contents"), "{}", err.message);
}
