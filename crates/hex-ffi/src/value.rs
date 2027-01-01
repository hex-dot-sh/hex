//! Copies between Rust values and Hex objects.
//!
//! A Hex object is the runtime header, then, for a variant, a `u64` tag
//! and one slot per field. `None` and `Ok` are tag 0, `Some` and `Error`
//! are tag 1. A `unit` payload is not representable here, so `None` is the
//! only variant with no slot. Slots are 8 bytes, or 16 for `i128` and
//! `u128`. Array elements use their natural width (`u8` is one byte).
//!
//! Argument objects are borrowed: the caller keeps them. A returned object
//! has a count of 1, and the caller owns it. A variant whose payload is an
//! object releases, shares, and promotes that one slot.

use std::ptr;
use std::slice;
#[cfg(unix)]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicU32, Ordering};

/// What the runtime calls when an object's count reaches zero, when the
/// object is shared, or when a copy promotes its fields.
pub type DropFn = unsafe extern "C" fn(*mut Header, u64);

/// The Hex object header. The runtime reads these fields; the layout
/// matches `hex-runtime`.
#[repr(C)]
#[allow(dead_code)]
pub struct Header {
    rc: u64,
    size: u64,
    drop: Option<DropFn>,
}

const HEADER: usize = std::mem::size_of::<Header>();
const TAG: usize = HEADER;
const FIELDS: usize = HEADER + 8;
/// The lowest byte of the value of a constructor without fields (D132).
const NO_FIELDS: u64 = 0x11;
/// The lowest byte of the `None` of an option of an object (D132).
const BARE_NONE: u64 = 0x21;
const STRING_LEN: usize = HEADER;
const STRING_DATA: usize = HEADER + 8;
const ARRAY_LEN: usize = HEADER;
const ARRAY_DATA: usize = HEADER + 16;
const BYTES_LEN: usize = HEADER;
const BYTES_DATA: usize = HEADER + 16;
#[cfg(test)]
const ARRAY_ELEM: usize = HEADER + 32;
#[cfg(test)]
const ARRAY_OBJECTS: usize = HEADER + 36;

/// `None` and `Ok`.
const TAG_FIRST: u64 = 0;
/// `Some` and `Error`.
const TAG_SECOND: u64 = 1;

const RELEASE: u64 = 0;
const SHARE: u64 = 1;
const PROMOTE: u64 = 2;

extern "C" {
    fn hex_alloc(size: u64, drop: Option<DropFn>) -> *mut Header;
    fn hex_alloc_heap(size: u64, drop: Option<DropFn>) -> *mut Header;
    fn hex_dec(object: *mut Header);
    fn hex_string_new(bytes: *const u8, len: u64) -> *mut Header;
    fn hex_array_new(len: u64, size: u64, objects: bool) -> *mut Header;
    fn hex_bytes_take(
        ptr: *mut u8,
        len: u64,
        cap: u64,
        free: unsafe extern "C" fn(*mut u8, u64),
    ) -> *mut Header;
    fn hex_share(object: *mut Header);
    fn hex_promote_field(field: *mut Header) -> *mut Header;
    fn hex_native_panic(message: *const u8, len: u64);
    fn hex_native_drop_panic(message: *const u8, len: u64) -> !;
    fn hex_native_placeholder() -> *mut Header;
    fn hex_native_ready();
    fn hex_blocking(work: unsafe extern "C" fn(*mut u8), ctx: *mut u8) -> bool;
}

/// An immortal object returned when an exported function panics, so the
/// caller can unwind without releasing a real value.
///
/// # Safety
///
/// The pointer stays valid for the process. Releasing it does nothing.
pub unsafe fn placeholder() -> *mut Header {
    unsafe { hex_native_placeholder() }
}

/// Before the first code of the crate in each call of it.
#[inline]
pub fn ready() {
    // SAFETY: a function of the runtime. For a crate that uses SQLite
    // `hex build` puts another in its place, which sets that up first.
    unsafe { hex_native_ready() };
    write_out_at_end();
}

/// The process that first called the crate: 0 until then.
static PROGRAM: AtomicU32 = AtomicU32::new(0);

/// Whether this process is a child that `fork` made of the program, and runs
/// no program of its own yet.
fn in_child() -> bool {
    process_id() != PROGRAM.load(Ordering::Relaxed)
}

/// The number of this process, from the system itself: that of the standard
/// library is the program's in a child on macOS that has not left `fork`
/// yet, where the handler of a signal may call `exit` (D496).
fn process_id() -> u32 {
    #[cfg(target_vendor = "apple")]
    {
        extern "C" {
            fn syscall(number: std::ffi::c_int, ...) -> std::ffi::c_int;
        }
        // SAFETY: `SYS_getpid`, which only gives a number.
        unsafe { syscall(20) as u32 }
    }
    #[cfg(not(target_vendor = "apple"))]
    std::process::id()
}

/// Whether `fork` made this process of the program. [`in_child`] asks the
/// system on Linux, which takes longer than a whole call of the crate.
#[cfg(unix)]
static CHILD: AtomicBool = AtomicBool::new(false);

/// After code of the crate, and before its result becomes a value of Hex.
///
/// Code that makes a child with `fork` comes back in the child as well if
/// nothing ends it there, as when a program that is not there gives a panic,
/// or a `?` its error. The child would go on as a second program with one
/// thread: do over what the program does, a row in a database as well, and
/// then wait for the others for good. So it ends here, as a panic ends a
/// program (D495). It does nothing of Hex before that, which may want a lock
/// that a thread has which is not in the child.
#[inline]
pub fn came_back(panicked: bool) {
    #[cfg(unix)]
    if CHILD.load(Ordering::Relaxed) {
        end_child(panicked);
    }
    #[cfg(not(unix))]
    let _ = panicked;
}

#[cfg(unix)]
#[cold]
#[inline(never)]
fn end_child(panicked: bool) -> ! {
    extern "C" {
        fn write(fd: std::ffi::c_int, bytes: *const std::ffi::c_void, len: usize) -> isize;
        fn _exit(status: std::ffi::c_int) -> !;
    }
    // What a panic says Rust has written.
    if !panicked {
        let text = "panic: a child of `fork` came back to Hex; \
                    it has to run another program, or to end\n";
        // SAFETY: the bytes of a text. Not through the standard library, whose
        // lock a thread may have that is not in the child.
        unsafe { write(2, text.as_ptr().cast(), text.len()) };
    }
    // Not by `exit`, which writes the output of the crate that waits: that is
    // the program's to write (D496).
    // SAFETY: a function of the system that ends this process.
    unsafe { _exit(101) }
}

/// Lets a child of `fork` that the crate starts on this thread end by `exit`.
///
/// On macOS that runs the destructors of thread-locals, and the last of Rust
/// gives back the semaphore with which the thread has waited. The child has a
/// copy of the semaphore's name and not the semaphore, and the system ends it
/// for that, with a signal in the place of its status. A thread that Rust
/// starts holds its own handle to the end, so there it is never the last one;
/// but each crate has a standard library of its own, and for it the threads of
/// the program are strange ones. So this holds the handle, and in a child it
/// lets go of nothing (D493).
#[cfg(target_vendor = "apple")]
#[inline(never)]
fn hold_thread() {
    struct Handle(std::mem::ManuallyDrop<std::thread::Thread>);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !in_child() {
                // SAFETY: once, as this is dropped.
                unsafe { std::mem::ManuallyDrop::drop(&mut self.0) };
            }
        }
    }
    std::thread_local! {
        static HANDLE: Handle = Handle(std::mem::ManuallyDrop::new(std::thread::current()));
    }
    let _ = HANDLE.try_with(|_| ());
}

#[cfg(not(target_vendor = "apple"))]
fn hold_thread() {}

/// Has what the crate leaves in its standard output, after the last line
/// that ended, written when the program ends. Each crate has a standard
/// library of its own, and Rust's does this only for a `main` in Rust.
#[inline]
fn write_out_at_end() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    extern "C" {
        fn atexit(work: extern "C" fn()) -> std::ffi::c_int;
    }
    extern "C" fn write_out() {
        // A child of `fork` that ends by `exit`. The output that waits is the
        // program's to write, and in the child macOS ends whoever waits for
        // another thread (D493).
        if in_child() {
            return;
        }
        // On another thread, as one that has not ended may hold the lock of
        // standard output for good: the program ends all the same. Once the
        // lock is had, it takes as long as whoever reads the output does.
        let (tell, told) = std::sync::mpsc::channel();
        let writer = std::thread::Builder::new().spawn(move || {
            let mut out = std::io::stdout().lock();
            let _ = tell.send(());
            let _ = std::io::Write::flush(&mut out);
            let _ = tell.send(());
        });
        if writer.is_ok() && told.recv_timeout(std::time::Duration::from_secs(1)).is_ok() {
            let _ = told.recv();
        }
    }
    ONCE.call_once(|| {
        PROGRAM.store(process_id(), Ordering::Relaxed);
        // SAFETY: a function of the C library that runs `write_out`, which
        // does not unwind, when the program ends.
        unsafe { atexit(write_out) };
        #[cfg(unix)]
        {
            extern "C" {
                fn pthread_atfork(
                    before: Option<extern "C" fn()>,
                    parent: Option<extern "C" fn()>,
                    child: Option<extern "C" fn()>,
                ) -> std::ffi::c_int;
            }
            extern "C" fn this_is_a_child() {
                CHILD.store(true, Ordering::Relaxed);
            }
            // SAFETY: a function of the C library, for one that sets a flag.
            unsafe { pthread_atfork(None, None, Some(this_is_a_child)) };
        }
    });
}

/// Runs `work` on this thread. A panic is recorded as a Hex panic and this
/// returns `None`; the compiled code then unwinds the task.
pub fn guard<R>(work: impl FnOnce() -> R) -> Option<R> {
    hold_thread();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
        Ok(value) => Some(value),
        Err(payload) => {
            came_back(true);
            fail(panic_message(payload));
            None
        }
    }
}

/// Runs `work` as a blocking call of this Hex task. `true` means that it
/// gave nothing: it panicked, and the message is already recorded on this
/// thread, or the task was cancelled before the call began. Either way the
/// compiled code unwinds the task.
///
/// # Safety
///
/// Nothing of the thread may be held over the call, such as a borrow of a
/// `thread_local!`: the task waits for `work`, and may go on in another
/// thread. So only the entry of a blocking export, which holds nothing,
/// calls this (D490).
#[inline(never)]
pub unsafe fn guard_blocking<W: FnOnce() + Send + 'static>(work: W) -> bool {
    unsafe extern "C" fn run<W: FnOnce()>(job: *mut u8) {
        // SAFETY: the job below, which waits for this function.
        let job = unsafe { &mut *job.cast::<Job<W>>() };
        hold_thread();
        let work = job.work.take().expect("the blocking job runs once");
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        if done.is_err() {
            came_back(true);
        }
        job.panicked = done.err().map(panic_message);
    }
    // The compiler takes the address of a `thread_local!` to be one and the
    // same in a function, and the thread may be another after the call. An
    // allocator may have such a thing, and its code may be put in here. So
    // this function does nothing that allocates or frees: the job is on the
    // stack of the task, and what comes after is another function (D491).
    let mut job = Job {
        work: Some(work),
        panicked: None,
    };
    // SAFETY: `run` takes this job, which lives until the call is over.
    let made = unsafe { hex_blocking(run::<W>, (&raw mut job).cast()) };
    gave_nothing(job, made)
}

/// What [`guard_blocking`] runs, and what it said if it panicked.
struct Job<W> {
    work: Option<W>,
    panicked: Option<String>,
}

/// The end of [`guard_blocking`], in the thread that goes on.
#[inline(never)]
fn gave_nothing<W>(job: Job<W>, made: bool) -> bool {
    match job.panicked {
        Some(message) => {
            fail(message);
            true
        }
        // The runtime did not make the call.
        None => !made,
    }
}

fn fail(message: String) {
    unsafe { hex_native_panic(message.as_ptr(), message.len() as u64) };
}

/// What a panic said. What else it carries is dropped here, where a panic in
/// that `Drop` ends nothing.
fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    let message = if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "rust panic".to_string()
    };
    let dropped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(payload)));
    if let Err(another) = dropped {
        // It may do the same again.
        std::mem::forget(another);
    }
    message
}

/// Releases `object`, which the caller owns.
///
/// # Safety
///
/// `object` is a live Hex object returned by [`HexValue::into_abi`] or by
/// an exported entry, and it is not used again.
pub unsafe fn release(object: *mut Header) {
    hex_dec(object);
}

/// Marks `object` and everything it holds as shared.
///
/// # Safety
///
/// `object` is a live Hex object that no other thread can reach yet.
#[cfg(test)]
pub(crate) unsafe fn share(object: *mut Header) {
    hex_share(object);
}

unsafe extern "C" fn drop_slot(object: *mut Header, mode: u64) {
    let slot = fields(object) as *mut *mut Header;
    let payload = ptr::read(slot);
    if payload.is_null() {
        return;
    }
    match mode {
        RELEASE => hex_dec(payload),
        SHARE => hex_share(payload),
        PROMOTE => ptr::write(slot, hex_promote_field(payload)),
        _ => {}
    }
}

unsafe fn read_u64(object: *const Header, offset: usize) -> u64 {
    ptr::read((object as *const u8).add(offset) as *const u64)
}

fn fields(object: *mut Header) -> *mut u8 {
    (object as *mut u8).wrapping_add(FIELDS)
}

/// The bytes of the string in `value`: in its object, or, for a string of
/// at most seven bytes, in the value itself, whose lowest bit is then set
/// and whose next three bits are the length (D131; the layout matches
/// `hex-runtime`).
unsafe fn string_bytes(value: &*mut Header) -> &[u8] {
    let word = *value as usize;
    if word & 1 != 0 {
        let len = (word >> 1) & 7;
        return slice::from_raw_parts((value as *const *mut Header as *const u8).add(1), len);
    }
    let object = *value as *const Header;
    let len = read_u64(object, STRING_LEN) as usize;
    slice::from_raw_parts((object as *const u8).add(STRING_DATA), len)
}

unsafe fn array_len(object: *const Header) -> u64 {
    read_u64(object, ARRAY_LEN)
}

unsafe fn array_data(object: *const Header) -> *mut u8 {
    ptr::read((object as *const u8).add(ARRAY_DATA) as *const *mut u8)
}

/// The text of the string `value`, borrowed for as long as `value`: a
/// string of up to 7 bytes is inside the word itself (D131).
///
/// # Safety
///
/// `value` holds a live Hex string, which is always UTF-8.
pub unsafe fn str_of(value: &*mut Header) -> &str {
    let bytes = string_bytes(value);
    debug_assert!(
        std::str::from_utf8(bytes).is_ok(),
        "a Hex string must be UTF-8"
    );
    std::str::from_utf8_unchecked(bytes)
}

/// The bytes of `value`, borrowed for as long as `value` (D90), which the
/// entry of an export holds in a variable: an export that asks for
/// `&'static [u8]`, to keep it after the call, does not build. An empty
/// buffer is an empty slice.
///
/// # Safety
///
/// `value` holds a live `bytes` value.
pub unsafe fn bytes_of(value: &*mut Header) -> &[u8] {
    let object = *value;
    let len = read_u64(object, BYTES_LEN) as usize;
    if len == 0 {
        return &[];
    }
    let data = ptr::read((object as *const u8).add(BYTES_DATA) as *const *const u8);
    slice::from_raw_parts(data, len)
}

/// An owned byte buffer. Turning it into a Hex value takes the `Vec`'s
/// allocation as it is; reading one back copies, because the caller keeps
/// the Hex value (D90). `&[u8]` is the borrow that does not copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bytes {
    data: Vec<u8>,
}

impl Bytes {
    /// The bytes.
    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }
}

impl From<Vec<u8>> for Bytes {
    fn from(data: Vec<u8>) -> Self {
        Self { data }
    }
}

impl From<Bytes> for Vec<u8> {
    fn from(bytes: Bytes) -> Self {
        bytes.data
    }
}

/// A Hex object with `tag` and `slot_bytes` of payload after it.
///
/// A record uses tag 0. A variant uses the case's index. `drop` releases
/// object fields; numbers and an empty payload pass `None`.
///
/// # Safety
///
/// `slot_bytes` is the size of a Rust type's fields, so adding the header to
/// it does not overflow. `drop`, if given, is for an object of this layout.
pub unsafe fn alloc_tagged(slot_bytes: u64, tag: u64, drop: Option<DropFn>) -> *mut Header {
    alloc_variant(slot_bytes, tag, drop)
}

/// [`alloc_tagged`], always on the heap: for an `#[opaque]` value, whose
/// box an arena's promotion must not copy (D79).
///
/// # Safety
///
/// As [`alloc_tagged`].
pub unsafe fn alloc_heap_tagged(slot_bytes: u64, tag: u64, drop: Option<DropFn>) -> *mut Header {
    unsafe {
        let object = hex_alloc_heap(FIELDS as u64 + slot_bytes, drop);
        ptr::write((object as *mut u8).add(TAG) as *mut u64, tag);
        object
    }
}

/// The tag of `object`.
///
/// # Safety
///
/// `object` is a live variant or record.
pub unsafe fn tag_of(object: *const Header) -> u64 {
    // A constructor without fields is no object: its value holds the tag
    // above the lowest byte, and its lowest bit is set (D132; the layout
    // matches `hex-runtime`).
    let word = object as u64;
    if word & 1 != 0 {
        return word >> 8;
    }
    read_u64(object, TAG)
}

/// The field at `offset` bytes from the first slot.
///
/// # Safety
///
/// `object` is a live object and `offset` is a field of type `T`.
pub unsafe fn read_field<T: HexValue>(object: *mut Header, offset: usize) -> T {
    T::read_elem(fields(object).add(offset))
}

/// Stores `value` at `offset` bytes from the first slot.
///
/// # Safety
///
/// `object` is a live object and `offset` is a field of `value`'s type.
/// An object field stores a new object the container owns.
pub unsafe fn write_field<T: HexValue>(object: *mut Header, offset: usize, value: T) {
    T::write_elem(fields(object).add(offset), value);
}

/// Releases, shares, or promotes the object pointer at `offset`.
///
/// # Safety
///
/// `object` is a live object and `offset` holds an object pointer.
pub unsafe fn field_mode(object: *mut Header, offset: usize, mode: u64) {
    let slot = fields(object).add(offset) as *mut *mut Header;
    let payload = ptr::read(slot);
    if payload.is_null() {
        return;
    }
    match mode {
        RELEASE => hex_dec(payload),
        SHARE => hex_share(payload),
        PROMOTE => ptr::write(slot, hex_promote_field(payload)),
        _ => {}
    }
}

/// The address stored at `offset`.
///
/// # Safety
///
/// `object` is a live object and `offset` holds a pointer.
pub unsafe fn read_ptr(object: *mut Header, offset: usize) -> *mut u8 {
    ptr::read_unaligned(fields(object).add(offset) as *const *mut u8)
}

/// Stores `ptr` at `offset`.
///
/// # Safety
///
/// `object` is a live object and `offset` is a pointer slot.
pub unsafe fn write_ptr(object: *mut Header, offset: usize, ptr: *mut u8) {
    ptr::write_unaligned(fields(object).add(offset) as *mut *mut u8, ptr);
}

fn alloc_variant(slot: u64, tag: u64, drop: Option<DropFn>) -> *mut Header {
    if slot == 0 {
        // A constructor without fields is its value (D132).
        return (tag << 8 | NO_FIELDS) as usize as *mut Header;
    }
    unsafe {
        let object = hex_alloc(FIELDS as u64 + slot, drop);
        ptr::write((object as *mut u8).add(TAG) as *mut u64, tag);
        object
    }
}

/// The `None` of an `Option<T>` whose `T` is an object: the lowest byte
/// `0x21`, and above it how deep `T`'s own such options go (D132; the
/// layout matches `hex-runtime`).
fn bare_none<T: HexValue>() -> u64 {
    T::BARE_OPTIONS << 8 | BARE_NONE
}

fn alloc_payload<T: HexValue>(tag: u64, value: T) -> *mut Header {
    let drop = if T::OBJECT {
        Some(drop_slot as DropFn)
    } else {
        None
    };
    let object = alloc_variant(T::SLOT, tag, drop);
    unsafe { T::write_elem(fields(object), value) };
    object
}

/// An `#[opaque]` value Rust borrows from Hex for one call (D79).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an `#[opaque]` type, so Rust cannot borrow it from Hex",
    label = "take this by value, or mark the type `#[opaque]`",
    note = "only `&str` and `&T` for an `#[opaque]` type `T` are borrowed across the bridge"
)]
///
/// # Safety
///
/// Only for the macro `#[opaque]` to implement: Hex code and the runtime
/// read and release the value as its layout says.
pub unsafe trait HexOpaque: Sized + Send + Sync {
    /// # Safety
    ///
    /// `value` holds a live Hex value of this type, which the caller keeps
    /// for as long as the reference is used. The reference lives no longer
    /// than `value`, as in [`bytes_of`].
    unsafe fn borrow(value: &*mut Header) -> &Self;
}

/// Runs the `Drop` of an opaque value. A panic there cannot unwind into
/// the runtime, which releases objects from C; it ends the program as a
/// panic in `main` does (status 101).
pub fn drop_guarded<T>(value: Box<T>, type_name: &str) {
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(value)));
    came_back(done.is_err());
    if let Err(payload) = done {
        let message = panic_message(payload);
        let message = format!("{message} (in the `Drop` of `{type_name}`)");
        // SAFETY: the bytes of a string that lives until the program ends.
        unsafe { hex_native_drop_panic(message.as_ptr(), message.len() as u64) }
    }
}

/// A Rust value that can cross into Hex.
///
/// Object values are copied. `from_abi` borrows a Hex value the caller
/// still owns; `into_abi` gives back a new value the caller owns.
///
/// # Safety
///
/// Only for the macros to implement: Hex code reads what `into_abi` and
/// `write_elem` give as the Hex type that `SHAPE` stands for.
pub unsafe trait HexValue: Sized {
    type Abi;

    /// `true` when [`Abi`](Self::Abi) is a pointer to a heap object.
    const OBJECT: bool;
    /// The width of one array element.
    const ELEM: u64;
    /// The width of one variant slot. Wider than [`ELEM`](Self::ELEM) for
    /// a number narrower than 8 bytes, and 16 for a 128-bit number.
    const SLOT: u64;
    /// `true` when the value holds an `#[opaque]` one, which Hex keeps:
    /// Rust only borrows it, as `&T` (D79), so it is never an argument by
    /// value.
    const HOLDS_OPAQUE: bool = false;
    /// How many `option`s deep the type is that are what they hold: an
    /// `Option` of an object type is one deeper than that type, any other
    /// type 0. It tells the `None`s of nested options apart (D132; as the
    /// compiler counts it).
    const BARE_OPTIONS: u64 = 0;
    /// Which type this is, as [`shape`] of the name `hex build` reads in
    /// the source and of its arguments. `hex build` tells Hex the types of
    /// an export from the text of the crate, where a name may stand for
    /// another type (`type String = Vec<u8>`, `use a::B as C`): the macros
    /// compare this with the name, so such a crate does not build.
    const SHAPE: u64;

    /// # Safety
    ///
    /// `value` is a live Hex value of this type. An object is borrowed,
    /// not released.
    unsafe fn from_abi(value: Self::Abi) -> Self;

    fn into_abi(self) -> Self::Abi;

    /// # Safety
    ///
    /// `ptr` points at a readable element or slot of this type.
    unsafe fn read_elem(ptr: *const u8) -> Self;

    /// # Safety
    ///
    /// `ptr` points at writable memory of at least [`ELEM`](Self::ELEM)
    /// bytes. An object element stores a new object the container owns.
    unsafe fn write_elem(ptr: *mut u8, value: Self);
}

/// A number for the type written `name` with the arguments whose shapes are
/// `args` ([`HexValue::SHAPE`]): FNV-1a over them.
pub const fn shape(name: &str, args: &[u64]) -> u64 {
    const fn add(hash: u64, byte: u8) -> u64 {
        (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3)
    }
    let mut hash = 0xcbf2_9ce4_8422_2325;
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        hash = add(hash, bytes[i]);
        i += 1;
    }
    let mut i = 0;
    while i < args.len() {
        // A byte no name has: an argument is not more of the name.
        hash = add(hash, 0xff);
        let arg = args[i].to_le_bytes();
        let mut k = 0;
        while k < arg.len() {
            hash = add(hash, arg[k]);
            k += 1;
        }
        i += 1;
    }
    hash
}

/// The shape a type written `Bytes` has: [`Bytes`], or the type `own` that
/// the crate declares with that name. 0, no type's, when it is neither.
pub const fn bytes_shape(found: u64, own: &str) -> u64 {
    if found == shape("Bytes", &[]) || found == shape(own, &[]) {
        found
    } else {
        0
    }
}

macro_rules! number {
    ($ty:ty, $elem:expr, $slot:expr) => {
        unsafe impl HexValue for $ty {
            type Abi = $ty;
            const SHAPE: u64 = shape(stringify!($ty), &[]);
            const OBJECT: bool = false;
            const ELEM: u64 = $elem;
            const SLOT: u64 = $slot;

            unsafe fn from_abi(value: $ty) -> Self {
                value
            }

            fn into_abi(self) -> $ty {
                self
            }

            unsafe fn read_elem(ptr: *const u8) -> Self {
                ptr::read_unaligned(ptr as *const $ty)
            }

            unsafe fn write_elem(ptr: *mut u8, value: Self) {
                ptr::write_unaligned(ptr as *mut $ty, value);
            }
        }
    };
}

number!(i8, 1, 8);
number!(i16, 2, 8);
number!(i32, 4, 8);
number!(i64, 8, 8);
number!(i128, 16, 16);
number!(u8, 1, 8);
number!(u16, 2, 8);
number!(u32, 4, 8);
number!(u64, 8, 8);
number!(u128, 16, 16);
number!(f32, 4, 8);
number!(f64, 8, 8);

unsafe impl HexValue for String {
    type Abi = *mut Header;
    const SHAPE: u64 = shape("String", &[]);
    const OBJECT: bool = true;
    const ELEM: u64 = 8;
    const SLOT: u64 = 8;

    unsafe fn from_abi(value: *mut Header) -> Self {
        match std::str::from_utf8(string_bytes(&value)) {
            Ok(text) => text.to_string(),
            Err(_) => panic!("a Hex string must be UTF-8"),
        }
    }

    fn into_abi(self) -> *mut Header {
        unsafe { hex_string_new(self.as_ptr(), self.len() as u64) }
    }

    unsafe fn read_elem(ptr: *const u8) -> Self {
        read_object::<Self>(ptr)
    }

    unsafe fn write_elem(ptr: *mut u8, value: Self) {
        write_object(ptr, value);
    }
}

/// Frees the allocation of a [`Bytes`] that Hex took over, in the crate that
/// made it: the runtime may have another allocator.
unsafe extern "C" fn free_vec(ptr: *mut u8, cap: u64) {
    drop(unsafe { Vec::from_raw_parts(ptr, 0, cap as usize) });
}

/// `data` with less room than it is long: a buffer of 64 KB with one line
/// in it would be kept whole for as long as the program keeps the line
/// (D486). What a `Vec` grew by is less, and is left alone.
fn without_much_room(mut data: Vec<u8>) -> Vec<u8> {
    if data.capacity() > 2 * data.len() + 64 {
        data.shrink_to_fit();
    }
    data
}

unsafe impl HexValue for Bytes {
    type Abi = *mut Header;
    const SHAPE: u64 = shape("Bytes", &[]);
    const OBJECT: bool = true;
    const ELEM: u64 = 8;
    const SLOT: u64 = 8;

    unsafe fn from_abi(value: *mut Header) -> Self {
        Self {
            data: bytes_of(&value).to_vec(),
        }
    }

    fn into_abi(self) -> *mut Header {
        let mut data = without_much_room(self.data);
        let ptr = data.as_mut_ptr();
        let len = data.len() as u64;
        let cap = data.capacity() as u64;
        std::mem::forget(data);
        unsafe { hex_bytes_take(ptr, len, cap, free_vec) }
    }

    unsafe fn read_elem(ptr: *const u8) -> Self {
        read_object::<Self>(ptr)
    }

    unsafe fn write_elem(ptr: *mut u8, value: Self) {
        write_object(ptr, value);
    }
}

unsafe impl<T: HexValue> HexValue for Vec<T> {
    const SHAPE: u64 = shape("Vec", &[T::SHAPE]);
    const HOLDS_OPAQUE: bool = T::HOLDS_OPAQUE;
    type Abi = *mut Header;
    const OBJECT: bool = true;
    const ELEM: u64 = 8;
    const SLOT: u64 = 8;

    unsafe fn from_abi(value: *mut Header) -> Self {
        let count = array_len(value) as usize;
        let stride = T::ELEM as usize;
        let data = array_data(value);
        let mut items = Vec::with_capacity(count);
        for index in 0..count {
            items.push(T::read_elem(data.add(index * stride)));
        }
        items
    }

    fn into_abi(self) -> *mut Header {
        let count = self.len();
        let object = unsafe { hex_array_new(count as u64, T::ELEM, T::OBJECT) };
        if count == 0 {
            return object;
        }
        unsafe {
            let data = array_data(object);
            let stride = T::ELEM as usize;
            for (index, item) in self.into_iter().enumerate() {
                T::write_elem(data.add(index * stride), item);
            }
        }
        object
    }

    unsafe fn read_elem(ptr: *const u8) -> Self {
        read_object::<Self>(ptr)
    }

    unsafe fn write_elem(ptr: *mut u8, value: Self) {
        write_object(ptr, value);
    }
}

unsafe impl<T: HexValue> HexValue for Option<T> {
    const SHAPE: u64 = shape("Option", &[T::SHAPE]);
    const HOLDS_OPAQUE: bool = T::HOLDS_OPAQUE;
    type Abi = *mut Header;
    const OBJECT: bool = true;
    const ELEM: u64 = 8;
    const SLOT: u64 = 8;
    const BARE_OPTIONS: u64 = if T::OBJECT { T::BARE_OPTIONS + 1 } else { 0 };

    unsafe fn from_abi(value: *mut Header) -> Self {
        if T::OBJECT {
            // An option of an object is what it holds, or the `None` of
            // its depth, which is no object (D132).
            if value as u64 == bare_none::<T>() {
                return None;
            }
            return Some(T::read_elem(&value as *const *mut Header as *const u8));
        }
        match tag_of(value) {
            TAG_FIRST => None,
            TAG_SECOND => Some(T::read_elem(fields(value))),
            tag => panic!("option tag {tag} is not 0 (None) or 1 (Some)"),
        }
    }

    fn into_abi(self) -> *mut Header {
        match self {
            None if T::OBJECT => bare_none::<T>() as usize as *mut Header,
            Some(value) if T::OBJECT => {
                let mut held: *mut Header = ptr::null_mut();
                // SAFETY: a slot of 8 bytes, which an object's element is.
                unsafe { T::write_elem(&mut held as *mut *mut Header as *mut u8, value) };
                held
            }
            None => alloc_variant(0, TAG_FIRST, None),
            Some(value) => alloc_payload(TAG_SECOND, value),
        }
    }

    unsafe fn read_elem(ptr: *const u8) -> Self {
        read_object::<Self>(ptr)
    }

    unsafe fn write_elem(ptr: *mut u8, value: Self) {
        write_object(ptr, value);
    }
}

unsafe impl<T: HexValue, E: HexValue> HexValue for Result<T, E> {
    const SHAPE: u64 = shape("Result", &[T::SHAPE, E::SHAPE]);
    const HOLDS_OPAQUE: bool = T::HOLDS_OPAQUE || E::HOLDS_OPAQUE;
    type Abi = *mut Header;
    const OBJECT: bool = true;
    const ELEM: u64 = 8;
    const SLOT: u64 = 8;

    unsafe fn from_abi(value: *mut Header) -> Self {
        match tag_of(value) {
            TAG_FIRST => Ok(T::read_elem(fields(value))),
            TAG_SECOND => Err(E::read_elem(fields(value))),
            tag => panic!("result tag {tag} is not 0 (Ok) or 1 (Error)"),
        }
    }

    fn into_abi(self) -> *mut Header {
        match self {
            Ok(value) => alloc_payload(TAG_FIRST, value),
            Err(value) => alloc_payload(TAG_SECOND, value),
        }
    }

    unsafe fn read_elem(ptr: *const u8) -> Self {
        read_object::<Self>(ptr)
    }

    unsafe fn write_elem(ptr: *mut u8, value: Self) {
        write_object(ptr, value);
    }
}

unsafe fn read_object<T: HexValue<Abi = *mut Header>>(ptr: *const u8) -> T {
    T::from_abi(ptr::read_unaligned(ptr as *const *mut Header))
}

unsafe fn write_object<T: HexValue<Abi = *mut Header>>(ptr: *mut u8, value: T) {
    ptr::write_unaligned(ptr as *mut *mut Header, value.into_abi());
}

#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // Live objects are counted only when asked, before the first is made.
    hex_runtime::object::count_live_objects();
    LOCK.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        test_lock()
    }

    fn live() -> i64 {
        hex_runtime::object::live_objects()
    }

    fn word<T>(value: T)
    where
        T: HexValue + Copy + PartialEq + std::fmt::Debug,
    {
        let before = live();
        let back = unsafe { T::from_abi(value.into_abi()) };
        assert_eq!(back, value);
        assert_eq!(live(), before);
    }

    fn object<T>(value: T)
    where
        T: HexValue<Abi = *mut Header> + Clone + PartialEq + std::fmt::Debug,
    {
        let before = live();
        let abi = value.clone().into_abi();
        let back = unsafe { T::from_abi(abi) };
        unsafe { release(abi) };
        assert_eq!(back, value);
        assert_eq!(live(), before, "{value:?}");
    }

    #[test]
    fn header_matches_the_runtime() {
        assert_eq!(HEADER, hex_runtime::object::HEADER_SIZE);
        assert_eq!(HEADER, 24);
        assert_eq!(
            std::mem::offset_of!(Header, drop),
            std::mem::offset_of!(hex_runtime::object::Header, drop)
        );
        assert_eq!(STRING_DATA, hex_runtime::string::STRING_DATA);
        assert_eq!(ARRAY_LEN, hex_runtime::array::LEN);
        assert_eq!(ARRAY_DATA, hex_runtime::array::DATA);
        assert_eq!(BYTES_LEN, hex_runtime::bytes::LEN);
        assert_eq!(BYTES_DATA, hex_runtime::bytes::DATA);
        assert_eq!(RELEASE, hex_runtime::object::RELEASE);
        assert_eq!(SHARE, hex_runtime::object::SHARE);
        assert_eq!(PROMOTE, hex_runtime::object::PROMOTE);
    }

    #[test]
    fn numbers_round_trip() {
        let _lock = lock();
        word(0i8);
        word(i8::MIN);
        word(i8::MAX);
        word(i16::MIN);
        word(i32::MIN);
        word(i64::MIN);
        word(i128::MIN);
        word(i128::MAX);
        word(0u8);
        word(u8::MAX);
        word(u16::MAX);
        word(u32::MAX);
        word(u64::MAX);
        word(u128::MAX);
        for value in [
            0.0f32,
            -0.0,
            1.5,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ] {
            let back = unsafe { f32::from_abi(value.into_abi()) };
            assert_eq!(back.to_bits(), value.to_bits());
        }
        for value in [
            0.0f64,
            -0.0,
            1.5,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ] {
            let back = unsafe { f64::from_abi(value.into_abi()) };
            assert_eq!(back.to_bits(), value.to_bits());
        }
    }

    #[test]
    fn strings_and_collections_round_trip_without_leaks() {
        let _lock = lock();
        let before = live();
        object(String::new());
        object(String::from("héllo"));
        object(String::from("a\0b"));
        object(Vec::<u8>::new());
        object(vec![0u8, 1, 255]);
        object(vec![i32::MIN, 0, i32::MAX]);
        object(vec![i64::MIN, i64::MAX]);
        object(vec![i128::MIN, i128::MAX]);
        object(vec![u16::MAX]);
        object(vec![
            String::new(),
            String::from("one"),
            String::from("two"),
        ]);
        object(None::<i32>);
        object(Some(i32::MIN));
        object(Some(i128::MIN));
        object(None::<String>);
        object(Some(String::from("yes")));
        object(Ok::<i32, String>(7));
        object(Err::<i32, String>(String::from("no")));
        object(Ok::<String, String>(String::from("ok")));
        object(Err::<String, String>(String::from("err")));
        object(Some(vec![Ok::<String, i32>(String::from("a")), Err(3)]));
        object(vec![None::<String>, Some(String::from("b"))]);
        object(Ok::<Vec<u8>, String>(vec![9, 8, 7]));
        object(Err::<Vec<u8>, String>(String::from("width")));
        let nan = Some(f64::NAN);
        let abi = nan.into_abi();
        let back = unsafe { Option::<f64>::from_abi(abi) };
        unsafe { release(abi) };
        assert_eq!(back.unwrap().to_bits(), f64::NAN.to_bits());
        assert_eq!(live(), before);
    }

    #[test]
    fn copies_do_not_alias_and_tags_match_the_compiler() {
        let _lock = lock();
        let before = live();
        // Longer than a string held in its value (D131), so it is an object.
        let text = String::from("hello there").into_abi();
        let copied = unsafe { String::from_abi(text) };
        unsafe {
            *((text as *mut u8).add(STRING_DATA)) = b'H';
        }
        assert_eq!(copied, "hello there");
        unsafe { release(text) };

        let bytes = vec![1u8, 2, 3].into_abi();
        let copied = unsafe { Vec::<u8>::from_abi(bytes) };
        unsafe {
            *array_data(bytes) = 9;
            assert_eq!(
                ptr::read((bytes as *const u8).add(ARRAY_ELEM) as *const u32),
                1
            );
            assert_eq!(
                ptr::read((bytes as *const u8).add(ARRAY_OBJECTS) as *const u32),
                0
            );
        }
        assert_eq!(copied, vec![1, 2, 3]);
        unsafe { release(bytes) };

        let strings = vec![String::from("ab")].into_abi();
        unsafe {
            assert_eq!(
                ptr::read((strings as *const u8).add(ARRAY_ELEM) as *const u32),
                8
            );
            assert_eq!(
                ptr::read((strings as *const u8).add(ARRAY_OBJECTS) as *const u32),
                1
            );
            release(strings);
        }

        let none = None::<i32>.into_abi();
        let some = Some(7i32).into_abi();
        let wide = Some(i128::MIN).into_abi();
        let held = Some(String::from("held as it is")).into_abi();
        let absent = None::<String>.into_abi();
        let nested = Some(None::<String>).into_abi();
        unsafe {
            // No fields: the value itself, and no object (D132).
            assert_eq!(tag_of(none), TAG_FIRST);
            assert_eq!(none as u64, hex_runtime::object::no_fields(TAG_FIRST));
            assert_eq!(read_u64(some, TAG), TAG_SECOND);
            assert_eq!(read_u64(some, 8), (FIELDS + 8) as u64);
            assert_eq!(ptr::read_unaligned(fields(some) as *const i32), 7);
            assert_eq!(read_u64(some, 16), 0);
            assert_eq!(read_u64(wide, 8), (FIELDS + 16) as u64);
            assert_eq!(ptr::read_unaligned(fields(wide) as *const i128), i128::MIN);
            // An option of an object is what it holds, and its `None` a
            // value of its depth, no object (D132).
            assert_eq!(String::from_abi(held), "held as it is");
            assert_eq!(
                Option::<String>::from_abi(held).as_deref(),
                Some("held as it is")
            );
            assert_eq!(absent as u64, hex_runtime::object::bare_none(0));
            assert_eq!(Option::<String>::from_abi(absent), None);
            assert_eq!(nested as u64, hex_runtime::object::bare_none(0));
            assert_eq!(
                Option::<Option<String>>::from_abi(nested),
                Some(None::<String>)
            );
            let outer = None::<Option<String>>.into_abi();
            assert_eq!(outer as u64, hex_runtime::object::bare_none(1));
            assert_eq!(Option::<Option<String>>::from_abi(outer), None);
            release(none);
            release(some);
            release(wide);
            release(held);
        }

        let err = Result::<i32, String>::Err(String::from("no")).into_abi();
        let ok = Result::<String, i32>::Ok(String::from("yes")).into_abi();
        unsafe {
            assert_eq!(read_u64(err, TAG), TAG_SECOND);
            assert_eq!(tag_of(ok), TAG_FIRST);
            share(ok);
            release(err);
            release(ok);
        }
        assert_eq!(live(), before);
    }

    #[test]
    fn bytes_cross_without_the_room_they_do_not_use() {
        let mut read = Vec::with_capacity(64 * 1024);
        read.extend_from_slice(b"one line");
        let read = without_much_room(read);
        assert_eq!((read.as_slice(), read.capacity()), (&b"one line"[..], 8));
        // What is mostly used moves as it is.
        let mut whole = Vec::with_capacity(1000);
        whole.resize(600, 1);
        let at = whole.as_ptr();
        let same = without_much_room(whole);
        assert_eq!(same.as_ptr(), at);
    }

    #[test]
    fn bytes_cross_without_a_copy() {
        let _lock = lock();
        let before = live();
        let mut data = vec![1u8, 2, 3, 4];
        let ptr = data.as_mut_ptr();
        let object = Bytes::from(data).into_abi();
        let view = unsafe { bytes_of(&object) };
        assert_eq!(view.as_ptr(), ptr);
        assert_eq!(view, &[1, 2, 3, 4]);
        let back = unsafe { Bytes::from_abi(object) };
        assert_eq!(back.as_slice(), &[1, 2, 3, 4]);
        // Reading it back copied; the Hex value still owns the original.
        assert_eq!(unsafe { bytes_of(&object) }.as_ptr(), ptr);
        unsafe { release(object) };
        let empty = Bytes::from(Vec::new()).into_abi();
        assert!(unsafe { bytes_of(&empty) }.is_empty());
        unsafe { release(empty) };
        assert_eq!(live(), before);
    }
}
