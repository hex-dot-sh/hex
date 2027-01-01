//! JavaScript without its comments and most of its spaces (D413), for the
//! modules that `hex build` writes beside a program for the browser.
//!
//! Every line stays where it was, so that what a browser says of a line is
//! true of the original, and no line is joined with the next, where
//! JavaScript may have put a semicolon. Names stay too: that would take a
//! parser. What cannot be told apart without one, a division from a regular
//! expression after a `}`, leaves the text as it is.

/// What was written last, which says what a `/` or a space after it is.
#[derive(Clone, Copy, PartialEq)]
enum Last {
    /// Nothing yet, or an operator: a value follows.
    Operator,
    /// A name, a number, a string or a closed bracket: a value ended.
    Value,
    /// A word before a value, as `return` is.
    Word,
    /// A regular expression, whose flags are not to grow.
    Regex,
    /// A `}`, which ends a block or a value.
    Brace,
}

/// The words that a value follows.
const WORDS: [&str; 16] = [
    "return",
    "typeof",
    "instanceof",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "case",
    "do",
    "else",
    "yield",
    "await",
    "default",
    "extends",
];

/// The words whose brackets are followed by a statement, not an operator.
const HEADS: [&str; 4] = ["if", "while", "for", "with"];

/// `text` without comments and needless spaces, or `text` itself when it
/// cannot be told what a part of it is.
pub(crate) fn smaller(text: &str) -> String {
    shrink(text).unwrap_or_else(|| text.to_string())
}

fn is_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$' || c == '#' || c == '\\' || !c.is_ascii()
}

/// Whether the space between `before` and `after` can go.
fn needless(before: Option<char>, last: Last, after: char) -> bool {
    let Some(before) = before else { return true };
    if last == Last::Regex {
        return !is_name(after);
    }
    let joined = (is_name(before) && is_name(after))
        // `a + +b`, `a - -b`, `a / /b/`.
        || (before == after && "+-/".contains(after))
        || (before == '/' && after == '*')
        // `1 .toFixed()`, and `a < !--b`, an old way to begin a comment.
        || (before.is_ascii_digit() && after == '.')
        || (before == '<' && after == '!');
    !joined
}

struct Shrinking<'a> {
    text: &'a str,
    at: usize,
    out: String,
    last: Last,
    /// Whether a space was read that is not written yet.
    space: bool,
}

fn shrink(text: &str) -> Option<String> {
    let mut s = Shrinking {
        text,
        at: 0,
        out: String::with_capacity(text.len()),
        last: Last::Operator,
        space: false,
    };
    // For each open bracket: what it is, and whether the word before it is
    // one of `HEADS`. A `$` is a `${` of a template.
    let mut open: Vec<(char, bool)> = Vec::new();
    // The word written last, while nothing came after it.
    let mut word = String::new();
    while let Some(c) = s.peek() {
        let rest = &s.text[s.at..];
        if c == '\n' {
            // A space at the end of a line, or the start, is never needed.
            s.space = false;
            s.at += 1;
            s.out.push('\n');
        } else if c.is_whitespace() || c == '\u{feff}' {
            if "\r\u{2028}\u{2029}".contains(c) && !rest.starts_with("\r\n") {
                return None;
            }
            s.space = true;
            s.at += c.len_utf8();
        } else if rest.starts_with("//") {
            s.at += rest.find('\n').unwrap_or(rest.len());
        } else if let Some(comment) = rest.strip_prefix("/*") {
            let end = comment.find("*/")? + 4;
            let lines = rest[..end].matches('\n').count();
            s.at += end;
            s.space = lines == 0;
            s.out.extend(std::iter::repeat_n('\n', lines));
        } else if c == '"' || c == '\'' {
            s.quoted(c)?;
            word.clear();
        } else if c == '`' {
            s.put(c);
            if s.template()? {
                open.push(('$', false));
            }
            word.clear();
        } else if is_name(c) || (c.is_ascii_digit()) {
            let end = rest.find(|c| !is_name(c)).unwrap_or(rest.len());
            // A property may have the name of any word: `a.return / 2`.
            let property = s.out.ends_with('.') && !s.out.ends_with("...");
            word = rest[..end].to_string();
            s.write(&rest[..end]);
            s.last = match !property && WORDS.contains(&&*word) {
                true => Last::Word,
                false => Last::Value,
            };
            if property {
                word.clear();
            }
        } else if c == '/' {
            match s.last {
                Last::Brace => return None,
                Last::Operator | Last::Word => s.regex()?,
                Last::Value | Last::Regex => {
                    s.put(c);
                    s.last = Last::Operator;
                }
            }
            word.clear();
        } else {
            s.put(c);
            s.last = Last::Operator;
            match c {
                '(' | '[' | '{' => open.push((c, HEADS.contains(&&*word))),
                ')' | ']' => {
                    let (bracket, head) = open.pop()?;
                    if bracket != (if c == ')' { '(' } else { '[' }) {
                        return None;
                    }
                    if !head {
                        s.last = Last::Value;
                    }
                }
                '}' => match open.pop()?.0 {
                    '{' => s.last = Last::Brace,
                    '$' => {
                        if s.template()? {
                            open.push(('$', false));
                        }
                    }
                    _ => return None,
                },
                // `a++ / 2`, and `++/a/.lastIndex`, which nobody writes.
                '+' | '-' if rest[1..].starts_with(c) => {
                    s.put(c);
                    s.last = Last::Value;
                }
                _ => {}
            }
            word.clear();
        }
    }
    open.is_empty().then_some(s.out)
}

impl Shrinking<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    /// Writes `part`, which is next in the text, after the space that it
    /// needs.
    fn write(&mut self, part: &str) {
        let before = self.out.chars().next_back().filter(|c| *c != '\n');
        let first = part.chars().next().unwrap_or(' ');
        if std::mem::take(&mut self.space) && !needless(before, self.last, first) {
            self.out.push(' ');
        }
        self.out.push_str(part);
        self.at += part.len();
    }

    fn put(&mut self, c: char) {
        self.write(c.encode_utf8(&mut [0; 4]));
    }

    /// The end of a string or a regular expression, whose first character
    /// is next: just after the character for which `ends` is true. `None`
    /// when its line ends before.
    fn end(&self, mut ends: impl FnMut(char) -> bool) -> Option<usize> {
        let mut chars = self.text[self.at..].char_indices().skip(1);
        while let Some((i, c)) = chars.next() {
            if c == '\\' {
                chars.next()?;
            } else if c == '\n' {
                return None;
            } else if ends(c) {
                return Some(self.at + i + c.len_utf8());
            }
        }
        None
    }

    fn quoted(&mut self, quote: char) -> Option<()> {
        let end = self.end(|c| c == quote)?;
        self.write(&self.text[self.at..end]);
        self.last = Last::Value;
        Some(())
    }

    fn regex(&mut self) -> Option<()> {
        let mut class = false;
        let end = self.end(|c| {
            match c {
                '[' => class = true,
                ']' => class = false,
                _ => {}
            }
            c == '/' && !class
        })?;
        let flags = self.text[end..].find(|c| !is_name(c)).unwrap_or(0);
        self.write(&self.text[self.at..end + flags]);
        self.last = Last::Regex;
        Some(())
    }

    /// The text of a template up to its end or its next `${`; whether it is
    /// a `${`.
    fn template(&mut self) -> Option<bool> {
        let rest = &self.text[self.at..];
        let mut chars = rest.char_indices();
        while let Some((i, c)) = chars.next() {
            let (end, value) = match c {
                '\\' => {
                    chars.next()?;
                    continue;
                }
                '`' => (i + 1, false),
                '$' if rest[i + 1..].starts_with('{') => (i + 2, true),
                _ => continue,
            };
            self.out.push_str(&rest[..end]);
            self.at += end;
            self.space = false;
            self.last = if value { Last::Operator } else { Last::Value };
            return Some(value);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::smaller;

    #[test]
    fn comments_and_spaces_go_and_lines_stay() {
        let text = "\
// What it does.
const a = 1; // one
/** Two
 *  lines. */
export function f(x, y) {
  return x + y; /* here */ }

let s = \"a  // b\" + 'c /* d */ \\' e';
";
        let expected = "
const a=1;


export function f(x,y){
return x+y;}

let s=\"a  // b\"+'c /* d */ \\' e';
";
        assert_eq!(smaller(text), expected);
    }

    #[test]
    fn a_space_that_means_something_stays() {
        for text in [
            "a+ +b",
            "a- -b",
            "a++ +b",
            "1 .toFixed()",
            "typeof a",
            "/a/g in b",
            "a/ /b/.c",
            "a< !--b",
            "a in b",
        ] {
            assert_eq!(smaller(text), text);
        }
        assert_eq!(smaller("a ? .5 : - 1"), "a?.5:-1");
        assert_eq!(smaller("case /* x */ a"), "case a");
        assert_eq!(smaller("let é = $ + _"), "let é=$+_");
    }

    #[test]
    fn templates_keep_their_text() {
        let text = "x = `a  // ${ b + `c  ${ {d : 1}.d }  /* e */` }  \\` \n   f`  +  1";
        let expected = "x=`a  // ${b+`c  ${{d:1}.d}  /* e */`}  \\` \n   f`+1";
        assert_eq!(smaller(text), expected);
    }

    #[test]
    fn a_regular_expression_is_no_comment_and_no_division() {
        for (text, expected) in [
            ("a = /[/ ]  \\/ '/g , b", "a=/[/ ]  \\/ '/g,b"),
            ("if (a) / b  /.test(c)", "if(a)/ b  /.test(c)"),
            ("(a) / b / c // d", "(a)/b/c"),
            ("return / a/", "return/ a/"),
            ("a.return / b / c", "a.return/b/c"),
            ("a[0] / 2 + \"/  /\"", "a[0]/2+\"/  /\""),
            ("i++ / 2 / b", "i++/2/b"),
        ] {
            assert_eq!(smaller(text), expected);
        }
    }

    #[test]
    fn what_cannot_be_told_stays_as_it_is() {
        for text in ["{ a } / b  /", "a = 'b  ", "( a ]", "`  a", "/*  a", "a  }"] {
            assert_eq!(smaller(text), text);
        }
    }
}
