//! The library of a `[native]` crate keeps its names to itself (D472).
//!
//! A linker knows what is in a static library by its name alone, and takes
//! the first of a name that it finds. So of two crates that each have a C
//! function `parse`, a version of SQLite, or an allocator for their Rust
//! code, one would run with what is the other's, and with the runtime's own
//! SQLite and mimalloc it is the same. None of that is a type error to a
//! linker, and all of it is wrong memory while the program runs.
//!
//! So `hex build` links the objects of each library with other names: every
//! name that an object of the library defines gets a suffix of that library,
//! in all of its objects, but for the functions that Hex calls
//! (`hex_export_...`). A name that none of them defines is one of the
//! runtime or of the system, and stays.
//!
//! A linker goes by more names than those of functions and data:
//!
//! - It gathers the sections of one name, and tells their start and their
//!   end to code that asks ([`Object::gathered`]): a table to which every
//!   file adds. Such a section is the library's too. The Rust code that adds
//!   to one is linked though nothing asks for it by name, as in a program
//!   that rustc links ([`Object::adds`]).
//! - On Linux it keeps one group of sections of each name, as C++ writes the
//!   same template in many files ([`Is::Group`]).
//!
//! Some things are the whole program's and stay so:
//!
//! - A library that has a `malloc` of its own replaces the C library's,
//!   which gives out memory that the crate frees ([`shared`]).
//! - On macOS mimalloc 3 keeps its state for a thread in a fixed place, so
//!   there is one in a program: the runtime's.
//! - SQLite guards a file by locks that are the process's, and two of it
//!   undo each other's. So there is one, the runtime's, unless the crate
//!   asks its own for more than that has ([`without_sqlite`]). A crate opens
//!   its databases there with a function of its own ([`SQLITE`]).
//! - The environment. Rust's standard library has a lock for it, of which
//!   each crate has one, so what sets a variable is a function of the
//!   runtime that needs none ([`SYSTEM`]).
//! - What is open. A child that is started while another thread makes a pipe
//!   has it too, so crates start theirs with functions of the runtime, which
//!   makes none meanwhile ([`SYSTEM`]).
//! - A program for macOS has at most three functions that find what to run
//!   when a panic unwinds; Rust's is the same in every version of it
//!   ([`PERSONALITY`]).
//!
//! The code of an object does not know the names, only the numbers of its
//! symbols, so only the tables of the names are written again, at the end of
//! the object. The linker gets the objects that the program needs, and no
//! archive: which ones those are is found here as a linker finds it, from
//! the names that are asked for.

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::ops::Range;

use object::read::archive::ArchiveFile;
use object::read::coff::CoffHeader;
use object::FileKind;

/// The start of the names of the functions that Hex calls.
const EXPORT: &[u8] = b"hex_export_";

/// The functions of the runtime that `hex-ffi` calls, from inside the
/// library of the crate.
const RUNTIME: [&str; 13] = [
    "hex_alloc",
    "hex_alloc_heap",
    "hex_dec",
    "hex_string_new",
    "hex_array_new",
    "hex_bytes_take",
    "hex_share",
    "hex_promote_field",
    "hex_native_panic",
    "hex_native_drop_panic",
    "hex_native_placeholder",
    "hex_native_ready",
    "hex_blocking",
];

/// The functions of the C library that change the environment, and those of
/// the runtime in their place, which never free what another thread may be
/// reading; and those that start a child (D491). On Windows the system has a
/// lock of its own, and a child has what it is given.
const SYSTEM: [(&str, &str); 6] = [
    ("setenv", "hex_setenv"),
    ("unsetenv", "hex_unsetenv"),
    ("putenv", "hex_putenv"),
    ("posix_spawn", "hex_posix_spawn"),
    ("posix_spawnp", "hex_posix_spawnp"),
    ("fork", "hex_fork"),
];

/// What a crate that uses the runtime's SQLite calls instead, with its number
/// at the end where there is one ([`own_objects`]): it has databases in
/// memory of its own (`crates/hex-runtime/src/sqlite_shared.rs`).
const SQLITE: [(&str, &str); 3] = [
    ("sqlite3_open", "hex_sqlite3_open_#"),
    ("sqlite3_open_v2", "hex_sqlite3_open_v2_#"),
    ("hex_native_ready", "hex_native_ready_sqlite"),
];

/// How many crates the runtime has such functions for.
const SQLITE_CRATES: usize = 16;

/// The functions that give out memory in C and free it.
const MALLOC: [&str; 14] = [
    "malloc",
    "calloc",
    "realloc",
    "free",
    "cfree",
    "reallocf",
    "reallocarray",
    "posix_memalign",
    "aligned_alloc",
    "memalign",
    "valloc",
    "pvalloc",
    "malloc_size",
    "malloc_usable_size",
];

/// The same in C++, and what they are called there.
const NEW: [(&[u8], &str); 4] = [
    (b"_Znw", "operator new"),
    (b"_Zna", "operator new[]"),
    (b"_Zdl", "operator delete"),
    (b"_Zda", "operator delete[]"),
];

/// What those that a library may have in place of the standard's take after
/// their first argument: others are functions of its own (D505).
const NEW_TAKES: [&[u8]; 4] = [
    b"St11align_val_t",
    b"RKSt9nothrow_t",
    // Apple's and LLVM's.
    b"St19__type_descriptor_t",
    b"12__hot_cold_t",
];

/// The function that finds what to run when a panic unwinds (D379). In an
/// object for macOS it gives way to the runtime's, which does the same.
const PERSONALITY: &[u8] = b"rust_eh_personality";

/// The function `name`, as C has it, as people know it, if it is the whole
/// program's also when a library defines it.
fn shared(name: &[u8]) -> Option<&'static str> {
    let new = |(new, shown): &(&[u8], &'static str)| {
        let takes = name.strip_prefix(*new)?;
        // The size, which a `delete` may have after the address.
        let size = |takes: &[u8]| matches!(takes.first(), Some(b'm' | b'j' | b'y'));
        let mut takes = match takes.strip_prefix(b"Pv") {
            Some(takes) if shown.contains("delete") => &takes[usize::from(size(takes))..],
            None if shown.contains("new") && size(takes) => &takes[1..],
            _ => return None,
        };
        while let Some(rest) = NEW_TAKES.iter().find_map(|one| takes.strip_prefix(*one)) {
            takes = rest;
        }
        takes.is_empty().then_some(*shown)
    };
    (MALLOC.iter().find(|m| m.as_bytes() == name).copied()).or_else(|| NEW.iter().find_map(new))
}

/// The names of the native functions that the objects `program` call.
pub(crate) fn called(program: &[Vec<u8>]) -> Result<HashSet<Vec<u8>>, String> {
    let mut found = HashSet::new();
    for data in program {
        let Some(object) = Object::read(data)? else {
            continue;
        };
        for symbol in &object.symbols {
            if symbol.is == Is::Used && object.plain(symbol.name).starts_with(EXPORT) {
                found.insert(symbol.name.to_vec());
            }
        }
    }
    Ok(found)
}

/// The names of SQLite's functions in the library `archive`.
pub(crate) fn sqlite_functions(archive: &[u8]) -> Result<HashSet<Vec<u8>>, String> {
    let said = |e: object::Error| e.to_string();
    let mut found = HashSet::new();
    for member in ArchiveFile::parse(archive).map_err(said)?.members() {
        let data = (member.and_then(|member| member.data(archive))).map_err(said)?;
        let Some(object) = Object::read(data)? else {
            continue;
        };
        let names = object.symbols.iter().filter(|s| s.is == Is::Defined);
        found.extend(
            names
                .map(|s| s.name)
                .filter(|name| object.plain(name).starts_with(b"sqlite3"))
                .map(<[u8]>::to_vec),
        );
    }
    Ok(found)
}

/// The objects of the library `archive` that the functions `called` need,
/// in which every name of the library's own ends in `.hex` and `number`, that
/// of the library. `sqlite` gives the functions that the runtime's SQLite
/// has.
pub(crate) fn own_objects(
    archive: &[u8],
    called: &HashSet<Vec<u8>>,
    number: usize,
    sqlite: impl FnOnce() -> Result<HashSet<Vec<u8>>, String>,
) -> Result<Own, String> {
    let said = |e: object::Error| e.to_string();
    let suffix = &format!(".hex{number}");
    let mut objects = Vec::new();
    let mut imports = Vec::new();
    for member in ArchiveFile::parse(archive).map_err(said)?.members() {
        let member = member.map_err(said)?;
        let data = member.data(archive).map_err(said)?;
        if data.starts_with(b"BC\xc0\xde") || data.starts_with(&0x0B17_C0DE_u32.to_le_bytes()) {
            return Err(format!(
                "`{}` in it is no machine code but LLVM's own, as `-flto` makes of C and \
                 `-C linker-plugin-lto` of Rust; build it without",
                String::from_utf8_lossy(member.name())
            ));
        }
        // Not only objects: rustc puts its metadata in an archive too.
        if let Some(names) = imported(data)? {
            imports.push((names, data));
        } else if let Some(mut object) = Object::read(data)? {
            object.rust = (member.name().windows(7)).any(|end| end == b".rcgu.o");
            if !object.is_mimalloc_for_macos() {
                objects.push(object);
            }
        }
    }
    without_sqlite(&mut objects, sqlite)?;
    let owner = owners(&objects)?;
    // The sections whose start or end some object asks for.
    let mut gathered = HashSet::new();
    for object in &objects {
        let used = object.symbols.iter().filter(|s| s.is == Is::Used);
        let asked = used.filter(|s| !owner.contains_key(s.name));
        gathered.extend(asked.filter_map(|s| object.gathered(s.name).map(|(_, section)| section)));
    }
    let taken = taken(&objects, &owner, called, &gathered);
    let taken: Vec<&Object> = (objects.iter().zip(taken))
        .filter_map(|(object, taken)| taken.then_some(object))
        .collect();
    let on_windows = |object: &Object| matches!(object.table, Table::Coff { .. });
    let uses = |of: &str| {
        taken.iter().any(|object| {
            let used = object.symbols.iter().filter(|s| s.is == Is::Used);
            used.filter(|s| !owner.contains_key(s.name))
                .any(|s| object.plain(s.name).starts_with(of.as_bytes()))
        })
    };
    let sqlite = uses("sqlite3_");
    if sqlite && number >= SQLITE_CRATES {
        return Err(format!(
            "it uses SQLite, which only the first {SQLITE_CRATES} native crates of a program can"
        ));
    }
    let symbol = |object: &Object, symbol: &Symbol| {
        let (name, plain) = (symbol.name, object.plain(symbol.name));
        if symbol.is == Is::Group || owner.contains_key(name) {
            let one = plain.starts_with(EXPORT)
                || shared(plain).is_some()
                || object.is_for_macos() && plain == PERSONALITY;
            // A name for Linux may have a version, which stays at its end.
            let (name, version) = name.split_at(object.base(name).len());
            return (!one).then(|| [name, suffix.as_bytes(), version].concat());
        }
        if let Some((before, section)) = object.gathered(name) {
            let own = object.own_section(&section, suffix, &gathered);
            // A segment alone has no section after its `$`.
            let own = own.strip_suffix(b"$").unwrap_or(&own);
            return Some([before, own].concat());
        }
        let instead =
            (SYSTEM.iter().filter(|_| !on_windows(object))).chain(SQLITE.iter().filter(|_| sqlite));
        let (_, ours) = instead.into_iter().find(|(c, _)| c.as_bytes() == plain)?;
        let ours = ours.replace('#', &number.to_string());
        Some([&name[..name.len() - plain.len()], ours.as_bytes()].concat())
    };
    let section = |object: &Object, section: &[u8]| {
        let own = object.own_section(section, suffix, &gathered);
        (own != section).then_some(own)
    };
    let strong = taken.iter().flat_map(|object| {
        let defined = object
            .symbols
            .iter()
            .filter(|s| s.is == Is::Defined && !s.weak);
        defined.filter_map(|s| shared(object.plain(s.name)))
    });
    Ok(Own {
        shared: strong.collect(),
        lacks: (called
            .iter()
            .filter(|name| !owner.contains_key(name.as_slice())))
        .cloned()
        .collect(),
        by_name: uses("getsect") || uses("getseg"),
        sections: (taken.iter().flat_map(|object| object.sections.iter()))
            .filter(|(name, _)| !is_compilers(name))
            .map(|(name, _)| String::from_utf8_lossy(name).replace('$', ","))
            .collect(),
        objects: (taken.iter())
            .map(|object| object.renamed(|s| symbol(object, s), |s| section(object, s)))
            .collect(),
        imports: (!imports.is_empty()).then(|| archive_of_imports(&imports)),
    })
}

/// What a program links of the library of a native crate.
#[derive(Debug)]
pub(crate) struct Own {
    pub(crate) objects: Vec<Vec<u8>>,
    /// The functions it has for the whole program, such as `malloc`.
    pub(crate) shared: BTreeSet<&'static str>,
    /// The functions that Hex calls and this library does not have.
    lacks: HashSet<Vec<u8>>,
    /// Whether it asks macOS for sections by their names while it runs.
    pub(crate) by_name: bool,
    /// Its sections on macOS that no compiler writes: `__DATA,plugs`.
    pub(crate) sections: BTreeSet<String>,
    /// A library of what stands for the functions of Windows it calls.
    pub(crate) imports: Option<Vec<u8>>,
}

/// A function of a native crate that the program calls and none of the
/// libraries has, as it is in the name of its symbol; the runtime's own are
/// not in them.
pub(crate) fn missing<'a>(
    called: &HashSet<Vec<u8>>,
    libraries: impl Iterator<Item = &'a Own> + Clone,
) -> Option<String> {
    let mut names = (called.iter())
        .filter(|name| libraries.clone().all(|own| own.lacks.contains(*name)))
        .map(|name| String::from_utf8_lossy(name))
        .map(|name| name[name.find("hex_export_").unwrap_or(0) + EXPORT.len()..].to_string())
        .filter(|name| !name.starts_with("hex_runtime_"))
        .collect::<Vec<_>>();
    names.sort_unstable();
    names.into_iter().next()
}

/// The names in the member `data` of a library, if that stands for a function
/// of a DLL: it is part of one table with the others of its library, which a
/// linker finds by the archive that they are in.
fn imported(data: &[u8]) -> Result<Option<Vec<Vec<u8>>>, String> {
    use object::read::coff::ImportFile;

    match FileKind::parse(data) {
        Ok(FileKind::CoffImport) => {
            let file = ImportFile::parse(data).map_err(|e| e.to_string())?;
            let name = file.symbol().to_vec();
            Ok(Some(vec![[b"__imp_", name.as_slice()].concat(), name]))
        }
        Ok(FileKind::Coff | FileKind::CoffBig) => {
            let object = Object::read(data)?;
            Ok(object.filter(Object::is_import).map(|object| {
                let defined = object.symbols.iter().filter(|s| s.is != Is::Used);
                defined.map(|s| s.name.to_vec()).collect()
            }))
        }
        _ => Ok(None),
    }
}

/// A library of `members`, each with the names in it, and the list of these
/// that a linker looks in.
fn archive_of_imports(members: &[(Vec<Vec<u8>>, &[u8])]) -> Vec<u8> {
    let put = |out: &mut Vec<u8>, name: &str, data: &[u8]| {
        // Its name, date, owner, group, mode and size.
        let size = data.len();
        out.extend(format!("{name:<16}{:<12}{:<6}{:<6}{:<8}{size:<10}`\n", 0, 0, 0, 644).bytes());
        out.extend(data);
        out.resize(out.len().next_multiple_of(2), b'\n');
    };
    let names: usize = members
        .iter()
        .flat_map(|(names, _)| names)
        .map(Vec::len)
        .sum();
    let count = members.iter().map(|(names, _)| names.len()).sum::<usize>();
    // The mark of an archive, the list's header, and the list.
    let list = 4 + 4 * count + names + count;
    let mut at = 8 + 60 + list.next_multiple_of(2);
    let mut index = (count as u32).to_be_bytes().to_vec();
    for (names, data) in members {
        index.extend(names.iter().flat_map(|_| (at as u32).to_be_bytes()));
        at += 60 + data.len().next_multiple_of(2);
    }
    for name in members.iter().flat_map(|(names, _)| names) {
        index.extend(name);
        index.push(0);
    }
    let mut out = b"!<arch>\n".to_vec();
    put(&mut out, "/", &index);
    for (i, (_, data)) in members.iter().enumerate() {
        put(&mut out, &format!("{i}.o/"), data);
    }
    out
}

/// Leaves SQLite out of `objects` if the runtime's has all that the others
/// ask of it: two of it in one process drop each other's locks on a file, and
/// each writes over what the other wrote. One that has more, as a fork with
/// encryption, stays beside the runtime's.
fn without_sqlite(
    objects: &mut Vec<Object>,
    runtime: impl FnOnce() -> Result<HashSet<Vec<u8>>, String>,
) -> Result<(), String> {
    let Some(i) = objects.iter().position(Object::is_sqlite) else {
        return Ok(());
    };
    let runtime = runtime()?;
    let here: HashSet<&[u8]> = (objects[i].symbols.iter())
        .filter(|s| s.is == Is::Defined)
        .map(|s| s.name)
        .collect();
    let others = (objects.iter().enumerate()).filter(|(j, _)| *j != i);
    let enough = (others.flat_map(|(_, object)| &object.symbols))
        .filter(|s| s.is == Is::Used && here.contains(s.name))
        .all(|s| runtime.contains(s.name));
    if enough {
        objects.remove(i);
    }
    Ok(())
}

/// Which object has a name: the first one that defines it, as for a linker,
/// or else the first with data of the name that no object fills.
fn owners<'a>(objects: &[Object<'a>]) -> Result<HashMap<&'a [u8], (usize, Is)>, String> {
    let mut owner = HashMap::new();
    for (i, object) in objects.iter().enumerate() {
        for symbol in &object.symbols {
            if !matches!(symbol.is, Is::Defined | Is::Common) {
                continue;
            }
            for name in object.answers(symbol.name) {
                match owner.entry(name) {
                    Entry::Vacant(entry) => {
                        entry.insert((i, symbol.is));
                    }
                    Entry::Occupied(mut entry) => {
                        if entry.get().1 == Is::Common && symbol.is == Is::Defined {
                            entry.insert((i, symbol.is));
                        }
                    }
                }
            }
            let name = object.plain(symbol.name);
            if let Some(name) = RUNTIME.iter().find(|n| n.as_bytes() == name) {
                return Err(format!(
                    "it defines `{name}`, which is a function of Hex's runtime that `hex-ffi` \
                     calls; give it another name"
                ));
            }
        }
    }
    Ok(owner)
}

/// Which of `objects` a linker takes out of their library for `called`: each
/// one that defines a name which is asked for and which none taken before it
/// has. Data that no object taken so far fills is asked for as well. Rust code
/// that adds to one of the tables `gathered` is taken as it is.
fn taken<'a>(
    objects: &[Object<'a>],
    owner: &HashMap<&[u8], (usize, Is)>,
    called: &'a HashSet<Vec<u8>>,
    gathered: &HashSet<Vec<u8>>,
) -> Vec<bool> {
    let mut taken = vec![false; objects.len()];
    let mut has: HashMap<&[u8], Is> = HashMap::new();
    let mut first: Vec<&[u8]> = called.iter().map(Vec::as_slice).collect();
    first.sort_unstable();
    let mut asked: VecDeque<(&[u8], Is)> = first.into_iter().map(|n| (n, Is::Used)).collect();
    let mut take = |i: usize, has: &mut HashMap<&'a [u8], Is>, asked: &mut VecDeque<_>| {
        taken[i] = true;
        for symbol in &objects[i].symbols {
            match symbol.is {
                Is::Defined => {
                    let answers = objects[i].answers(symbol.name);
                    has.extend(answers.map(|name| (name, Is::Defined)));
                }
                Is::Common => {
                    has.entry(symbol.name).or_insert(Is::Common);
                    asked.push_back((symbol.name, Is::Common));
                }
                Is::Used => asked.push_back((symbol.name, Is::Used)),
                Is::Group => {}
            }
        }
    };
    for (i, object) in objects.iter().enumerate() {
        if object.rust && object.adds(gathered) {
            take(i, &mut has, &mut asked);
        }
    }
    while let Some((name, how)) = asked.pop_front() {
        let Some(&(i, is)) = owner.get(name) else {
            continue;
        };
        let enough = match has.get(name) {
            Some(Is::Defined) => true,
            Some(_) => how == Is::Used,
            None => false,
        };
        if !enough && !(how == Is::Common && is == Is::Common) {
            take(i, &mut has, &mut asked);
        }
    }
    taken
}

/// What a section `name` for Windows is called for the library whose names
/// end in `word`, if the linker puts it in order among others by what is
/// after its `$`: so a program there makes a table to which every file adds,
/// with a start and an end in sections of their own.
fn ordered(name: &[u8], word: &str) -> Option<Vec<u8>> {
    /// What compilers and the C library put in order for the whole program.
    const KNOWN: [&[u8]; 21] = [
        b".text",
        b".pdata",
        b".xdata",
        b".CRT",
        b".tls",
        b".idata",
        b".edata",
        b".didat",
        b".rsrc",
        b".debug",
        b".drectve",
        b".gfids",
        b".giats",
        b".gljmp",
        b".gehcont",
        b".voltbl",
        b".00cfg",
        b".ctors",
        b".dtors",
        b".eh_frame",
        b".gcc_except_table",
    ];
    let at = name.iter().position(|b| *b == b'$').filter(|at| *at > 0)?;
    let (of, order) = name.split_at(at);
    match of {
        // Compilers write these too, and only the order within a library
        // matters to them.
        b".data" | b".rdata" | b".bss" => {
            Some([of, b"$", word.as_bytes(), b"_", &order[1..]].concat())
        }
        _ if KNOWN.contains(&of) => None,
        _ => Some([of, word.as_bytes(), order].concat()),
    }
}

/// Whether compilers and linkers for macOS have a section `name` of their
/// own, `__DATA$__const` with its segment: it is the whole program's. The
/// segment alone, `__DATA$`, is too.
fn is_compilers(name: &[u8]) -> bool {
    const SEGMENTS: [&[u8]; 12] = [
        b"__TEXT",
        b"__TEXT_EXEC",
        b"__DATA",
        b"__DATA_CONST",
        b"__DATA_DIRTY",
        b"__AUTH",
        b"__AUTH_CONST",
        b"__LD",
        b"__LINKEDIT",
        b"__OBJC",
        b"__DWARF",
        b"__LLVM",
    ];
    const SECTIONS: [&[u8]; 28] = [
        b"",
        b"__text",
        b"__const",
        b"__static_const",
        b"__data",
        b"__static_data",
        b"__bss",
        b"__common",
        b"__cstring",
        b"__ustring",
        b"__cfstring",
        b"__literal4",
        b"__literal8",
        b"__literal16",
        b"__eh_frame",
        b"__compact_unwind",
        b"__unwind_info",
        b"__gcc_except_tab",
        b"__mod_init_func",
        b"__mod_term_func",
        b"__init_offsets",
        b"__got",
        b"__auth_got",
        b"__stubs",
        b"__auth_stubs",
        b"__stub_helper",
        b"__la_symbol_ptr",
        b"__nl_symbol_ptr",
    ];
    /// Those of a language, with many names.
    const STARTS: [&[u8]; 3] = [b"__thread_", b"__objc_", b"__swift5_"];
    let at = name.iter().position(|b| *b == b'$').unwrap_or(name.len());
    let (segment, section) = (&name[..at], name.get(at + 1..).unwrap_or_default());
    segment.is_empty()
        || matches!(segment, b"__DWARF" | b"__LLVM" | b"__LD")
        || SEGMENTS.contains(&segment)
            && (SECTIONS.contains(&section)
                || STARTS.iter().any(|start| section.starts_with(start)))
}

/// An object file, and the names in it that a linker sees.
struct Object<'a> {
    data: &'a [u8],
    symbols: Vec<Symbol<'a>>,
    /// The name of each section, on macOS `__DATA$plugs` with that of its
    /// segment, and where the object says it.
    sections: Vec<(Vec<u8>, usize)>,
    table: Table,
    /// Whether rustc made it of Rust code.
    rust: bool,
}

struct Symbol<'a> {
    name: &'a [u8],
    /// Where the object says which name it is.
    at: usize,
    is: Is,
    /// Whether another object may define it too.
    weak: bool,
}

/// What a name is in an object.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Is {
    /// It is in another one.
    Used,
    /// Data that C declares without a value (`int x;`): that of an object
    /// which has a value for it, or else zero.
    Common,
    Defined,
    /// The name of a group of sections, of which a linker keeps one.
    Group,
}

/// Where in an object its names are, and where it says so.
enum Table {
    Elf {
        names: Range<usize>,
        section: usize,
        /// The same for the names of the sections, if those are apart.
        sections: Option<(Range<usize>, usize)>,
    },
    MachO {
        names: Range<usize>,
        command: usize,
    },
    /// The names come right after the symbols, so both are written again.
    Coff {
        symbols: Range<usize>,
        names: Range<usize>,
        pointer: usize,
    },
}

impl<'a> Object<'a> {
    /// The object `data`, if it is one that has names of its own.
    fn read(data: &'a [u8]) -> Result<Option<Object<'a>>, String> {
        let found = match FileKind::parse(data) {
            Ok(FileKind::Elf64) => Self::elf(data),
            Ok(FileKind::MachO64) => Self::macho(data),
            Ok(FileKind::Coff) => Self::coff::<object::pe::ImageFileHeader>(data, 8, 18),
            Ok(FileKind::CoffBig) => Self::coff::<object::pe::AnonObjectHeaderBigobj>(data, 48, 20),
            _ => return Ok(None),
        };
        found.map_err(|e| e.to_string())
    }

    fn elf(data: &'a [u8]) -> object::Result<Option<Object<'a>>> {
        use object::elf::{
            FileHeader64, SectionHeader64, Sym64, SHN_COMMON, SHN_UNDEF, SHT_GROUP, SHT_SYMTAB,
            STB_LOCAL, STB_WEAK,
        };
        use object::read::elf::{FileHeader, SectionHeader, Sym};
        use object::Endianness;

        let header = FileHeader64::<Endianness>::parse(data)?;
        let endian = header.endian()?;
        let sections = header.sections(endian, data)?;
        let table = sections.symbols(endian, data, SHT_SYMTAB)?;
        if table.is_empty() {
            return Ok(None);
        }
        let start = sections.section(table.section())?.sh_offset(endian) as usize;
        // The name of a group may be a symbol of the object alone, as that of
        // a constructor in C++ is.
        let groups: HashSet<usize> = (sections.iter())
            .filter(|s| s.sh_type(endian) == SHT_GROUP)
            .map(|s| s.sh_info(endian) as usize)
            .collect();
        let mut symbols = Vec::new();
        for (i, symbol) in table.enumerate() {
            let is = match symbol.st_shndx(endian) {
                _ if symbol.st_bind() == STB_LOCAL && !groups.contains(&i.0) => continue,
                _ if symbol.st_bind() == STB_LOCAL => Is::Group,
                SHN_UNDEF => Is::Used,
                SHN_COMMON => Is::Common,
                _ => Is::Defined,
            };
            if symbol.st_name(endian) != 0 {
                symbols.push(Symbol {
                    name: symbol.name(endian, table.strings())?,
                    at: start + i.0 * size_of::<Sym64<Endianness>>(),
                    is,
                    weak: symbol.st_bind() == STB_WEAK,
                });
            }
        }
        let header_at = |i: usize| {
            header.e_shoff(endian) as usize + i * size_of::<SectionHeader64<Endianness>>()
        };
        let place = |i: usize| -> object::Result<(Range<usize>, usize)> {
            let names = sections.section(object::SectionIndex(i))?;
            let from = names.sh_offset(endian) as usize;
            Ok((from..from + names.sh_size(endian) as usize, header_at(i)))
        };
        let of_symbols = table.string_section().0;
        let of_sections = header.shstrndx(endian, data)? as usize;
        let (names, section) = place(of_symbols)?;
        let mut named = Vec::new();
        for (i, section) in sections.iter().enumerate() {
            let name = sections.section_name(endian, section)?;
            named.push((name.to_vec(), header_at(i)));
        }
        Ok(Some(Object {
            data,
            symbols,
            sections: named,
            rust: false,
            table: Table::Elf {
                names,
                section,
                sections: match of_sections == of_symbols {
                    true => None,
                    false => Some(place(of_sections)?),
                },
            },
        }))
    }

    fn macho(data: &'a [u8]) -> object::Result<Option<Object<'a>>> {
        use object::macho::{
            MachHeader64, Nlist64, Section64, SegmentCommand64, LC_SYMTAB, N_EXT, N_STAB, N_TYPE,
            N_UNDF, N_WEAK_DEF,
        };
        use object::read::macho::{MachHeader, Nlist};
        use object::Endianness;

        let header = MachHeader64::<Endianness>::parse(data, 0)?;
        let endian = header.endian()?;
        let mut commands = header.load_commands(endian, data, 0)?;
        let mut command_at = size_of::<MachHeader64<Endianness>>();
        let mut sections = Vec::new();
        while let Some(command) = commands.next()? {
            if let Some((segment, _)) = command.segment_64()? {
                let first = command_at + size_of::<SegmentCommand64<Endianness>>();
                for i in 0..segment.nsects.get(endian) as usize {
                    // The name, then that of its segment, 16 bytes each.
                    let at = first + i * size_of::<Section64<Endianness>>();
                    let text = |at: usize| {
                        let field = data.get(at..at + 16).unwrap_or_default();
                        let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
                        &field[..end]
                    };
                    sections.push(([text(at + 16), b"$", text(at)].concat(), at));
                }
            }
            if command.cmd() != LC_SYMTAB {
                command_at += command.cmdsize() as usize;
                continue;
            }
            let Some(symtab) = command.symtab()? else {
                break;
            };
            let table = symtab.symbols::<MachHeader64<Endianness>, _>(endian, data)?;
            let start = symtab.symoff.get(endian) as usize;
            let mut symbols = Vec::new();
            for (i, symbol) in table.iter().enumerate() {
                let kind = symbol.n_type().0;
                if kind & N_STAB != 0 || kind & N_EXT.0 == 0 {
                    continue;
                }
                symbols.push(Symbol {
                    name: symbol.name(endian, table.strings())?,
                    at: start + i * size_of::<Nlist64<Endianness>>(),
                    is: match (kind & N_TYPE == N_UNDF.0, symbol.n_value(endian)) {
                        (false, _) => Is::Defined,
                        (true, 0) => Is::Used,
                        // Its size.
                        (true, _) => Is::Common,
                    },
                    weak: symbol.n_desc(endian).0 & N_WEAK_DEF.0 != 0,
                });
            }
            let from = symtab.stroff.get(endian) as usize;
            return Ok(Some(Object {
                data,
                symbols,
                sections,
                rust: false,
                table: Table::MachO {
                    names: from..from + symtab.strsize.get(endian) as usize,
                    command: command_at,
                },
            }));
        }
        Ok(None)
    }

    /// An object for Windows, whose header says at `pointer` where its
    /// symbols are, of `size` bytes each.
    fn coff<H: CoffHeader>(
        data: &'a [u8],
        pointer: usize,
        size: usize,
    ) -> object::Result<Option<Object<'a>>> {
        use object::pe::{
            ImageSectionHeader, IMAGE_SYM_CLASS_EXTERNAL, IMAGE_SYM_CLASS_WEAK_EXTERNAL,
        };
        use object::read::coff::Symbol as _;

        let mut after = 0;
        let header = H::parse(data, &mut after)?;
        let table = header.symbols(data)?;
        let mut sections = Vec::new();
        for (i, section) in header.sections(data, after)?.iter().enumerate() {
            let name = section.name(table.strings())?;
            let at = after as usize + i * size_of::<ImageSectionHeader>();
            sections.push((name.to_vec(), at));
        }
        let start = header.pointer_to_symbol_table() as usize;
        let mut symbols = Vec::new();
        for (i, symbol) in table.iter() {
            let weak = symbol.storage_class() == IMAGE_SYM_CLASS_WEAK_EXTERNAL;
            if weak || symbol.storage_class() == IMAGE_SYM_CLASS_EXTERNAL {
                symbols.push(Symbol {
                    name: symbol.name(table.strings())?,
                    at: i.0 * size,
                    is: match (weak || symbol.section_number().0 != 0, symbol.value()) {
                        (true, _) => Is::Defined,
                        (false, 0) => Is::Used,
                        // Its size.
                        (false, _) => Is::Common,
                    },
                    weak,
                });
            }
        }
        let end = start + table.len() * size;
        let length = data
            .get(end..end + 4)
            .map_or(4, |b| u32::from_le_bytes(b.try_into().expect("four bytes")));
        Ok(Some(Object {
            data,
            symbols,
            sections,
            rust: false,
            table: Table::Coff {
                symbols: start..end,
                names: end..data.len().min(end + length as usize),
                pointer,
            },
        }))
    }

    /// `name` as C has it: a macOS object has a `_` before it.
    fn plain<'n>(&self, name: &'n [u8]) -> &'n [u8] {
        if self.is_for_macos() {
            name.strip_prefix(b"_").unwrap_or(name)
        } else {
            name
        }
    }

    fn is_for_macos(&self) -> bool {
        matches!(self.table, Table::MachO { .. })
    }

    /// Whether this is mimalloc 3, which has a fixed place for the state of
    /// a thread on macOS.
    fn is_mimalloc_for_macos(&self) -> bool {
        self.is_for_macos() && self.defines(b"mi_theap_malloc")
    }

    /// Whether this is SQLite, which is one file.
    fn is_sqlite(&self) -> bool {
        self.defines(b"sqlite3_open_v2") && self.defines(b"sqlite3_initialize")
    }

    fn defines(&self, name: &[u8]) -> bool {
        (self.symbols.iter()).any(|s| s.is == Is::Defined && self.plain(s.name) == name)
    }

    /// Whether this stands for a function of a DLL ([`imported`]).
    fn is_import(&self) -> bool {
        (self.sections.iter()).any(|(name, _)| name.starts_with(b".idata"))
    }

    /// `name` without a version, which a name for Linux may have at its end:
    /// `f` of `f@@V2`.
    fn base<'n>(&self, name: &'n [u8]) -> &'n [u8] {
        let at = match self.table {
            Table::Elf { .. } => name.iter().position(|b| *b == b'@'),
            _ => None,
        };
        &name[..at.unwrap_or(name.len())]
    }

    /// The names that a linker takes the definition `name` for: `f@@V2` is
    /// what `f` alone means.
    fn answers<'n>(&self, name: &'n [u8]) -> impl Iterator<Item = &'n [u8]> {
        let base = self.base(name);
        let alone = name[base.len()..].starts_with(b"@@").then_some(base);
        std::iter::once(name).chain(alone)
    }

    /// Whether this adds to one of the tables `gathered`, or to those of the
    /// functions that run when a program starts and ends.
    fn adds(&self, gathered: &HashSet<Vec<u8>>) -> bool {
        const STARTS: [&[u8]; 8] = [
            b".init_array",
            b".fini_array",
            b".preinit_array",
            b".ctors",
            b".dtors",
            b".CRT$X",
            b"__DATA$__mod_init_func",
            b"__DATA$__mod_term_func",
        ];
        (self.sections.iter()).any(|(name, _)| {
            gathered.contains(name) || STARTS.iter().any(|start| name.starts_with(start))
        })
    }

    /// The section whose start or end the name `name` is, as a linker gives
    /// it, and what comes before the section in it: `plugs` of
    /// `__start_plugs`. A segment of macOS alone is `__PLUGS$`. A section
    /// that compilers write is the whole program's. On Windows a table has
    /// its start and end in sections of its own ([`ordered`]).
    fn gathered(&self, name: &'a [u8]) -> Option<(&'a [u8], Vec<u8>)> {
        let starts: &[&[u8]] = match self.table {
            Table::Elf { .. } => &[b"__start_", b"__stop_"],
            Table::MachO { .. } => &[
                b"section$start$",
                b"section$end$",
                b"segment$start$",
                b"segment$end$",
            ],
            Table::Coff { .. } => &[],
        };
        let before = starts.iter().find(|before| name.starts_with(before))?;
        let (before, section) = name.split_at(before.len());
        let mut section = section.to_vec();
        let known = match self.table {
            Table::MachO { .. } => {
                if before.starts_with(b"segment") {
                    section.push(b'$');
                }
                is_compilers(&section)
            }
            _ => section.is_empty(),
        };
        (!known).then_some((before, section))
    }

    /// The name of the section `name` for the library whose names end in
    /// `suffix`: another one if it is part of a table of `gathered`, and one
    /// that a linker still takes for the start of a table.
    fn own_section(&self, name: &[u8], suffix: &str, gathered: &HashSet<Vec<u8>>) -> Vec<u8> {
        let word = suffix.replace('.', "_");
        let own = match self.table {
            Table::Elf { .. } => {
                (gathered.contains(name)).then(|| [name, word.as_bytes()].concat())
            }
            Table::Coff { .. } => ordered(name, &word),
            Table::MachO { .. } => {
                // Room for 16 bytes.
                let own = |name: &[u8]| {
                    if name.len() + word.len() <= 16 {
                        return [name, word.as_bytes()].concat();
                    }
                    let hash = (name.iter()).fold(0x811C_9DC5_u32, |hash, b| {
                        (hash ^ u32::from(*b)).wrapping_mul(0x0100_0193)
                    });
                    format!("{hash:08x}{word}").into_bytes()
                };
                let at = name.iter().position(|b| *b == b'$').unwrap_or(name.len());
                let (segment, section) = (&name[..at], &name[at..]);
                let segment = match gathered.contains(&name[..name.len().min(at + 1)]) {
                    true => own(segment),
                    false => segment.to_vec(),
                };
                let section = match section.len() > 1 && gathered.contains(name) {
                    true => [b"$", own(&section[1..]).as_slice()].concat(),
                    false => section.to_vec(),
                };
                Some([segment, section].concat())
            }
        };
        own.unwrap_or_else(|| name.to_vec())
    }

    /// The object with the names that `symbol` and `section` give, where
    /// they give one.
    fn renamed(
        &self,
        symbol: impl Fn(&Symbol) -> Option<Vec<u8>>,
        section: impl Fn(&[u8]) -> Option<Vec<u8>>,
    ) -> Vec<u8> {
        let mut out = self.data.to_vec();
        for symbol in self.symbols.iter().filter(|s| s.is == Is::Defined) {
            if self.is_for_macos() && self.plain(symbol.name) == PERSONALITY {
                // `n_desc`, after the name, the type and the section.
                out[symbol.at + 6] |= object::macho::N_WEAK_DEF.0 as u8;
            }
        }
        let old = match &self.table {
            Table::Elf { names, .. } | Table::MachO { names, .. } | Table::Coff { names, .. } => {
                names.clone()
            }
        };
        let mut names = Names::new(&self.data[old]);
        if let Table::Coff { .. } = self.table {
            names.text.resize(names.text.len().max(4), 0);
        }
        // Where the object says a name, and where that is among the names.
        let changed: Vec<(usize, u32)> = (self.symbols.iter())
            .filter_map(|s| Some((s.at, names.add(&symbol(s)?))))
            .collect();
        let sections: Vec<(usize, Vec<u8>)> = (self.sections.iter())
            .filter_map(|(name, at)| Some((*at, section(name)?)))
            .collect();
        if changed.is_empty() && sections.is_empty() {
            return out;
        }
        let put = |out: &mut Vec<u8>, at: usize, bytes: &[u8]| {
            out[at..at + bytes.len()].copy_from_slice(bytes);
        };
        match &self.table {
            Table::Elf {
                section,
                sections: apart,
                ..
            } => {
                for (at, name) in changed {
                    put(&mut out, at, &name.to_le_bytes());
                }
                // `sh_offset`, then `sh_size`.
                let place = |out: &mut Vec<u8>, header: usize, names: Names| {
                    let (at, size) = names.append(out);
                    put(out, header + 24, &(at as u64).to_le_bytes());
                    put(out, header + 32, &(size as u64).to_le_bytes());
                };
                let mut others = apart
                    .as_ref()
                    .map(|(at, _)| Names::new(&self.data[at.clone()]));
                for (at, name) in &sections {
                    let name = others.as_mut().unwrap_or(&mut names).add(name);
                    put(&mut out, *at, &name.to_le_bytes());
                    // `sh_flags`: the linker leaves out what no code asks
                    // for, and lld goes by the names only when it is told.
                    let kept = object::elf::SHF_GNU_RETAIN.0 as u32;
                    let flags = u32::from_le_bytes(self.data[at + 8..at + 12].try_into().unwrap());
                    put(&mut out, at + 8, &(flags | kept).to_le_bytes());
                }
                place(&mut out, *section, names);
                if let (Some((_, header)), Some(others)) = (apart, others) {
                    place(&mut out, *header, others);
                }
            }
            Table::MachO { command, .. } => {
                for (at, name) in changed {
                    put(&mut out, at, &name.to_le_bytes());
                }
                // The section, then its segment.
                for (at, name) in sections {
                    let end = name.iter().position(|b| *b == b'$').unwrap_or(0);
                    for (at, field) in [(at, &name[end + 1..]), (at + 16, &name[..end])] {
                        let mut field = field.to_vec();
                        field.resize(16, 0);
                        put(&mut out, at, &field);
                    }
                }
                // `stroff`, then `strsize`.
                let (at, size) = names.append(&mut out);
                put(&mut out, command + 16, &(at as u32).to_le_bytes());
                put(&mut out, command + 20, &(size as u32).to_le_bytes());
            }
            Table::Coff {
                symbols, pointer, ..
            } => {
                for (at, name) in sections {
                    let mut field = match name.len() {
                        0..=8 => name,
                        _ => place_of_name(names.add(&name)),
                    };
                    field.resize(8, 0);
                    put(&mut out, at, &field);
                }
                let mut table = self.data[symbols.clone()].to_vec();
                for (at, name) in changed {
                    // Four bytes of 0 say that a number follows.
                    put(&mut table, at, &[0; 4]);
                    put(&mut table, at + 4, &name.to_le_bytes());
                }
                names.pad();
                let size = names.text.len() as u32;
                put(&mut names.text, 0, &size.to_le_bytes());
                out.resize(out.len().next_multiple_of(8), 0);
                let end = out.len() as u32;
                put(&mut out, *pointer, &end.to_le_bytes());
                out.extend(table);
                out.extend(names.text);
            }
        }
        out
    }
}

/// What stands for a name of more than 8 bytes where a section of an object
/// for Windows says its own: `/` and where it is among the names, or `//`
/// and the same in letters where the digits have no room.
fn place_of_name(at: u32) -> Vec<u8> {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    if at < 10_000_000 {
        return format!("/{at}").into_bytes();
    }
    let letters = (0..6).map(|i| LETTERS[(at as u64 >> (6 * (5 - i))) as usize & 63]);
    b"//".iter().copied().chain(letters).collect()
}

/// A table of names, each of which ends in a 0, to which more are added.
struct Names {
    text: Vec<u8>,
}

impl Names {
    fn new(old: &[u8]) -> Names {
        Names { text: old.to_vec() }
    }

    /// Adds `name`, and gives where it is.
    fn add(&mut self, name: &[u8]) -> u32 {
        let at = self.text.len() as u32;
        self.text.extend(name);
        self.text.push(0);
        at
    }

    fn pad(&mut self) {
        self.text.resize(self.text.len().next_multiple_of(8), 0);
    }

    /// Puts the table at the end of `out`: where it is then, and its size.
    fn append(mut self, out: &mut Vec<u8>) -> (usize, usize) {
        self.pad();
        out.resize(out.len().next_multiple_of(8), 0);
        let at = out.len();
        out.extend(&self.text);
        (at, self.text.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ELF object, which has a global symbol for each of `names`:
    /// defined, or used when it starts with `?`.
    fn elf_of(names: &[&str]) -> Vec<u8> {
        let mut strings = vec![0u8];
        let mut symbols = vec![0u8; 24];
        for name in names {
            let defined = !name.starts_with('?');
            symbols.extend((strings.len() as u32).to_le_bytes());
            // STB_GLOBAL, STT_FUNC; then the section it is in.
            symbols.extend([0x12, 0]);
            symbols.extend(u16::from(defined).to_le_bytes());
            symbols.extend([0; 16]);
            strings.extend(name.trim_start_matches('?').bytes());
            strings.push(0);
        }
        strings.resize(strings.len().next_multiple_of(8), 0);
        let tables = 64 + symbols.len() + strings.len();
        // The header: ELF64, little endian, a relocatable object.
        let mut elf = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
        elf.extend([1, 0, 0xb7, 0, 1, 0, 0, 0]);
        elf.extend([0; 16]);
        elf.extend((tables as u64).to_le_bytes());
        elf.extend([0, 0, 0, 0, 64, 0, 0, 0, 0, 0, 64, 0, 3, 0, 2, 0]);
        let names_at = 64 + symbols.len();
        elf.extend(&symbols);
        elf.extend(&strings);
        let mut section = |kind: u32, offset: usize, size: usize, link: u32, entry: u64| {
            elf.extend(0u32.to_le_bytes());
            elf.extend(kind.to_le_bytes());
            elf.extend([0; 16]);
            elf.extend((offset as u64).to_le_bytes());
            elf.extend((size as u64).to_le_bytes());
            elf.extend(link.to_le_bytes());
            elf.extend(1u32.to_le_bytes());
            elf.extend(8u64.to_le_bytes());
            elf.extend(entry.to_le_bytes());
        };
        section(0, 0, 0, 0, 0);
        section(2, 64, symbols.len(), 2, 24);
        section(3, names_at, strings.len(), 0, 0);
        elf
    }

    fn archive_of(objects: &[Vec<u8>]) -> Vec<u8> {
        let named: Vec<(&str, &Vec<u8>)> = objects.iter().map(|o| ("a.o", o)).collect();
        archive_of_named(&named)
    }

    fn archive_of_named(objects: &[(&str, &Vec<u8>)]) -> Vec<u8> {
        let mut archive = b"!<arch>\n".to_vec();
        for (name, object) in objects {
            archive.extend(format!("{:<48}{:<10}`\n", format!("{name}/"), object.len()).bytes());
            archive.extend(*object);
            archive.resize(archive.len().next_multiple_of(2), b'\n');
        }
        archive
    }

    /// The names in each of `objects`, as [`elf_of`] takes them.
    fn names_in(objects: &[Vec<u8>]) -> Vec<Vec<String>> {
        let name = |s: &Symbol| {
            let how = match s.is {
                Is::Used => "?",
                Is::Common => "=",
                Is::Defined => "",
                Is::Group => "group ",
            };
            format!("{how}{}", String::from_utf8_lossy(s.name))
        };
        (objects.iter())
            .map(|data| {
                let object = Object::read(data).unwrap().unwrap();
                object.symbols.iter().map(name).collect()
            })
            .collect()
    }

    /// Where no library has a SQLite.
    fn no_sqlite() -> Result<HashSet<Vec<u8>>, String> {
        panic!("nothing asks what the runtime's SQLite has")
    }

    #[test]
    fn a_library_keeps_its_names_to_itself() {
        // D472: what an object of the library defines is the library's, in
        // each of them; what none does is the runtime's or the system's.
        let library = archive_of(&[
            elf_of(&["hex_export_a_one", "?parse", "?hex_alloc", "?malloc"]),
            elf_of(&["hex_export_a_two", "two"]),
            elf_of(&["parse", "rust_eh_personality", "?deep"]),
            elf_of(&["deep", "malloc", "_Znwm", "?sqlite3_open"]),
        ]);
        let program = [elf_of(&["main", "?hex_export_a_one", "?hex_export_b_one"])];
        let called = called(&program).unwrap();
        let own = own_objects(&library, &called, 0, no_sqlite).unwrap();
        // The second object is not asked for.
        assert_eq!(
            names_in(&own.objects),
            [
                vec!["hex_export_a_one", "?parse.hex0", "?hex_alloc", "?malloc"],
                vec!["parse.hex0", "rust_eh_personality.hex0", "?deep.hex0"],
                vec!["deep.hex0", "malloc", "_Znwm", "?hex_sqlite3_open_0"],
            ]
        );
        let none = own_objects(&library, &HashSet::new(), 0, no_sqlite).unwrap();
        assert!(none.objects.is_empty() && none.shared.is_empty());
        assert_eq!(own.shared, BTreeSet::from(["malloc", "operator new"]));
        assert!(own_objects(b"no archive", &called, 0, no_sqlite).is_err());
    }

    #[test]
    fn an_operator_new_of_a_librarys_own_is_not_the_programs() {
        // Attack round 46: two crates that each had `operator new(size_t,
        // Arena&)` were refused, as if each had the one of the standard.
        for (name, shown) in [
            ("_Znwm", "operator new"),
            ("_ZnwmRKSt9nothrow_t", "operator new"),
            ("_ZnamSt11align_val_tRKSt9nothrow_t", "operator new[]"),
            ("_ZnwmSt19__type_descriptor_t", "operator new"),
            ("_ZdlPv", "operator delete"),
            ("_ZdlPvm", "operator delete"),
            ("_ZdaPvmSt11align_val_t", "operator delete[]"),
            ("_ZdlPvRKSt9nothrow_t", "operator delete"),
        ] {
            assert_eq!(shared(name.as_bytes()), Some(shown), "{name}");
        }
        let own = [
            "_ZnwmR5Arena",
            "_ZnamPKci",
            "_ZnwmPv",
            "_ZdlPvR5Arena",
            "_ZdlPvS_",
            "_Znw",
            "_ZdlPvmm",
        ];
        for name in own {
            assert_eq!(shared(name.as_bytes()), None, "{name}");
        }
    }

    #[test]
    fn what_cannot_be_linked_alone_is_an_error() {
        let runtime = archive_of(&[elf_of(&["hex_alloc"])]);
        let said = own_objects(&runtime, &HashSet::new(), 0, no_sqlite).unwrap_err();
        assert!(said.contains("it defines `hex_alloc`"), "{said}");
        let bitcode = archive_of(&[b"BC\xc0\xde0000".to_vec()]);
        let said = own_objects(&bitcode, &HashSet::new(), 0, no_sqlite).unwrap_err();
        assert!(said.contains("`a.o` in it is no machine code"), "{said}");
    }

    #[test]
    fn the_runtime_functions_that_hex_ffi_calls_are_known() {
        let text = include_str!("../../hex-ffi/src/value.rs");
        let from = text.find("extern \"C\" {").unwrap();
        let block = &text[from..from + text[from..].find("\n}\n").unwrap()];
        let calls: Vec<&str> = (block.split("fn ").skip(1))
            .filter_map(|rest| rest.split_once('(').map(|(name, _)| name))
            .filter(|name| name.starts_with("hex_"))
            .collect();
        assert_eq!(calls, RUNTIME);
    }

    /// The object that the C or C++ compiler of this machine makes of `text`.
    #[cfg(unix)]
    fn compiled(name: &str, text: &str, flags: &[&str]) -> Vec<u8> {
        let dir = crate::cli::TempDir::new("hex-names").unwrap();
        let (source, out) = (dir.path().join(name), dir.path().join("a.o"));
        std::fs::write(&source, text).unwrap();
        let compiler = if name.ends_with(".cpp") { "c++" } else { "cc" };
        let built = (std::process::Command::new(compiler).arg("-c").args(flags))
            .args([&source, std::path::Path::new("-o"), &out])
            .status()
            .unwrap();
        assert!(built.success());
        let mut data = std::fs::read(out).unwrap();
        data.resize(data.len().next_multiple_of(8), 0);
        data
    }

    /// The names in each of `objects`, in order and without the `_` that
    /// macOS puts before each.
    #[cfg(unix)]
    fn plain_names(objects: &[Vec<u8>]) -> Vec<Vec<String>> {
        let plain = |name: String| {
            let at = name.find(|c| !matches!(c, '?' | '=')).unwrap_or(0);
            let (how, name) = name.split_at(at);
            let under = if cfg!(target_os = "macos") { "_" } else { "" };
            format!("{how}{}", name.strip_prefix(under).unwrap_or(name))
        };
        let mut all = names_in(objects);
        for names in &mut all {
            *names = names.drain(..).map(plain).collect();
            names.sort();
        }
        all
    }

    /// What `hex build` calls of a crate, as the object of a program has it.
    #[cfg(unix)]
    fn called_one() -> HashSet<Vec<u8>> {
        let program = compiled(
            "a.c",
            "int hex_export_a_one(void); int main(void) { return hex_export_a_one(); }",
            &[],
        );
        called(&[program]).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn data_that_another_object_fills_is_taken_from_it() {
        // Attack round 20: `ops driver;` in one file and its functions in
        // another, which nothing else asks for. They were null.
        let library = archive_of(&[
            compiled(
                "a.c",
                "int size; int other; int hex_export_a_one(void) { return size + other; }",
                &["-fcommon"],
            ),
            compiled("b.c", "int size; int unasked;", &["-fcommon"]),
            compiled("c.c", "int size = 4;", &[]),
        ]);
        let own = own_objects(&library, &called_one(), 0, no_sqlite).unwrap();
        assert_eq!(
            plain_names(&own.objects),
            [
                vec!["=other.hex0", "=size.hex0", "hex_export_a_one"],
                vec!["size.hex0"],
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_table_that_the_linker_gathers_is_the_librarys() {
        // Attack round 20: the entries of two crates were one table, and
        // those of the second one had another type. `later` does not fit
        // with its suffix in the 16 bytes that macOS has for a name.
        let (start, long) = match cfg!(target_os = "macos") {
            true => ("section$start$__DATA$", "__DATA,"),
            false => ("__start_", ""),
        };
        let text = format!(
            "extern int first __asm(\"{start}plugs\"); extern int later __asm(\"{start}plugs_for_later\");\n\
             __attribute__((used, section(\"{long}plugs\"))) static int a = 1;\n\
             __attribute__((used, section(\"{long}plugs_for_later\"))) static int b = 2;\n\
             __attribute__((used, section(\"{long}unasked\"))) static int c = 3;\n\
             int setenv(const char *, const char *, int);\n\
             int fork(void);\n\
             int hex_export_a_one(void) {{ return first + later + setenv(\"A\", \"b\", fork()); }}\n"
        );
        let library = archive_of(&[compiled("a.c", &text, &[])]);
        let own = own_objects(&library, &called_one(), 7, no_sqlite).unwrap();
        let object = Object::read(&own.objects[0]).unwrap().unwrap();
        let sections: Vec<String> = (object.sections.iter())
            .map(|(name, _)| String::from_utf8_lossy(name).into_owned())
            .filter(|name| name.contains("hex7") || name.contains("asked"))
            .collect();
        let macos = cfg!(target_os = "macos");
        assert_eq!(
            sections,
            match macos {
                true => [
                    "__DATA$plugs_hex7",
                    "__DATA$0359c2ff_hex7",
                    "__DATA$unasked"
                ],
                false => ["plugs_hex7", "plugs_for_later_hex7", "unasked"],
            }
        );
        // What asks for them, and the functions that change the environment
        // and start a child, which are the runtime's.
        assert_eq!(
            plain_names(&own.objects),
            [match macos {
                true => vec![
                    "?hex_fork",
                    "?hex_setenv",
                    "?section$start$__DATA$0359c2ff_hex7",
                    "?section$start$__DATA$plugs_hex7",
                    "hex_export_a_one",
                ],
                false => vec![
                    "?__start_plugs_for_later_hex7",
                    "?__start_plugs_hex7",
                    "?hex_fork",
                    "?hex_setenv",
                    "hex_export_a_one",
                ],
            }]
        );
    }

    /// C++ writes a template in each file that uses it, and the linker keeps
    /// one group of each name. That of a constructor is no symbol of its own.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_group_of_sections_is_the_librarys() {
        let text = "template <class T> struct List { T *items; List(int n); ~List(); };\n\
                    template <class T> List<T>::List(int n) { items = new T[n]; }\n\
                    template <class T> List<T>::~List() { delete[] items; }\n\
                    extern \"C\" int hex_export_a_one(void) { List<int> a(3); return a.items[0]; }";
        let library = archive_of(&[compiled("a.cpp", text, &["-O0"])]);
        let own = own_objects(&library, &called_one(), 0, no_sqlite).unwrap();
        let names = names_in(&own.objects).remove(0);
        let groups: Vec<&String> = names.iter().filter(|n| n.starts_with("group ")).collect();
        assert!(!groups.is_empty(), "{names:?}");
        assert!(groups.iter().all(|n| n.ends_with(".hex0")), "{names:?}");
        assert!(
            names.contains(&"_ZN4ListIiEC1Ei.hex0".to_string()),
            "{names:?}"
        );
    }

    #[test]
    fn a_program_has_one_sqlite() {
        // Attack round 20: two of it drop each other's locks on a file.
        let library = |asked: &str| {
            archive_of(&[
                elf_of(&["hex_export_a_one", "?sqlite3_open_v2", asked]),
                elf_of(&["sqlite3_open_v2", "sqlite3_initialize", "sqlite3_key"]),
            ])
        };
        let program = [elf_of(&["main", "?hex_export_a_one"])];
        let called = called(&program).unwrap();
        let runtime = archive_of(&[elf_of(&["sqlite3_open_v2", "sqlite3_initialize", "other"])]);
        let has = || sqlite_functions(&runtime);
        assert_eq!(has().unwrap().len(), 2);
        let own = own_objects(&library("?strlen"), &called, 0, has).unwrap();
        assert_eq!(
            names_in(&own.objects),
            [["hex_export_a_one", "?hex_sqlite3_open_v2_0", "?strlen"]]
        );
        // Each opens its databases with a function of its own, of which the
        // runtime has some (attack round 21).
        let said = own_objects(&library("?strlen"), &called, SQLITE_CRATES, has).unwrap_err();
        assert!(said.contains("only the first 16 native crates"), "{said}");
        let text = include_str!("../../hex-runtime/src/sqlite_shared.rs");
        assert!(text.contains(&format!("const CRATES: usize = {SQLITE_CRATES};")));
        for (_, ours) in SQLITE {
            let last = ours.replace('#', &(SQLITE_CRATES - 1).to_string());
            assert!(text.contains(&last), "{last}");
        }
        // The runtime's has no encryption.
        let own = own_objects(&library("?sqlite3_key"), &called, 0, has).unwrap();
        assert_eq!(
            names_in(&own.objects),
            [
                [
                    "hex_export_a_one",
                    "?sqlite3_open_v2.hex0",
                    "?sqlite3_key.hex0"
                ],
                [
                    "sqlite3_open_v2.hex0",
                    "sqlite3_initialize.hex0",
                    "sqlite3_key.hex0"
                ],
            ]
        );
    }

    #[test]
    fn a_table_of_a_program_for_windows_is_known_by_its_name() {
        let own = |name: &str| {
            let own = ordered(name.as_bytes(), "_hex1");
            own.map(|own| String::from_utf8(own).unwrap())
        };
        for (name, ours) in [
            (".plugs$a", ".plugs_hex1$a"),
            (".linkme_X$b", ".linkme_X_hex1$b"),
            ("plugs$", "plugs_hex1$"),
            // Attack round 21: those that compilers write as well.
            (".rdata$plugs_a", ".rdata$_hex1_plugs_a"),
            (".data$r", ".data$_hex1_r"),
        ] {
            assert_eq!(own(name).as_deref(), Some(ours));
        }
        for name in [
            ".text$_ZN1aC1Ev",
            ".CRT$XCU",
            ".tls$",
            ".data",
            "$a",
            ".debug$S",
        ] {
            assert_eq!(own(name), None, "{name}");
        }
        assert_eq!(place_of_name(1234), b"/1234");
        assert_eq!(place_of_name(10_000_000), b"//AAmJaA");
    }

    #[test]
    fn a_table_on_macos_is_the_compilers_by_its_whole_name() {
        // Attack round 21: `__constructors` was taken for `__const`, and the
        // tables of two crates were one.
        for name in [
            "__DATA$__const",
            "__TEXT$__text",
            "__DATA$",
            "__DATA$__objc_classlist",
            "__DATA_CONST$__got",
            "__DWARF$__debug_info",
        ] {
            assert!(is_compilers(name.as_bytes()), "{name}");
        }
        for name in [
            "__DATA$__constructors",
            "__DATA$__data_plugs",
            "__PLUGS$__data",
            "__PLUGS$",
            "__DATA$plugs",
        ] {
            assert!(!is_compilers(name.as_bytes()), "{name}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_segment_that_the_linker_gathers_is_the_librarys() {
        let text = "extern int first __asm(\"segment$start$__PLUGS\");\n\
                    extern int second __asm(\"section$start$__PLUGS$two\");\n\
                    __attribute__((used, section(\"__PLUGS,one\"))) static int a = 1;\n\
                    __attribute__((used, section(\"__PLUGS,two\"))) static int b = 2;\n\
                    int hex_export_a_one(void) { return first + second; }\n";
        let library = archive_of(&[compiled("a.c", text, &[])]);
        let own = own_objects(&library, &called_one(), 7, no_sqlite).unwrap();
        assert_eq!(
            plain_names(&own.objects),
            [[
                "?section$start$__PLUGS_hex7$two_hex7",
                "?segment$start$__PLUGS_hex7",
                "hex_export_a_one",
            ]]
        );
        let object = Object::read(&own.objects[0]).unwrap().unwrap();
        let has = |name: &str| object.sections.iter().any(|(n, _)| n == name.as_bytes());
        assert!(has("__PLUGS_hex7$one") && has("__PLUGS_hex7$two_hex7"));
        // What a crate asks for while it runs has no other name.
        assert_eq!(
            own.sections,
            BTreeSet::from(["__PLUGS,one".to_string(), "__PLUGS,two".to_string()])
        );
        assert!(!own.by_name);
        let text = "void *getsectiondata(void *, const char *, const char *, unsigned long *);\n\
                    int hex_export_a_one(void) { return getsectiondata(0, \"a\", \"b\", 0) != 0; }\n";
        let library = archive_of(&[compiled("a.c", text, &[])]);
        let own = own_objects(&library, &called_one(), 0, no_sqlite).unwrap();
        assert!(own.by_name);
    }

    #[cfg(unix)]
    #[test]
    fn rust_code_that_adds_to_a_table_is_linked() {
        // Attack round 21: nothing asks for the entries of a table of
        // `linkme` by name, so those of another module or crate were not
        // there. rustc links them in a program of its own; what C adds to a
        // library stays out, as with any linker.
        let (start, long) = match cfg!(target_os = "macos") {
            true => ("section$start$__DATA$", "__DATA,"),
            false => ("__start_", ""),
        };
        let table = compiled(
            "a.c",
            &format!(
                "extern int first __asm(\"{start}plugs\");\n\
                 int hex_export_a_one(void) {{ return first; }}\n"
            ),
            &[],
        );
        let entry = |name: &str| {
            let text = format!(
                "int {name}(void) {{ return 1; }}\n\
                 __attribute__((used, section(\"{long}plugs\"))) static int a = 1;\n"
            );
            compiled("b.c", &text, &[])
        };
        let runs = compiled(
            "c.c",
            "__attribute__((constructor)) static void run(void) {}\nint ready;\n",
            &["-fno-common"],
        );
        let library = archive_of_named(&[
            ("a.o", &table),
            ("b.rcgu.o", &entry("rust")),
            ("c.o", &entry("other")),
            ("d.rcgu.o", &runs),
            (
                "e.rcgu.o",
                &compiled("e.c", "int unasked;", &["-fno-common"]),
            ),
        ]);
        let own = own_objects(&library, &called_one(), 0, no_sqlite).unwrap();
        let names = plain_names(&own.objects);
        assert_eq!(names[1..], [["rust.hex0"], ["ready.hex0"]]);
    }

    #[test]
    fn a_name_with_a_version_keeps_it_at_its_end() {
        // Attack round 21: `.symver` of C for Linux.
        let library = archive_of(&[
            elf_of(&["hex_export_a_one", "?parse", "?dump@V1"]),
            elf_of(&["parse@@V2", "dump@V1"]),
        ]);
        let called = HashSet::from([b"hex_export_a_one".to_vec()]);
        let own = own_objects(&library, &called, 0, no_sqlite).unwrap();
        assert_eq!(
            names_in(&own.objects),
            [
                vec!["hex_export_a_one", "?parse.hex0", "?dump.hex0@V1"],
                vec!["parse.hex0@@V2", "dump.hex0@V1"],
            ]
        );
    }

    #[test]
    fn what_stands_for_windows_is_a_library_of_its_own() {
        // Attack round 21: the whole library was linked again for these, so
        // `usleep` of one crate was taken for the system's in another.
        let import = |name: &str| {
            let names = format!("{name}\0KERNEL32.dll\0");
            let mut data = vec![0, 0, 0xff, 0xff, 0, 0, 0x64, 0x86, 0, 0, 0, 0];
            data.extend((names.len() as u32).to_le_bytes());
            // No ordinal; code, by its name.
            data.extend([0, 0, 4, 0]);
            data.extend(names.bytes());
            data
        };
        let (sleep, exit) = (import("Sleep"), import("ExitProcess"));
        let library = archive_of(&[elf_of(&["hex_export_a_one"]), sleep.clone(), exit.clone()]);
        let called = HashSet::from([b"hex_export_a_one".to_vec()]);
        let own = own_objects(&library, &called, 0, no_sqlite).unwrap();
        assert_eq!(names_in(&own.objects), [["hex_export_a_one"]]);
        let imports = own.imports.unwrap();
        let archive = ArchiveFile::parse(imports.as_slice()).unwrap();
        let mut found = Vec::new();
        for symbol in archive.symbols().unwrap().unwrap() {
            let symbol = symbol.unwrap();
            let member = archive.member(symbol.offset()).unwrap();
            found.push((
                String::from_utf8_lossy(symbol.name()).into_owned(),
                member.data(imports.as_slice()).unwrap() == sleep,
            ));
        }
        assert_eq!(
            found,
            [
                ("__imp_Sleep".to_string(), true),
                ("Sleep".to_string(), true),
                ("__imp_ExitProcess".to_string(), false),
                ("ExitProcess".to_string(), false),
            ]
        );
        assert_eq!(archive.members().count(), 2);
    }

    /// The runtime has mimalloc, and two of them would share the place of
    /// their state.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_program_for_macos_has_one_mimalloc() {
        let library = archive_of(&[
            compiled(
                "one.c",
                "int parse(void); void *mi_malloc(unsigned long n); int shared_size;\n\
                 void *hex_export_a_one(void) { return mi_malloc(parse() + shared_size); }",
                &["-fcommon"],
            ),
            compiled("two.c", "int parse(void) { return 1; }", &[]),
            compiled(
                "three.c",
                "void *mi_theap_malloc(void *h, unsigned long n) { return h; }\n\
                 void *mi_malloc(unsigned long n) { return mi_theap_malloc(0, n); }",
                &[],
            ),
        ]);
        let called = HashSet::from([b"_hex_export_a_one".to_vec()]);
        let own = own_objects(&library, &called, 0, no_sqlite).unwrap();
        let mut names = names_in(&own.objects);
        names.iter_mut().for_each(|names| names.sort());
        assert_eq!(
            names,
            [
                vec![
                    "=_shared_size.hex0",
                    "?_mi_malloc",
                    "?_parse.hex0",
                    "_hex_export_a_one",
                ],
                vec!["_parse.hex0"],
            ]
        );
    }
}
