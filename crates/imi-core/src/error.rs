// I'm implementing this module now to replace all system panics with proper error propagation
// Hopefully this will get rid of the ugly backtrace messages

use std::fmt;

/// this struct carries some useful data like the line and column in which the error occurred and includes an error message with an optional suggestion if necessary
#[derive(Debug, Clone, PartialEq)]
pub struct LangError {
    /// where the error happened, as (line, column). both are 1-based, so they match what editors show.
    /// None when the error didn't happen anywhere in the source (like the interpreter thread failing to start)
    pub location: Option<(usize, usize)>,
    pub message: String,
    // a `Box<str>` instead of a `String`: a suggestion never grows after it's set, so the spare capacity a
    // String carries around is useless here. dropping it keeps LangError at 64 bytes, and that matters more
    // than you'd think, every parser function returns these, and at 10,000 levels of nesting a debug build
    // was ~9MB away from overflowing the stack. 8 extra bytes per error were enough to push it over
    /// an optional hint on how to fix the error, printed after it as "help: ..."
    pub suggestion: Option<Box<str>>,
}

impl LangError {
    pub fn new(line: usize, col: usize, message: impl Into<String>) -> Self {
        Self {
            location: Some((line, col)),
            message: message.into(),
            suggestion: None,
        }
    }

    /// for the rare error that isn't tied to any spot in the source, so it gets no line or column at all
    pub fn without_location(message: impl Into<String>) -> Self {
        Self {
            location: None,
            message: message.into(),
            suggestion: None,
        }
    }

    /// this method is optional but provides a very comfortable api.
    /// such as `error("blah blah blah").with_suggestion("blah blah")`
    pub fn with_suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.suggestion = Some(suggestion.into().into_boxed_str());
        self
    }
}

// rework: no ansi escape codes in here anymore.
/// the library has no idea whether its output ends up in a terminal, a file or a pipe,
/// so the responsibility for coloring (and the source line + caret) carries over to report.rs, which does know
impl fmt::Display for LangError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // an error with no location (it happened before any code ran)
        // gets printed without a fake "at line x, column y"
        match self.location {
            None => write!(f, "error: {}", self.message)?,
            Some((line, col)) => write!(
                f,
                "error at line {}, column {}: {}",
                line, col, self.message
            )?,
        }
        if let Some(s) = &self.suggestion {
            write!(f, "\n\thelp: {}", s)?;
        }
        Ok(())
    }
}

// so LangError composes with Box<dyn Error> and friends
impl std::error::Error for LangError {}
