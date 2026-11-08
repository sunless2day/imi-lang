use super::types::type_name;
use crate::ast::Type;
use std::{cell::Cell, fmt, rc::Rc};

/// every value the language can produce at runtime.
/// Void and Uninitialized look similar but are NOT the same thing:
/// - Void: the result of a function that returns nothing. it needs to exist so every call
///   has a value, but it's not meant to be stored or displayed
/// - Uninitialized: a declared-but-not-yet-assigned variable (`let x: int;`),
///   which is what lets us declare an immutable variable and later initialize it
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
    Str(Rc<ImiStr>),
    Bool(bool),
    Array(Rc<ImiArray>),
    Void,
    Uninitialized,
}

impl Value {
    /// shorthand for building a str value out of anything string-like
    pub fn str(text: impl Into<String>) -> Self {
        Self::Str(Rc::new(ImiStr::new(text.into())))
    }
}

// the old code did that by collecting the WHOLE string into a Vec<char> on every `s[i]`/`strslice` call,
// which turned a simple loop over a string into O(n²).
// the cursor came later: before it, a loop over a NON-ASCII string was still O(n²)
// (80k characters took 6.5s, horrible. now it's 0.02s)
/// an imi string: the text itself plus its length in characters (unicode scalar values).
///
/// imi indexes strings by character (not bytes like rust or other langs may do),
/// but a rust String is UTF-8, where one character takes anywhere from 1 to 4 bytes.
/// so finding "character i" means walking the string until you get there.
///
/// caching the character count fixes most of that. `len(s)` is O(1) instead of a walk over the whole string.
/// and if the character count equals the byte count, every character is exactly one byte (pure ASCII),
/// so character i lives at byte i and indexing/slicing are O(1)
///
/// non-ASCII strings still have to walk (they never allocate tho), but not from the start every time.
/// `cursor` remembers the last (character index, byte offset) pair we looked up, and every lookup
/// walks from whichever known spot is closest: the start, the cursor, or the end.
/// so a loop doing `s[i]`, `s[i + 1]`, ... only steps one character per lookup
/// (the whole loop is O(n) instead of O(n²))
#[derive(Clone)]
pub struct ImiStr {
    text: String,
    chars: usize,
    cursor: Cell<(usize, usize)>,
}

// two strings are equal when their text is. the cursor is just a hint for lookups, so it doesn't count
impl PartialEq for ImiStr {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl ImiStr {
    pub fn new(text: String) -> Self {
        let chars = text.chars().count();
        Self::from_parts(text, chars)
    }

    /// same as new(), for when we already know the character count (no point counting it twice)
    fn from_parts(text: String, chars: usize) -> Self {
        Self {
            text,
            chars,
            cursor: Cell::new((0, 0)),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// what imi's `len()` returns
    pub fn char_len(&self) -> usize {
        self.chars
    }

    fn is_ascii(&self) -> bool {
        self.chars == self.text.len()
    }

    /// the byte where character `i` starts. `i == char_len()` gives the end of the string
    /// (substring relies on this, e.g. `strslice(s, len(s), len(s))`)
    fn byte_offset(&self, i: usize) -> usize {
        if self.is_ascii() {
            return i;
        }
        if i >= self.chars {
            return self.text.len();
        }
        let (cursor_ci, cursor_bo) = self.cursor.get();
        let byte = if i >= cursor_ci {
            // forward from the cursor, unless the end is closer
            if i - cursor_ci <= self.chars - i {
                walk_forward(&self.text, cursor_bo, i - cursor_ci)
            } else {
                walk_backward(&self.text, self.text.len(), self.chars - i)
            }
        } else if cursor_ci - i <= i {
            // backward from the cursor, unless the start is closer
            walk_backward(&self.text, cursor_bo, cursor_ci - i)
        } else {
            walk_forward(&self.text, 0, i)
        };
        self.cursor.set((i, byte));
        byte
    }

    /// the single character at index `i`, as a one-character string.
    /// None when `i` is out of bounds
    pub fn char_at(&self, i: usize) -> Option<Self> {
        if i >= self.chars {
            return None;
        }
        let start = self.byte_offset(i);
        let c = self.text[start..].chars().next()?;
        Some(Self::from_parts(c.to_string(), 1))
    }

    /// characters `start..end` as a new string. the caller has already checked
    /// that `start <= end <= char_len()`
    pub fn substring(&self, start: usize, end: usize) -> Self {
        let byte_start = self.byte_offset(start);
        // the end is found by walking on from `start` instead of from the beginning again
        let rest = &self.text[byte_start..];
        let byte_end = if self.is_ascii() {
            end - start
        } else {
            rest.char_indices()
                .nth(end - start)
                .map_or(rest.len(), |(byte, _)| byte)
        };
        Self::from_parts(rest[..byte_end].to_string(), end - start)
    }

    /// replaces the character at index `i` (I promise that it is bounds-checked by the caller) with `c`.
    /// the character count doesn't change, since it's always one character for another
    pub fn set_char(&mut self, i: usize, c: char) {
        let start = self.byte_offset(i);
        let old_len = self.text[start..]
            .chars()
            .next()
            .expect("set_char: you promised to check bounds, man")
            .len_utf8();
        // instead of allocating a new String on the heap (no, no, no, no, very expensive),
        // we do that on the stack. 4 bytes is enough to fit any `char`
        let mut buf = [0; 4];
        self.text
            .replace_range(start..(start + old_len), c.encode_utf8(&mut buf));
        // the new character can be wider or narrower than the old one, which shifts every byte offset
        // after it. character i itself still starts at `start` tho, so the cursor goes there.
        // (this matters when the string was ASCII before: the ASCII fast path never touches the cursor)
        self.cursor.set((i, start));
    }

    /// appends in place. this is what makes `s1 += s2` cost O(len(s2)) instead of
    /// copying all of `s1` every time, as long as nobody else shares `s1`
    pub fn push_str(&mut self, other: &Self) {
        self.text.push_str(&other.text);
        self.chars += other.chars;
    }

    /// `a + b` as a brand new string, allocated once with the size it needs
    pub fn concat(a: &Self, b: &Self) -> Self {
        let mut text = String::with_capacity(a.text.len() + b.text.len());
        text.push_str(&a.text);
        text.push_str(&b.text);
        Self::from_parts(text, a.chars + b.chars)
    }
}

/// the byte offset `n` characters after byte `from` (which must start a character)
fn walk_forward(text: &str, from: usize, n: usize) -> usize {
    text[from..]
        .char_indices()
        .nth(n)
        .map_or(text.len(), |(byte, _)| from + byte)
}

/// the byte offset `n` characters before byte `from` (which must start a character, or be the end)
fn walk_backward(text: &str, from: usize, n: usize) -> usize {
    if n == 0 {
        return from;
    }
    text[..from]
        .char_indices()
        .rev()
        .nth(n - 1)
        .map_or(0, |(byte, _)| byte)
}

impl fmt::Display for ImiStr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.text)
    }
}

// debug-prints exactly like a plain String would, quotes and escapes included
impl fmt::Debug for ImiStr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.text, f)
    }
}

/// an array value: its elements, plus its element type.
///
/// the spec (that I designed...) says an array's element type is fixed when the array is created, so it's stored right here.
/// that turns "does this value fit `array[int]`?" into comparing two `Type`s, instead of walking
/// every element (which made passing a big array to a function cost O(n) even though nothing was copied).
///
/// `elem` is None for exactly one kind of value: an empty array literal like `[]` (or `[[], []]`) that hasn't
/// landed anywhere typed yet. the first typed place it reaches (a declaration, a parameter, a return,
/// a push, ...) gives it its type once and for all, see coerce_value_to_type
#[derive(Debug, Clone, PartialEq)]
pub struct ImiArray {
    pub elem: Option<Type>,
    pub items: Vec<Value>,
}

pub(super) fn as_f64(v: &Value) -> Result<f64, String> {
    match v {
        Value::Int(n) => Ok(*n as f64),
        Value::Float(f) => Ok(*f),
        other => Err(format!("Expected a number, found {}.", type_name(other))),
    }
}

/// how values render inside format strings / println, appended straight onto `out`
/// (writing into one buffer avoids building a throwaway String for every nested element).
/// floats go through rust's Display, which drops the trailing ".0"
/// println("{}", 2.0) prints `2`, not `2.0`.
pub(super) fn write_value(out: &mut String, v: &Value) -> Result<(), String> {
    use std::fmt::Write;
    match v {
        // writing into a String can't fail, so the fmt::Results below are safe to ignore
        Value::Int(n) => {
            let _ = write!(out, "{}", n);
        }
        Value::Float(f) => {
            // -0.0 prints as plain 0. it's equal to 0.0 anyway, so the sign would only surprise people
            // (-0.0 == 0.0 is true, so this catches both and writes 0.0, which prints as "0")
            let f = if *f == 0.0 { 0.0 } else { *f };
            let _ = write!(out, "{}", f);
        }
        Value::Str(s) => out.push_str(s.as_str()),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Array(arr) => {
            out.push('[');
            for (i, item) in arr.items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_value(out, item)?;
            }
            out.push(']');
        }
        Value::Void => {
            return Err(
                "Attempted to display a void value. This call doesn't produce a usable value."
                    .to_string(),
            );
        }
        Value::Uninitialized => {
            return Err("Attempted to display an uninitialized variable.".to_string());
        }
    }
    Ok(())
}

/// "1 element", "3 elements", "0 characters"..
/// I don't like it when you go out of bounds in an array of string and it says "1 elements"...
/// so this helper solves that
pub(super) fn count(n: usize, word: &str) -> String {
    format!("{} {}{}", n, word, if n == 1 { "" } else { "s" })
}

// tests below were boilerplate here so I allowed an LLM to write them for me, keep that in mind
#[cfg(test)]
mod tests {
    use super::ImiStr;

    fn s(text: &str) -> ImiStr {
        ImiStr::new(text.to_string())
    }

    #[test]
    fn length_counts_characters_not_bytes() {
        assert_eq!(s("hello").char_len(), 5);
        assert_eq!(s("héllo 日本 🎉").char_len(), 10);
        assert_eq!(s("").char_len(), 0);
    }

    #[test]
    fn indexing_works_for_ascii_and_non_ascii() {
        assert_eq!(s("cat").char_at(1).unwrap().as_str(), "a");
        assert_eq!(s("héllo 日本 🎉").char_at(1).unwrap().as_str(), "é");
        assert_eq!(s("héllo 日本 🎉").char_at(9).unwrap().as_str(), "🎉");
        assert!(s("héllo").char_at(5).is_none());
        assert!(s("").char_at(0).is_none());
    }

    #[test]
    fn substrings_keep_their_character_count() {
        let ascii = s("hello world").substring(6, 11);
        assert_eq!((ascii.as_str(), ascii.char_len()), ("world", 5));
        let wide = s("añb日本語c").substring(2, 6);
        assert_eq!((wide.as_str(), wide.char_len()), ("b日本語", 4));
        assert_eq!(s("abc").substring(1, 1).as_str(), "");
        assert_eq!(s("日本").substring(0, 2).as_str(), "日本");
    }

    #[test]
    fn replacing_a_character_can_change_its_byte_width() {
        let mut t = s("cat");
        t.set_char(1, '日');
        assert_eq!((t.as_str(), t.char_len()), ("c日t", 3));
        t.set_char(1, 'u');
        assert_eq!((t.as_str(), t.char_len()), ("cut", 3));
        // after going back to one byte per character, the ASCII fast path works again
        assert_eq!(t.char_at(2).unwrap().as_str(), "t");
    }

    #[test]
    fn cursor_lookups_match_a_plain_walk() {
        let mut t = s(&"aé日🎉b".repeat(50));
        let len = t.char_len();
        // forward, backward, jumps, near the end, and after width-changing writes.
        // the "random" indices come from a tiny LCG, done in u64 so it can't overflow on 32-bit targets
        let mut seed: u64 = 7;
        for step in 0..2000 {
            seed = (seed * 1103515245 + 12345) % 2147483648;
            let i = (seed % len as u64) as usize;
            assert_eq!(
                t.char_at(i).unwrap().as_str(),
                reference_slice(&t, i),
                "step {step}"
            );
            if step % 97 == 0 {
                let c = ['x', 'é', '日', '🎉'][step % 4];
                t.set_char(i, c);
            }
        }
        let all: Vec<char> = t.as_str().chars().collect();
        for i in (0..all.len()).rev() {
            assert_eq!(t.char_at(i).unwrap().as_str(), all[i].to_string());
        }
        assert_eq!(
            t.substring(3, 10).as_str(),
            all[3..10].iter().collect::<String>()
        );
    }

    fn reference_slice(t: &ImiStr, i: usize) -> String {
        t.as_str().chars().nth(i).unwrap().to_string()
    }

    #[test]
    fn appending_tracks_the_length() {
        let mut t = s("ab");
        t.push_str(&s("日c"));
        assert_eq!((t.as_str(), t.char_len()), ("ab日c", 4));
        let joined = ImiStr::concat(&s("x"), &s("é"));
        assert_eq!((joined.as_str(), joined.char_len()), ("xé", 2));
    }
}
