use super::Parser;
use crate::{
    ast::{BinaryOp, Builtin, Callee, Expr, ExprNode, FnRef, Literal, MethodRef, UnaryOp, VarRef},
    error::LangError,
    evaluator::ImiStr,
    token::{Spanned, Token},
};
use std::rc::Rc;

impl Parser {
    // I made sure they were declared in the right order, I suppose
    /// simply parses an expression, lol
    /// on a serious note, `.parse_or()` triggers a chain of recursive method calls
    ///
    /// for the record, this is the full precedence tower, loosest to tightest:
    /// or -> and -> not -> comparison -> additive -> multiplicative -> unary -> power -> postfix -> primary
    ///
    /// two non-obvious decisions are baked into this order:
    /// - `not` binds looser than comparison, so `not x == y` is `not (x == y)` (python-style)
    /// - unary minus binds tighter than `*` but looser than `^`, so `-2^2` is `-(2^2)` (math-style)
    ///
    /// every function in the tower leaves the height of the tree it returns in `self.height`
    pub(super) fn parse_expression(&mut self) -> Result<ExprNode, LangError> {
        self.nested(Self::parse_or)
    }

    /// every binary level below follows the same ritual: the new node inherits the
    /// LEFT operand's span, so an error on a big expression points at where it starts
    fn parse_or(&mut self) -> Result<ExprNode, LangError> {
        let mut left = self.parse_and()?;
        while self.check(&Token::Or) {
            let line = left.line;
            let col = left.col;
            let left_height = self.height;
            self.advance();
            let right = self.parse_and()?;
            self.set_height(1 + left_height.max(self.height))?;
            left = Spanned {
                node: Expr::Binary {
                    left: Box::new(left),
                    op: BinaryOp::Or,
                    right: Box::new(right),
                },
                line,
                col,
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<ExprNode, LangError> {
        let mut left = self.parse_not()?;
        while self.check(&Token::And) {
            let line = left.line;
            let col = left.col;
            let left_height = self.height;
            self.advance();
            let right = self.parse_not()?;
            self.set_height(1 + left_height.max(self.height))?;
            left = Spanned {
                node: Expr::Binary {
                    left: Box::new(left),
                    op: BinaryOp::And,
                    right: Box::new(right),
                },
                line,
                col,
            };
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<ExprNode, LangError> {
        if self.check(&Token::Not) {
            let line = self.current_line();
            let col = self.current_col();
            self.advance();
            let operand = self.nested(Self::parse_not)?;
            self.set_height(1 + self.height)?;
            return Ok(Spanned {
                node: Expr::Unary(UnaryOp::Not, Box::new(operand)),
                line,
                col,
            });
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<ExprNode, LangError> {
        let mut left = self.parse_additive()?;
        if let Some(op) = self.match_comparison_op() {
            let left_height = self.height;
            let right = self.parse_additive()?;
            self.set_height(1 + left_height.max(self.height))?;
            if self.peek_is_comparison_op() {
                return Err(self
                    .current_span()
                    .error("Comparison operators cannot be chained.")
                    .with_suggestion("Use 'and'/'or' instead."));
            }
            let line = left.line;
            let col = left.col;
            left = Spanned {
                node: Expr::Binary {
                    left: Box::new(left),
                    op,
                    right: Box::new(right),
                },
                line,
                col,
            };
        }
        Ok(left)
    }

    fn match_comparison_op(&mut self) -> Option<BinaryOp> {
        let op = match self.peek_token() {
            Token::EqEq => BinaryOp::Eq,
            Token::BangEq => BinaryOp::NotEq,
            Token::Lt => BinaryOp::Lt,
            Token::Gt => BinaryOp::Gt,
            Token::LtEq => BinaryOp::LtEq,
            Token::GtEq => BinaryOp::GtEq,
            _ => return None,
        };
        self.advance();
        Some(op)
    }

    fn peek_is_comparison_op(&self) -> bool {
        matches!(
            self.peek_token(),
            Token::EqEq | Token::BangEq | Token::Lt | Token::Gt | Token::LtEq | Token::GtEq
        )
    }

    fn parse_additive(&mut self) -> Result<ExprNode, LangError> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let op = match self.peek_token() {
                Token::Plus => BinaryOp::Add,
                Token::Minus => BinaryOp::Sub,
                _ => break,
            };
            let left_height = self.height;
            self.advance();
            let right = self.parse_multiplicative()?;
            self.set_height(1 + left_height.max(self.height))?;
            let line = left.line;
            let col = left.col;
            left = Spanned {
                node: Expr::Binary {
                    left: Box::new(left),
                    op,
                    right: Box::new(right),
                },
                line,
                col,
            };
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> Result<ExprNode, LangError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek_token() {
                Token::Star => BinaryOp::Mul,
                Token::Slash => BinaryOp::Div,
                Token::Percent => BinaryOp::Mod,
                _ => break,
            };
            let left_height = self.height;
            self.advance();
            let right = self.parse_unary()?;
            self.set_height(1 + left_height.max(self.height))?;
            let line = left.line;
            let col = left.col;
            left = Spanned {
                node: Expr::Binary {
                    left: Box::new(left),
                    op,
                    right: Box::new(right),
                },
                line,
                col,
            };
        }
        Ok(left)
    }

    // I'm starting to question if I should document these little methods...
    // now I am! ... a month later
    // none of these parsed before, so nothing that already worked changes here
    /// stacked minus signs (`--x`, `- -x`) are rejected on purpose.
    /// math convention writes that as `-(-x)`, so the parentheses are required.
    /// (`2 - -3` is still fine, that's a binary minus followed by a single unary one)
    /// `-2^2` is still `-(2^2)`, because the operand is parsed by parse_power
    ///
    /// new rule: a `not` that shows up where an operand is expected (`a == not b`, `2 ^ not x`, `-not x`)
    /// starts that operand, same as `-` does in `2 ^ -1` (also part of the new rule).
    /// precedence only decides how far it reaches, which is everything up to an `and`/`or`,
    /// so `a == not b and c` is `(a == (not b)) and c`.
    fn parse_unary(&mut self) -> Result<ExprNode, LangError> {
        if self.check(&Token::Not) {
            return self.parse_not();
        }
        if self.check(&Token::Minus) {
            let line = self.current_line();
            let col = self.current_col();
            self.advance();
            if self.check(&Token::Minus) {
                return Err(self
                    .current_span()
                    .error("Unary minus cannot be stacked.")
                    .with_suggestion("Use parentheses instead, like -(-x)."));
            }
            let operand = if self.check(&Token::Not) {
                self.parse_not()?
            } else {
                self.parse_power()?
            };
            self.set_height(1 + self.height)?;
            return Ok(Spanned {
                node: Expr::Unary(UnaryOp::Neg, Box::new(operand)),
                line,
                col,
            });
        }
        self.parse_power()
    }

    /// yeah... pretty self explanatory
    ///
    /// the exponent is parsed at unary level (which recurses back down through power),
    /// which is exactly what makes `^` right-associative: `2^3^2` == `2^(3^2)`
    fn parse_power(&mut self) -> Result<ExprNode, LangError> {
        let left = self.parse_postfix()?;
        if self.check(&Token::Caret) {
            let left_height = self.height;
            self.advance();
            // `2^2^2^...` recurses right here! without going through parse_expression
            let exponent = self.nested(Self::parse_unary)?;
            self.set_height(1 + left_height.max(self.height))?;
            let line = left.line;
            let col = left.col;
            return Ok(Spanned {
                node: Expr::Binary {
                    left: Box::new(left),
                    op: BinaryOp::Pow,
                    right: Box::new(exponent),
                },
                line,
                col,
            });
        }
        Ok(left)
    }

    /// parses postfixes after identifiers or literals such as `x.push(y)` or `arr[i]`,
    /// where `.push` or `[]` was the postfix in question
    fn parse_postfix(&mut self) -> Result<ExprNode, LangError> {
        let mut expr = self.parse_primary()?;
        loop {
            let line = expr.line;
            let col = expr.col;
            if self.check(&Token::LBracket) {
                let target_height = self.height;
                self.advance();
                let index = self.parse_expression()?;
                self.expect(&Token::RBracket, "Expected ']' after index expression.")?;
                self.set_height(1 + target_height.max(self.height))?;
                expr = Spanned {
                    node: Expr::Index(Box::new(expr), Box::new(index)),
                    line,
                    col,
                };
            } else if self.check(&Token::Dot) {
                // `1.` lexes as the int 1 followed by a method call's dot, which used to end in a convoluted
                // "Expected identifier" error. if an int literal's dot has no method name after it,
                // what the little silly user actually wrote is an unfinished float, so that's said instead
                if let Token::Int(n) = self.tokens[self.pos - 1].node
                    && !matches!(self.tokens[self.pos + 1].node, Token::Ident(_))
                {
                    let prev = &self.tokens[self.pos - 1];
                    return Err(LangError::new(
                        prev.line,
                        prev.col,
                        format!("'{}.' is not a valid float literal.", n),
                    )
                    .with_suggestion(format!(
                        "A float needs at least one digit after the decimal point, like '{}.0'.",
                        n
                    )));
                }
                self.advance();
                let target_height = self.height;
                let method = self.expect_ident()?;
                self.expect(&Token::LParen, "Expected '(' after method name.")?;
                let args = self.parse_expr_list(&Token::RParen)?;
                self.expect(&Token::RParen, "Expected ')' after method arguments.")?;
                self.set_height(1 + target_height.max(self.height))?;
                expr = Spanned {
                    node: Expr::MethodCall {
                        target: Box::new(expr),
                        method: MethodRef::new(method),
                        args,
                    },
                    line,
                    col,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    /// this method parses a single literal such as ints, floats, strings, identifiers, etc...
    fn parse_primary(&mut self) -> Result<ExprNode, LangError> {
        let line = self.current_line();
        let col = self.current_col();
        // a literal or a variable is a leaf. calls, arrays and parentheses overwrite this below
        self.height = 1;

        let expr = match self.peek_token().clone() {
            Token::Int(n) => {
                self.advance();
                Expr::Literal(Literal::Int(n))
            }
            Token::Float(f) => {
                self.advance();
                Expr::Literal(Literal::Float(f))
            }
            Token::Str(s) => {
                self.advance();
                Expr::Literal(Literal::Str(Rc::new(ImiStr::new(s))))
            }
            Token::True => {
                self.advance();
                Expr::Literal(Literal::Bool(true))
            }
            Token::False => {
                self.advance();
                Expr::Literal(Literal::Bool(false))
            }
            Token::Ident(name) => {
                self.advance();
                if self.check(&Token::LParen) {
                    self.advance();
                    let args = self.parse_expr_list(&Token::RParen)?;
                    self.expect(&Token::RParen, "Expected ')' after arguments.")?;
                    self.set_height(1 + self.height)?;

                    // if an identifier happens to be one of these functions
                    // it will ensure that the first parameter is a string literal at parse-time
                    // rather than runtime. I chose it this way so bad code is rejected before even running
                    // (the evaluator's formatting needs a template,
                    // and since imi can't statically type-check expressions (kinda does now),
                    // a literal is the only guarantee we get
                    let builtin = Builtin::from_name(&name);
                    if matches!(
                        builtin,
                        Some(Builtin::Print | Builtin::Println | Builtin::Format)
                    ) {
                        match args.first() {
                            // the template is a literal, so its braces can be validated right here,
                            // before the program runs (rust's println! does the same at compile time)
                            Some(a) => {
                                if let Expr::Literal(Literal::Str(template)) = &a.node {
                                    let placeholders = check_format_template(template.as_str())
                                        .map_err(|(msg, help)| {
                                            a.error(msg).with_suggestion(help)
                                        })?;
                                    // both counts are right there in the source, so a mismatch is
                                    // reported now, even if this call would never run
                                    let given = args.len() - 1;
                                    if placeholders != given {
                                        return Err(a.error(format!(
                                            "'{}' has {} placeholder{} but {} argument{}.",
                                            name,
                                            placeholders,
                                            if placeholders == 1 { "" } else { "s" },
                                            given,
                                            if given == 1 { "" } else { "s" },
                                        ))
                                        .with_suggestion(
                                            "Every '{}' needs exactly one argument after the template.".to_string(),
                                        ));
                                    }
                                } else {
                                    // the message says what was actually written there. it used to always say
                                    // "not a variable", even for `println(5)`, which is very much not a variable
                                    return Err(a
                                        .error(format!(
                                            "'{}' requires a string literal as its first argument, not {}.",
                                            name,
                                            describe_non_template(&a.node)
                                        ))
                                        .with_suggestion(format!(
                                            "Pass the value after a template instead, like {}(\"{{}}\", value).",
                                            name
                                        )));
                                }
                            }
                            None => {
                                return Err(LangError::new(
                                    line,
                                    col,
                                    format!(
                                        "'{}' expects a string literal as its first argument.",
                                        name
                                    ),
                                ));
                            }
                        }
                    }
                    // builtins are recognized right here.
                    // user functions are checked up later by the resolver,
                    // once every declaration in the source is known
                    // so we set them to `Unresolved` for now
                    let callee = builtin.map_or(Callee::Unresolved, Callee::Builtin);
                    Expr::Call(FnRef { name, callee }, args)
                } else {
                    Expr::Variable(VarRef::new(name))
                }
            }
            Token::LParen => {
                self.advance();
                let expr = self.parse_expression()?;
                self.expect(&Token::RParen, "Expected ')' after expression.")?;
                return Ok(expr);
            }
            Token::LBracket => {
                self.advance();
                let elements = self.parse_expr_list(&Token::RBracket)?;
                self.expect(&Token::RBracket, "Expected ']' after array literal.")?;
                self.set_height(1 + self.height)?;
                Expr::Literal(Literal::Array(elements))
            }

            other => {
                return Err(self
                    .current_span()
                    .error(format!("Expected an expression, found {}.", other)));
            }
        };

        Ok(Spanned {
            node: expr,
            line,
            col,
        })
    }

    /// a list of values is simply just a list of expressions,
    /// so we simply parse each individual expression within the list.
    /// we check if the next token is the provided terminator (for example parens or brackets), if not,
    /// we keep parsing expressions until we no longer find commas, and then return the vector of values
    fn parse_expr_list(&mut self, terminator: &Token) -> Result<Vec<ExprNode>, LangError> {
        let mut items: Vec<ExprNode> = Vec::new();
        // the list is as tall as its tallest item (and an empty list adds nothing)
        let mut height = 0;
        if !self.check(terminator) {
            items.push(self.parse_expression()?);
            height = self.height;
            while self.check(&Token::Comma) {
                self.advance();
                items.push(self.parse_expression()?);
                height = height.max(self.height);
            }
        }
        self.height = height;
        Ok(items)
    }
}

/// what the first argument of print/println/format is, when it isn't the string literal it should be.
/// only used to word the error, so `println(5)` says "not an int" instead of something misleading
fn describe_non_template(expr: &Expr) -> &'static str {
    match expr {
        Expr::Variable(_) => "a variable",
        Expr::Literal(Literal::Int(_)) => "an int",
        Expr::Literal(Literal::Float(_)) => "a float",
        Expr::Literal(Literal::Bool(_)) => "a bool",
        Expr::Literal(Literal::Array(_)) => "an array",
        Expr::Literal(Literal::Str(_)) => {
            unreachable!("a string literal IS a template, the caller never asks about those")
        }
        Expr::Call(..) => "a function call",
        Expr::MethodCall { .. } => "a method call",
        Expr::Index(..) => "an index expression",
        Expr::Unary(..) | Expr::Binary { .. } => "an expression",
    }
}

/// validates the braces of a print/println/format template, following imi's rules.
/// `{}` is a placeholder, `{{` and `}}` are literal braces, and ANY other brace is an error.
/// so `println("{x}");` is rejected instead of actually printing "{x}"
/// (imi has no inline variables in templates, values always go in as arguments).
///
/// on success it returns how many `{}` placeholders there are, so the caller can
/// match them against the arguments before the program runs
fn check_format_template(template: &str) -> Result<usize, (String, String)> {
    let mut chars = template.chars().peekable();
    let mut placeholders = 0;

    while let Some(c) = chars.next() {
        match c {
            '{' => match chars.peek() {
                // `{{` (escape) and `{}` (placeholder) are the only valid ways to open a brace
                Some('{') => {
                    chars.next();
                }
                Some('}') => {
                    chars.next();
                    placeholders += 1;
                }
                _ => {
                    // collect whatever is between the braces, just to show it in the error
                    let mut inner = String::new();
                    loop {
                        match chars.next() {
                            Some('}') => {
                                return Err((
                                    format!(
                                        "Invalid format string: '{{{}}}' is not a placeholder.",
                                        inner
                                    ),
                                    "Only '{}' is a placeholder. Pass values as arguments, like println(\"{}\", x).".to_string(),
                                ));
                            }
                            Some(ch) => inner.push(ch),
                            None => {
                                return Err((
                                    "Invalid format string: unmatched '{'.".to_string(),
                                    "Use '{{' to print a literal '{'.".to_string(),
                                ));
                            }
                        }
                    }
                }
            },
            '}' => {
                if chars.peek() == Some(&'}') {
                    chars.next();
                } else {
                    return Err((
                        "Invalid format string: unmatched '}'.".to_string(),
                        "Use '}}' to print a literal '}'.".to_string(),
                    ));
                }
            }
            _ => {}
        }
    }
    Ok(placeholders)
}

#[cfg(test)]
mod tests {
    use super::check_format_template;

    #[test]
    fn valid_templates() {
        for t in ["", "{}", "{{}}", "a {} b {}", "{{x}}"] {
            assert!(check_format_template(t).is_ok(), "{t:?} should be valid");
        }
    }

    #[test]
    fn placeholder_count() {
        for (t, n) in [
            ("", 0),
            ("{}", 1),
            ("{{}}", 0),
            ("a {} b {}", 2),
            ("{{{}}}", 1),
        ] {
            assert_eq!(check_format_template(t), Ok(n), "{t:?}");
        }
    }

    #[test]
    fn invalid_templates() {
        for t in ["{x}", "{", "}", "{ }", "a } b"] {
            assert!(check_format_template(t).is_err(), "{t:?} should be invalid");
        }
    }
}
