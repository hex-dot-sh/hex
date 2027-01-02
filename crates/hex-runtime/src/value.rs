//! Hex values as safe Rust types (D422): what the runtime's functions take
//! from compiled code and give back, so that code outside the core needs no
//! `unsafe`.
//!
//! A function compiled code calls is a safe one marked `#[abi]`, which
//! writes the `extern "C"` entry of the same name. Its signature says who
//! owns what:
//!
//! - Borrowed, as most arguments are: `&str` for a `string`, `&[u8]` for
//!   `bytes`, `&[f64]` for an array of numbers, [`Items`] for an array of
//!   strings, `&Arc<T>` for an object made with [`holding`], [`Opaque`] for
//!   one made by `#[opaque]`, and [`Borrowed`] for any other object. The
//!   caller keeps them until the function returns.
//! - Taken over: [`Own`], a reference that is released when it is dropped.
//!   The functions that take arguments over are listed in `hex-codegen`
//!   (`ir::TAKES_OVER`), and `tests/signatures.rs` compares the two.
//! - Given back: [`Own`], or a number.
//!
//! What the types say of a value compiled code gives is trusted: the
//! compiler has checked it. That trust is in [`Arg`], and nowhere else.
//!
//! A short string is held in its value (D131), so a `&str` points into the
//! argument itself, and nothing is copied to the heap to read one.

use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::sync::Arc;

use hex_ffi::HexOpaque;
pub use hex_ffi_macros::abi;

use crate::object::{alloc_heap, hex_dec, hex_inc, hex_share, Header, HEADER_SIZE, RELEASE};
use crate::scope::Cancel;
use crate::string;
use crate::unwind::{enter, Entry};

/// The Hex type `string`.
pub enum Text {}
/// The Hex type `bytes`.
pub enum Blob {}
/// The Hex type `array<K>`, of objects.
pub struct Array<K>(PhantomData<fn() -> K>);
/// An object that holds an `Arc<T>`, whose type Hex cannot look inside.
pub struct Holding<T>(PhantomData<fn() -> T>);
/// A closure.
pub enum Func {}
/// An object whose Hex type is not known here.
pub enum Any {}

/// A reference to a Hex value of type `K` that this code owns: dropped, it
/// is released. Like compiled code's, its counts are plain until it is
/// shared, so it stays on its task.
#[repr(transparent)]
pub struct Own<K> {
    object: *mut Header,
    kind: PhantomData<fn() -> K>,
}

impl<K> Own<K> {
    /// The reference `object`, which this takes over.
    ///
    /// # Safety
    ///
    /// `object` must be a live value of type `K`, a reference to which the
    /// caller owns and gives up.
    #[inline(always)]
    pub unsafe fn from_raw(object: *mut Header) -> Own<K> {
        Own {
            object,
            kind: PhantomData,
        }
    }

    /// The value, whose reference the caller now has to release.
    #[inline(always)]
    pub fn into_raw(self) -> *mut Header {
        ManuallyDrop::new(self).object
    }

    /// The value, borrowed for as long as this holds it.
    #[inline]
    pub fn borrow(&self) -> Borrowed<'_, K> {
        Borrowed {
            object: self.object,
            held: PhantomData,
            kind: PhantomData,
        }
    }

    /// The same value, of a type no longer known.
    #[inline]
    pub fn any(self) -> Own<Any> {
        // SAFETY: a live value, whose reference goes over.
        unsafe { Own::from_raw(self.into_raw()) }
    }
}

impl<K> Drop for Own<K> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: the reference this holds.
        unsafe { hex_dec(self.object) }
    }
}

impl std::ops::Deref for Own<Text> {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        // SAFETY: a live string, held while `self` is borrowed; its bytes
        // are UTF-8.
        unsafe { std::str::from_utf8_unchecked(string::bytes(&self.object)) }
    }
}

impl std::fmt::Display for Own<Text> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self)
    }
}

impl std::ops::Deref for Own<Blob> {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        // SAFETY: live `bytes`, held while `self` is borrowed.
        unsafe { crate::bytes::bytes(self.object) }
    }
}

impl std::ops::Deref for Own<Array<i64>> {
    type Target = [i64];

    #[inline]
    fn deref(&self) -> &[i64] {
        // SAFETY: a live array of them, for as long as it is borrowed.
        unsafe { elements(self.object) }
    }
}

impl<K> Own<Array<K>> {
    /// The elements.
    #[inline]
    pub fn items(&self) -> Items<'_, K> {
        // SAFETY: a live array of `K`, held while `self` is borrowed.
        unsafe { Items::of(self.object) }
    }
}

impl<T> Own<Holding<T>> {
    /// What the object holds.
    #[inline]
    pub fn held(&self) -> &Arc<T> {
        // SAFETY: a live object of this type, held while `self` is borrowed.
        unsafe { held(self.object) }
    }
}

/// A Hex value of type `K` that something else holds for `'a`.
pub struct Borrowed<'a, K> {
    object: *mut Header,
    held: PhantomData<&'a ()>,
    kind: PhantomData<fn() -> K>,
}

impl<K> Clone for Borrowed<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for Borrowed<'_, K> {}

impl<K> Borrowed<'_, K> {
    /// The value, which this only lends.
    #[inline(always)]
    pub fn as_raw(self) -> *const Header {
        self.object
    }

    /// A reference of its own to the value.
    #[inline]
    pub fn to_own(self) -> Own<K> {
        // SAFETY: a live value; the reference counted is the one given.
        unsafe {
            hex_inc(self.object);
            Own::from_raw(self.object)
        }
    }
}

/// The elements of an array of `K`, borrowed for `'a`.
pub struct Items<'a, K> {
    slots: &'a [*mut Header],
    kind: PhantomData<fn() -> K>,
}

impl<K> Clone for Items<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for Items<'_, K> {}

impl<'a, K> Items<'a, K> {
    /// # Safety
    ///
    /// `array` must be a live array of `K`, held for `'a`.
    #[inline]
    unsafe fn of(array: *const Header) -> Items<'a, K> {
        // SAFETY: as this function's.
        let slots = unsafe { elements::<*mut Header>(array) };
        Items {
            slots,
            kind: PhantomData,
        }
    }

    pub fn len(self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(self) -> bool {
        self.slots.is_empty()
    }
}

impl<'a> Items<'a, Text> {
    /// The strings, in order.
    #[inline]
    pub fn iter(self) -> impl DoubleEndedIterator<Item = &'a str> + ExactSizeIterator {
        // SAFETY: each slot holds a live string while the array is held; a
        // short one is read out of the slot.
        (self.slots.iter())
            .map(|slot| unsafe { std::str::from_utf8_unchecked(string::bytes(slot)) })
    }
}

impl<'a> Items<'a, Blob> {
    /// The `bytes`, in order.
    #[inline]
    pub fn iter(self) -> impl DoubleEndedIterator<Item = &'a [u8]> + ExactSizeIterator {
        // SAFETY: each slot holds live `bytes` while the array is held.
        (self.slots.iter()).map(|slot| unsafe { crate::bytes::bytes(*slot) })
    }
}

/// The elements of `array`, stored one after the other as `T`s.
///
/// # Safety
///
/// `array` must be a live array of what Hex stores as a `T`, held for `'a`.
#[inline]
unsafe fn elements<'a, T>(array: *const Header) -> &'a [T] {
    // SAFETY: as this function's; an empty array may have no buffer.
    unsafe {
        let len = crate::array::len(array) as usize;
        if len == 0 {
            return &[];
        }
        std::slice::from_raw_parts(crate::array::data(array) as *const T, len)
    }
}

/// A value of an `#[opaque]` type, borrowed for the call.
pub struct Opaque<'a, T>(&'a T);

impl<T> std::ops::Deref for Opaque<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.0
    }
}

/// A type an `#[abi]` function takes from compiled code.
///
/// # Safety
///
/// `Abi` must be how the compiler passes a value of the Hex type this
/// stands for, and `from_abi` must need nothing beyond its own contract.
pub unsafe trait Arg<'a>: Sized {
    type Abi: Copy;

    /// The argument that compiled code passed as `raw`.
    ///
    /// # Safety
    ///
    /// `raw` must be a value of the Hex type this stands for: live for
    /// `'a` when it is borrowed, and else a reference that is given up.
    unsafe fn from_abi(raw: &'a Self::Abi) -> Self;
}

/// A type an `#[abi]` function gives back to compiled code.
///
/// # Safety
///
/// `Abi` must be how the compiler takes a value of the Hex type this stands
/// for, whose reference it then owns.
pub unsafe trait Ret {
    type Abi;

    fn into_abi(self) -> Self::Abi;
}

macro_rules! passed_as_they_are {
    ($($ty:ty),*) => {$(
        // SAFETY: a number, or a `bool`, which is 0 or 1 on both sides.
        unsafe impl Arg<'_> for $ty {
            type Abi = $ty;

            #[inline(always)]
            unsafe fn from_abi(raw: &$ty) -> $ty {
                *raw
            }
        }

        // SAFETY: as above.
        unsafe impl Ret for $ty {
            type Abi = $ty;

            #[inline(always)]
            fn into_abi(self) -> $ty {
                self
            }
        }
    )*};
}

passed_as_they_are!(i64, u64, i128, u128, i32, u32, f64, f32, bool);

// SAFETY: a `string`, whose bytes are UTF-8: in its object, or in `raw`.
unsafe impl<'a> Arg<'a> for &'a str {
    type Abi = *const Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &'a *const Header) -> &'a str {
        // SAFETY: a live string, held for `'a`.
        unsafe { std::str::from_utf8_unchecked(string::bytes(raw)) }
    }
}

// SAFETY: a `bytes`.
unsafe impl<'a> Arg<'a> for &'a [u8] {
    type Abi = *const Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &'a *const Header) -> &'a [u8] {
        // SAFETY: live `bytes`, held for `'a`.
        unsafe { crate::bytes::bytes(*raw) }
    }
}

// SAFETY: a `bytes` the compiler has made unique, which nothing else can
// reach until the function returns.
unsafe impl<'a> Arg<'a> for &'a mut [u8] {
    type Abi = *mut Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &'a *mut Header) -> &'a mut [u8] {
        // SAFETY: live `bytes` that own their buffer, of which this is the
        // only reference; an empty one may have no buffer.
        unsafe {
            let len = crate::bytes::len(*raw) as usize;
            if len == 0 {
                return &mut [];
            }
            std::slice::from_raw_parts_mut(crate::bytes::data(*raw), len)
        }
    }
}

macro_rules! arrays_of {
    ($($ty:ty),*) => {$(
        // SAFETY: an array of this number, stored as Rust stores it.
        unsafe impl<'a> Arg<'a> for &'a [$ty] {
            type Abi = *const Header;

            #[inline(always)]
            unsafe fn from_abi(raw: &'a *const Header) -> &'a [$ty] {
                // SAFETY: a live array of it, held for `'a`.
                unsafe { elements(*raw) }
            }
        }
    )*};
}

// `u32` for `char` too, which Hex stores as its number.
arrays_of!(f64, u32, i64);

// SAFETY: an array of `K`, which is of objects.
unsafe impl<'a, K> Arg<'a> for Items<'a, K> {
    type Abi = *const Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &'a *const Header) -> Items<'a, K> {
        // SAFETY: a live array of `K`, held for `'a`.
        unsafe { Items::of(*raw) }
    }
}

// SAFETY: an object made with `holding`, of the opaque Hex type that `T`
// is for.
unsafe impl<'a, T: Send + Sync + 'static> Arg<'a> for &'a Arc<T> {
    type Abi = *const Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &'a *const Header) -> &'a Arc<T> {
        // SAFETY: a live object that holds a `T`, held for `'a`.
        unsafe { held(*raw) }
    }
}

// SAFETY: an object of the `#[opaque]` type `T`.
unsafe impl<'a, T: HexOpaque> Arg<'a> for Opaque<'a, T> {
    type Abi = *mut Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &'a *mut Header) -> Opaque<'a, T> {
        // SAFETY: a live value of this type, held for `'a`; `hex_ffi`
        // names the same header by a type of its own.
        Opaque(unsafe { T::borrow(&*std::ptr::from_ref(raw).cast()) })
    }
}

// SAFETY: any object.
unsafe impl<'a, K> Arg<'a> for Borrowed<'a, K> {
    type Abi = *mut Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &'a *mut Header) -> Borrowed<'a, K> {
        Borrowed {
            object: *raw,
            held: PhantomData,
            kind: PhantomData,
        }
    }
}

// SAFETY: any object, whose reference the compiler gives up.
unsafe impl<K> Arg<'_> for Own<K> {
    type Abi = *mut Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &*mut Header) -> Own<K> {
        // SAFETY: a live value, handed over.
        unsafe { Own::from_raw(*raw) }
    }
}

// SAFETY: an object with a reference the compiler then owns.
unsafe impl<K> Ret for Own<K> {
    type Abi = *mut Header;

    #[inline(always)]
    fn into_abi(self) -> *mut Header {
        self.into_raw()
    }
}

/// The `string` `text`.
#[inline]
pub fn text(text: &str) -> Own<Text> {
    // SAFETY: a new string, of UTF-8.
    unsafe { Own::from_raw(string::string_of(text.as_bytes())) }
}

/// The `bytes` with a copy of `content`.
#[inline]
pub fn blob(content: &[u8]) -> Own<Blob> {
    // SAFETY: new `bytes`, of a slice that is readable.
    unsafe {
        Own::from_raw(crate::bytes::hex_bytes_new(
            content.as_ptr(),
            content.len() as u64,
        ))
    }
}

/// `len` bytes that `write` fills where they are, zero before it does. A
/// length too big to allocate is `out of memory` (D214), where a Rust `Vec`
/// of it would abort the process.
#[inline]
pub fn blob_with(len: usize, write: impl FnOnce(&mut [u8])) -> Own<Blob> {
    // SAFETY: new `bytes` that own a zeroed buffer of `len`, which nothing
    // else refers to yet; none have no buffer.
    unsafe {
        let object = Own::from_raw(crate::bytes::owning(len as u64, len as u64));
        if len > 0 {
            let at = crate::bytes::data(object.object);
            write(std::slice::from_raw_parts_mut(at, len));
        }
        object
    }
}

/// An array of `items`, whose references it takes over.
pub fn array<K>(items: Vec<Own<K>>) -> Own<Array<K>> {
    let mut items = items;
    // SAFETY: an `Own` is its pointer (`repr(transparent)`), and the array
    // takes the references over: the `Vec` forgets them.
    unsafe {
        let slots = std::slice::from_raw_parts(items.as_ptr().cast::<*mut Header>(), items.len());
        let object = crate::array::of_objects(slots);
        items.set_len(0);
        Own::from_raw(object)
    }
}

/// A new `array<int>` of `numbers`, each as its 64 bits.
pub fn numbers(numbers: &[u64]) -> Own<Array<i64>> {
    // SAFETY: a new array of them, which is the caller's.
    unsafe { Own::from_raw(crate::array::of_words(numbers)) }
}

/// An array of the strings `items`.
pub fn texts<'a>(items: impl IntoIterator<Item = &'a str>) -> Own<Array<Text>> {
    array(items.into_iter().map(text).collect())
}

/// The object that [`holding`] makes.
#[repr(C)]
struct Holder<T> {
    header: Header,
    held: Arc<T>,
}

/// The drop function of a [`Holder`].
unsafe extern "C" fn drop_holder<T>(object: *mut Header, mode: u64) {
    if mode == RELEASE {
        // SAFETY: a `Holder<T>` being freed, whose `Arc` goes with it.
        unsafe { (&raw mut (*object.cast::<Holder<T>>()).held).drop_in_place() };
    }
}

/// A new object that holds `inner` until it is released. On the heap, as an
/// arena would copy it.
pub fn holding<T: Send + Sync + 'static>(inner: Arc<T>) -> Own<Holding<T>> {
    // SAFETY: the size of a `Holder<T>`, whose drop function this is, with
    // its field written before anything reads it.
    unsafe {
        let size = std::mem::size_of::<Holder<T>>() as u64;
        let object = alloc_heap(size, Some(drop_holder::<T>));
        (&raw mut (*object.cast::<Holder<T>>()).held).write(inner);
        Own::from_raw(object)
    }
}

/// What a [`Holder`] holds. Only the field is borrowed: other tasks may
/// change the count in the header.
///
/// # Safety
///
/// `object` must be a live object that [`holding`] made with a `T`, held
/// for `'a`.
#[inline]
unsafe fn held<'a, T>(object: *const Header) -> &'a Arc<T> {
    const {
        assert!(std::mem::offset_of!(Holder<u8>, held) == HEADER_SIZE);
    }
    // SAFETY: as this function's.
    unsafe { &(*object.cast::<Holder<T>>()).held }
}

/// The text that a compound value's `Show` writes (T43), as an object.
pub enum Buffer {}

/// The object of a [`Buffer`].
#[repr(C)]
struct Writing {
    header: Header,
    text: String,
}

/// The drop function of a [`Writing`].
unsafe extern "C" fn drop_buffer(object: *mut Header, mode: u64) {
    // A buffer holds no objects to share.
    if mode == RELEASE {
        // SAFETY: a `Writing` being freed, whose text goes with it.
        unsafe { (&raw mut (*object.cast::<Writing>()).text).drop_in_place() };
    }
}

/// A new, empty buffer.
pub fn buffer() -> Own<Buffer> {
    // SAFETY: the size of a `Writing`, whose drop function this is, with
    // its field written before anything reads it.
    unsafe {
        let object = alloc_heap(std::mem::size_of::<Writing>() as u64, Some(drop_buffer));
        (&raw mut (*object.cast::<Writing>()).text).write(String::new());
        Own::from_raw(object)
    }
}

// SAFETY: a buffer, which the compiler's functions hand from one to the
// next: only the call that has it now can reach it.
unsafe impl<'a> Arg<'a> for &'a mut String {
    type Abi = *mut Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &'a *mut Header) -> &'a mut String {
        // SAFETY: a live buffer, held for `'a` and used by nothing else.
        unsafe { &mut (*raw.cast::<Writing>()).text }
    }
}

// SAFETY: a buffer, which nothing writes to meanwhile.
unsafe impl<'a> Arg<'a> for &'a String {
    type Abi = *const Header;

    #[inline(always)]
    unsafe fn from_abi(raw: &'a *const Header) -> &'a String {
        // SAFETY: a live buffer, held for `'a`.
        unsafe { &(*raw.cast::<Writing>()).text }
    }
}

/// The compiler's function that calls the closure given next to it, with
/// the C convention.
#[derive(Clone, Copy)]
pub struct Call(Entry);

// SAFETY: the address of a function of `Entry`'s convention, as a number.
unsafe impl Arg<'_> for Call {
    type Abi = u64;

    #[inline(always)]
    unsafe fn from_abi(raw: &u64) -> Call {
        // SAFETY: the compiler gives the address of such a function.
        Call(unsafe { std::mem::transmute::<u64, Entry>(*raw) })
    }
}

impl Call {
    /// Runs `closure` without an argument on the running task, and releases
    /// it; whether it finished, rather than panicked or was cancelled.
    pub fn run_once(self, closure: Own<Func>) -> bool {
        // SAFETY: the call takes over the reference to the closure.
        unsafe { enter(self.0, closure.into_raw() as usize, 0) }.is_some()
    }

    /// Runs `closure`, which gives an object, in `scope` on the running
    /// task. `None` when it panicked or was cancelled.
    pub fn run_in(self, scope: &Cancel, closure: Borrowed<'_, Func>) -> Option<Own<Any>> {
        let closure = closure.to_own();
        // SAFETY: a live closure without arguments, which the call takes a
        // reference to, and the function that calls it; the object it gives
        // is the caller's.
        scope.run(|| unsafe {
            let object = enter(self.0, closure.into_raw() as usize, 0)?;
            Some(Own::from_raw(object as *mut Header))
        })
    }
}

/// `object`, or the stdlib's `Failed` for a closure that did not finish,
/// after which the stdlib unwinds on.
pub fn or_failed(object: Option<Own<Any>>) -> Own<Any> {
    // SAFETY: a static object, which nothing counts.
    object.unwrap_or_else(|| unsafe { Own::from_raw(crate::scope::failed()) })
}

/// A closure that tasks of the runtime call, on any thread: out of every
/// arena, and shared (D41).
pub struct Shared {
    closure: Own<Func>,
    call: Call,
}

// SAFETY: the closure and all it holds are shared, so their counts change
// atomically; Hex values never change while more than one task can reach
// them.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

impl Clone for Shared {
    fn clone(&self) -> Shared {
        Shared {
            closure: self.closure.borrow().to_own(),
            call: self.call,
        }
    }
}

impl Shared {
    /// `closure`, which `call` runs.
    pub fn new(closure: Own<Func>, call: Call) -> Shared {
        // SAFETY: a live closure; the copy out of the arenas, or itself, is
        // a reference of its own, which no other thread has yet.
        let closure = unsafe {
            let out = crate::arena::out_of_arenas(closure.object);
            drop(closure);
            hex_share(out);
            Own::from_raw(out)
        };
        Shared { closure, call }
    }

    /// Runs the closure without an argument on the running task; whether it
    /// finished, rather than panicked or was cancelled.
    pub fn run(&self) -> bool {
        self.call.run_once(self.closure.borrow().to_own())
    }

    /// Runs the closure as [`Shared::run`], and releases it with that.
    pub fn run_once(self) -> bool {
        self.call.run_once(self.closure)
    }

    /// Runs the closure with `argument`, as [`Shared::run`].
    pub fn run_with<K>(&self, argument: Own<K>) -> bool {
        let closure = self.closure.borrow().to_own();
        let (closure, argument) = (closure.into_raw(), argument.into_raw());
        // SAFETY: the call takes over a reference to the closure and the
        // one to its argument.
        unsafe { enter(self.call.0, closure as usize, argument as usize) }.is_some()
    }
}

/// Runs `work` with an arena of its own (T87, D65): what Hex code allocates
/// meanwhile is freed in one step after it, except what is still used.
pub fn in_arena<R>(work: impl FnOnce() -> R) -> R {
    // SAFETY: left below on this task; `work` leaves the arenas it enters,
    // and one it unwound out of ends with this one.
    let arena = unsafe { crate::arena::enter() };
    let result = work();
    if let Some(arena) = arena {
        // SAFETY: the arena entered above.
        unsafe { crate::arena::leave(arena) };
    }
    result
}

/// A closure for tests, written in Rust.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use std::sync::Mutex;

    type Run = dyn Fn(Option<Own<Any>>) + Send + Sync;

    #[repr(C)]
    struct Closure {
        header: Header,
        /// Dropped with the closure, so a test sees when that is.
        run: Option<Arc<Run>>,
    }

    /// The closures alive, so that a call of one already freed is seen
    /// without reading it.
    static ALIVE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    unsafe extern "C" fn drop_closure(object: *mut Header, mode: u64) {
        if mode == RELEASE {
            ALIVE.lock().unwrap().retain(|a| *a != object as usize);
            // SAFETY: a `Closure` being freed.
            unsafe { (&raw mut (*object.cast::<Closure>()).run).drop_in_place() };
        }
    }

    unsafe extern "C" fn call_closure(closure: usize, argument: usize) -> u64 {
        assert!(
            ALIVE.lock().unwrap().contains(&closure),
            "the closure was released before this call"
        );
        // SAFETY: a live closure `closure` made; the call takes over it and
        // its argument, when there is one.
        unsafe {
            let object = closure as *mut Header;
            let run = (*object.cast::<Closure>()).run.clone();
            hex_dec(object);
            let argument = argument as *mut Header;
            run.unwrap()((!argument.is_null()).then(|| Own::from_raw(argument)));
        }
        0
    }

    /// A closure that runs `run`, and what calls it.
    pub fn closure(run: impl Fn() + Send + Sync + 'static) -> (Own<Func>, Call) {
        make(Arc::new(move |_| run()))
    }

    /// A closure that runs `run` with its argument, which holds a `T`.
    pub fn closure_with<T: Send + Sync + 'static>(
        run: impl Fn(&Arc<T>) + Send + Sync + 'static,
    ) -> (Own<Func>, Call) {
        make(Arc::new(move |argument: Option<Own<Any>>| {
            let argument = argument.expect("an argument").into_raw();
            // SAFETY: the test calls it with an object that holds a `T`.
            let argument = unsafe { Own::<Holding<T>>::from_raw(argument) };
            run(argument.held());
        }))
    }

    /// Whether other threads may count references to `object`.
    pub fn is_shared<K>(object: &Own<K>) -> bool {
        // SAFETY: a live object.
        unsafe { crate::object::is_shared(object.object) }
    }

    fn make(run: Arc<Run>) -> (Own<Func>, Call) {
        // SAFETY: the size of a `Closure`, with its field written.
        unsafe {
            let size = std::mem::size_of::<Closure>() as u64;
            let object = alloc_heap(size, Some(drop_closure));
            (&raw mut (*object.cast::<Closure>()).run).write(Some(run));
            ALIVE.lock().unwrap().push(object as usize);
            (Own::from_raw(object), Call(call_closure))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{live_objects, test_lock};

    #[test]
    fn owned_values_are_released_when_dropped() {
        let _lock = test_lock();
        let live = live_objects();
        {
            let short = text("short");
            let long = text("a string of its own");
            assert_eq!(&*short, "short");
            assert_eq!(&*long, "a string of its own");
            assert_eq!(live_objects(), live + 1);
            let again = long.borrow().to_own();
            drop(long);
            assert_eq!(&*again, "a string of its own");
            assert_eq!(*blob(b""), *b"");
            assert_eq!(*blob(b"abc"), *b"abc");
            assert_eq!(*blob_with(3, |at| at[1] = 7), [0, 7, 0]);
            assert!(blob_with(0, |_| unreachable!()).is_empty());
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn arrays_take_over_and_lend_their_elements() {
        let _lock = test_lock();
        let live = live_objects();
        {
            let words = ["", "seven..", "more than seven"];
            let array = texts(words);
            assert_eq!(array.items().len(), 3);
            assert!(array.items().iter().eq(words));
            assert!(texts([]).items().is_empty());
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn a_held_value_is_dropped_with_its_object() {
        let _lock = test_lock();
        let live = live_objects();
        let inner = Arc::new(5);
        let object = holding(inner.clone());
        let again = object.borrow().to_own();
        assert_eq!(**object.held(), 5);
        assert_eq!(Arc::strong_count(&inner), 2);
        drop(object);
        assert_eq!(Arc::strong_count(&inner), 2);
        drop(again);
        assert_eq!(Arc::strong_count(&inner), 1);
        assert_eq!(live_objects(), live);
    }
}
