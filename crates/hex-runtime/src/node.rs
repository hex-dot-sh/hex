//! The objects of a `Json.t` (T91, T97), read for `json.rs`.
//!
//! A value is the compiler's object for a constructor of the stdlib's
//! `node`, in the order declared: `Null`, `Boolean(bool)`, `Integer(int)`,
//! `Number(float)`, `Text(string)`, `List(array<node>)`,
//! `Fields(array<(string, node)>)`, `Unsigned(u64)`, `Unread(string)` and
//! `Variables(array<string>)`, `Written(string)` and `Read(document, int)`: a
//! tag after the header, then the fields. A member is a tuple of the key and
//! the value, and a `document` a record of the tape and the text.

use crate::object::{hex_inc, Header, HEADER_SIZE};
use crate::string::bytes;
use crate::value::{Arg, Own, Text};

const FIELD: usize = HEADER_SIZE + 8;

/// The tags of `node`, in the order the stdlib declares them.
pub(crate) const NULL: u64 = 0;
pub(crate) const BOOLEAN: u64 = 1;
pub(crate) const INTEGER: u64 = 2;
pub(crate) const NUMBER: u64 = 3;
pub(crate) const TEXT: u64 = 4;
pub(crate) const LIST: u64 = 5;
pub(crate) const FIELDS: u64 = 6;
pub(crate) const UNSIGNED: u64 = 7;
/// A text that a reader of numbers reads too; here it is a string.
const UNREAD: u64 = 8;
/// The first member of the environment that `Env.load` reads: no value.
const VARIABLES: u64 = 9;
/// A text of no value: what `toJson` wrote.
const WRITTEN: u64 = WRITTEN_TAG as u64;
/// For the compiler (`hex_codegen::json`).
pub const WRITTEN_TAG: u32 = 10;
/// A place in a document.
const READ: u64 = 11;

/// A `node`, borrowed for `'a`.
#[derive(Clone, Copy)]
pub struct Node<'a> {
    object: *const Header,
    held: std::marker::PhantomData<&'a ()>,
}

/// What a [`Node`] is, with its field.
pub enum View<'a, L, F> {
    Null,
    Boolean(bool),
    Integer(i64),
    Unsigned(u64),
    Number(f64),
    Text(&'a str),
    /// The elements.
    List(L),
    /// The keys and values.
    Fields(F),
    /// The text that `toJson` wrote.
    Written(&'a str),
    /// The tape of a document, its text, and where in the tape this is.
    Read(&'a [i64], &'a str, usize),
}

// SAFETY: a `node`, which is an object or, without fields, its tag.
unsafe impl<'a> Arg<'a> for Node<'a> {
    type Abi = *const Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &'a *const Header) -> Node<'a> {
        Node {
            object: *raw,
            held: std::marker::PhantomData,
        }
    }
}

/// The field `at` bytes into the fields of `object`, where it is: a short
/// string is held in it (D131).
///
/// # Safety
///
/// `object` must be a live object, held for `'a`, with a `T` there.
unsafe fn field<'a, T>(object: *const Header, at: usize) -> &'a T {
    // SAFETY: as this function's.
    unsafe { &*object.cast::<u8>().add(FIELD + at).cast::<T>() }
}

impl<'a> Node<'a> {
    /// What this is.
    #[inline]
    pub fn view(
        self,
    ) -> View<
        'a,
        impl DoubleEndedIterator<Item = Node<'a>> + ExactSizeIterator,
        impl DoubleEndedIterator<Item = (&'a str, Node<'a>)> + ExactSizeIterator,
    > {
        let object = self.object;
        let node = |object| Node {
            object,
            held: std::marker::PhantomData,
        };
        // SAFETY: a live `node`, whose tag says what its field is; what the
        // field holds lives as long as the `node`, and strings are UTF-8.
        unsafe {
            match crate::object::constructor(object) {
                NULL => View::Null,
                BOOLEAN => View::Boolean(*field::<u8>(object, 0) != 0),
                INTEGER => View::Integer(*field(object, 0)),
                UNSIGNED => View::Unsigned(*field(object, 0)),
                NUMBER => View::Number(*field(object, 0)),
                TEXT | UNREAD => View::Text(string(field(object, 0))),
                LIST => View::List(
                    elements::<*const Header>(*field(object, 0))
                        .iter()
                        .map(move |item| node(*item)),
                ),
                FIELDS => View::Fields(members(elements(*field(object, 0))).iter().map(
                    move |member| {
                        let key = string(field(*member, 0));
                        (key, node(*field(*member, 8)))
                    },
                )),
                WRITTEN => View::Written(string(field(object, 0))),
                READ => {
                    let document: *const Header = *field(object, 0);
                    let tape: *const Header = *field(document, 0);
                    let at: u64 = *field(object, 8);
                    View::Read(elements(tape), string(field(document, 8)), at as usize)
                }
                _ => unreachable!("a node"),
            }
        }
    }

    /// The text that `toJson` wrote, when this is one.
    pub fn written(self) -> Option<Own<Text>> {
        // SAFETY: as in `view`; the string has a reference of its own for
        // what is given.
        unsafe {
            if crate::object::constructor(self.object) != WRITTEN {
                return None;
            }
            let text: *mut Header = *field(self.object, 0);
            hex_inc(text);
            Some(Own::from_raw(text))
        }
    }
}

/// The bytes of `words`, the lowest of each first.
pub fn bytes_of(words: &[i64]) -> &[u8] {
    // SAFETY: memory that is theirs, of any bytes.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), size_of_val(words)) }
}

/// `slots`, the members of an object, without the one that is no value.
///
/// # Safety
///
/// `slots` must be live tuples of a string and a `node`.
unsafe fn members(slots: &[*const Header]) -> &[*const Header] {
    let hidden = slots.first().is_some_and(|member| {
        // SAFETY: as this function's.
        unsafe { crate::object::constructor(*field(*member, 8)) == VARIABLES }
    });
    &slots[usize::from(hidden)..]
}

/// The text of the string in `slot`.
///
/// # Safety
///
/// `slot` must hold a live string, for as long as it is borrowed.
unsafe fn string(slot: &*const Header) -> &str {
    // SAFETY: as this function's; a string is UTF-8.
    unsafe { std::str::from_utf8_unchecked(bytes(slot)) }
}

/// The elements of `array`.
///
/// # Safety
///
/// `array` must be a live array of `T`, held for `'a`.
unsafe fn elements<'a, T>(array: *const Header) -> &'a [T] {
    // SAFETY: as this function's; an empty array may have no buffer.
    unsafe {
        match crate::array::len(array) as usize {
            0 => &[],
            len => std::slice::from_raw_parts(crate::array::data(array).cast(), len),
        }
    }
}
