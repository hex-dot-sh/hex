//! The objects of a `Json.t` (T91, T97), read and made for `json.rs`.
//!
//! A value is the compiler's object for a constructor of the stdlib's
//! `node`, in the order declared: `Null`, `Boolean(bool)`, `Integer(int)`,
//! `Number(float)`, `Text(string)`, `List(array<node>)`,
//! `Fields(array<(string, node)>)`, `Unsigned(u64)`, `Unread(string)` and
//! `Variables(array<string>)`: a tag after the header, then the field. A
//! member is a tuple of the key and the value.

use crate::object::{hex_alloc, DropFn, Header, HEADER_SIZE};
use crate::string::bytes;
use crate::value::{array, Arg, Borrowed, Own, Text};

const TAG: usize = HEADER_SIZE;
const FIELD: usize = HEADER_SIZE + 8;

/// The tags of `node`, in the order the stdlib declares them.
const NULL: u64 = 0;
const BOOLEAN: u64 = 1;
const INTEGER: u64 = 2;
const NUMBER: u64 = 3;
const TEXT: u64 = 4;
const LIST: u64 = 5;
const FIELDS: u64 = 6;
const UNSIGNED: u64 = 7;
/// A text that a reader of numbers reads too; here it is a string.
const UNREAD: u64 = 8;
/// The first member of the environment that `Env.load` reads: no value.
const VARIABLES: u64 = 9;

/// The Hex type `node`.
pub enum Json {}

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

impl<'a> From<Borrowed<'a, Json>> for Node<'a> {
    fn from(json: Borrowed<'a, Json>) -> Node<'a> {
        Node {
            object: json.as_raw(),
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
                LIST => View::List(slots(*field(object, 0)).iter().map(move |item| node(*item))),
                FIELDS => {
                    View::Fields(members(slots(*field(object, 0))).iter().map(move |member| {
                        let key = string(field(*member, 0));
                        (key, node(*field(*member, 8)))
                    }))
                }
                _ => unreachable!("a node"),
            }
        }
    }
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
/// `array` must be a live array of objects, held for `'a`.
unsafe fn slots<'a>(array: *const Header) -> &'a [*const Header] {
    // SAFETY: as this function's; an empty array may have no buffer.
    unsafe {
        match crate::array::len(array) as usize {
            0 => &[],
            len => std::slice::from_raw_parts(crate::array::data(array).cast(), len),
        }
    }
}

/// The drop function the compiler uses for a `node` whose field is an
/// object, as `Text`, `List` and `Fields`.
#[derive(Clone, Copy)]
pub struct DropNode(DropFn);

/// The drop function the compiler uses for a member, a tuple of two
/// objects.
#[derive(Clone, Copy)]
pub struct DropMember(DropFn);

// SAFETY: the address of a drop function.
unsafe impl Arg<'_> for DropNode {
    type Abi = DropFn;

    #[inline(always)]
    unsafe fn from_abi(raw: &DropFn) -> DropNode {
        DropNode(*raw)
    }
}

// SAFETY: as above.
unsafe impl Arg<'_> for DropMember {
    type Abi = DropFn;

    #[inline(always)]
    unsafe fn from_abi(raw: &DropFn) -> DropMember {
        DropMember(*raw)
    }
}

/// Makes the objects that hold others, with the compiler's drop functions.
#[derive(Clone, Copy)]
pub struct Drops {
    node: DropNode,
    member: DropMember,
}

/// A new object with tag `tag` and the 8-byte fields `fields`, as the
/// compiler builds a constructor.
///
/// # Safety
///
/// The fields must be those of the constructor `tag` of `K`, with a
/// reference of its own for each object, and `drop` what releases them.
#[inline]
unsafe fn object<K>(tag: u64, fields: &[u64], drop: Option<DropFn>) -> Own<K> {
    let size = FIELD + 8 * fields.len();
    // SAFETY: room for the tag and the fields after the header, all of
    // them written.
    unsafe {
        let object = hex_alloc(size as u64, drop);
        let base = object.cast::<u8>();
        base.add(TAG).cast::<u64>().write(tag);
        for (i, field) in fields.iter().enumerate() {
            base.add(FIELD + 8 * i).cast::<u64>().write(*field);
        }
        Own::from_raw(object)
    }
}

/// `Null`: a constructor without fields is its value (D132).
pub fn null() -> Own<Json> {
    // SAFETY: the value of that constructor.
    unsafe { Own::from_raw(crate::object::no_fields(NULL) as usize as *mut Header) }
}

pub fn boolean(value: bool) -> Own<Json> {
    // SAFETY: a `bool`, which nothing has to release.
    unsafe { object(BOOLEAN, &[u64::from(value)], None) }
}

pub fn integer(value: i64) -> Own<Json> {
    // SAFETY: an `int`.
    unsafe { object(INTEGER, &[value as u64], None) }
}

pub fn unsigned(value: u64) -> Own<Json> {
    // SAFETY: a `u64`.
    unsafe { object(UNSIGNED, &[value], None) }
}

pub fn number(value: f64) -> Own<Json> {
    // SAFETY: a `float`.
    unsafe { object(NUMBER, &[value.to_bits()], None) }
}

impl Drops {
    pub fn new(node: DropNode, member: DropMember) -> Drops {
        Drops { node, member }
    }

    pub fn text(self, text: Own<Text>) -> Own<Json> {
        // SAFETY: a string, handed over, which the drop function releases.
        unsafe { object(TEXT, &[text.into_raw() as u64], Some(self.node.0)) }
    }

    pub fn list(self, items: Vec<Own<Json>>) -> Own<Json> {
        let items = array(items).into_raw() as u64;
        // SAFETY: an array of `node`s, as above.
        unsafe { object(LIST, &[items], Some(self.node.0)) }
    }

    pub fn fields(self, members: Vec<(Own<Text>, Own<Json>)>) -> Own<Json> {
        let members = (members.into_iter())
            .map(|(key, value)| {
                let fields = [key.into_raw() as u64, value.into_raw() as u64];
                // SAFETY: a tuple of a string and a `node`, handed over,
                // which the drop function releases.
                unsafe { object::<(Text, Json)>(0, &fields, Some(self.member.0)) }
            })
            .collect();
        let members = array(members).into_raw() as u64;
        // SAFETY: an array of members, as above.
        unsafe { object(FIELDS, &[members], Some(self.node.0)) }
    }
}

/// The drop functions for tests, which the compiler makes elsewhere.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::object::{hex_dec, RELEASE};

    unsafe extern "C" fn drop_one(object: *mut Header, mode: u64) {
        if mode == RELEASE {
            // SAFETY: an object of one object field, being freed.
            unsafe { hex_dec(*field(object, 0)) };
        }
    }

    unsafe extern "C" fn drop_two(object: *mut Header, mode: u64) {
        if mode == RELEASE {
            // SAFETY: an object of two object fields, being freed.
            unsafe {
                hex_dec(*field(object, 0));
                hex_dec(*field(object, 8));
            }
        }
    }

    pub fn drops() -> (DropNode, DropMember) {
        (DropNode(drop_one), DropMember(drop_two))
    }
}
