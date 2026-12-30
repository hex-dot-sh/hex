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
//!   file adds. Such a section is the library's too.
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
//!   asks its own for more than that has ([`without_sqlite`]).
//! - The environment. Rust's standard library has a lock for it, of which
//!   each crate has one, so what sets a variable is a function of the
//!   runtime that needs none ([`ENVIRONMENT`]).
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
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;

use object::read::archive::ArchiveFile;
use object::read::coff::CoffHeader;
use object::FileKind;

/// The start of the names of the functions that Hex calls.
const EXPORT: &[u8] = b"hex_export_";

/// The functions of the runtime that `hex-ffi` calls, from inside the
/// library of the crate.
const RUNTIME: [&str; 12] = [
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
    "hex_blocking",
];

/// The functions of the C library that change the environment, and those of
/// the runtime in their place, which never free what another thread may be
/// reading. On Windows the system has a lock of its own.
const ENVIRONMENT: [(&str, &str); 3] = [
    ("setenv", "hex_setenv"),
    ("unsetenv", "hex_unsetenv"),
    ("putenv", "hex_putenv"),
];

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

/// The same in C++: `operator new`, `new[]`, `delete` and `delete[]`.
const NEW: [&[u8]; 4] = [b"_Znw", b"_Zna", b"_Zdl", b"_Zda"];

/// The function that finds what to run when a panic unwinds (D379). In an
/// object for macOS it gives way to the runtime's, which does the same.
const PERSONALITY: &[u8] = b"rust_eh_personality";

/// Whether `name`, as C has it, is the whole program's, also when a library
/// defines it.
fn shared(name: &[u8]) -> bool {
    MALLOC.iter().any(|m| m.as_bytes() == name) || NEW.iter().any(|new| name.starts_with(new))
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
/// in which every name of the library's own ends in `suffix`. `sqlite` gives
/// the functions that the runtime's SQLite has.
pub(crate) fn own_objects(
    archive: &[u8],
    called: &HashSet<Vec<u8>>,
    suffix: &str,
    sqlite: impl FnOnce() -> Result<HashSet<Vec<u8>>, String>,
) -> Result<Own, String> {
    let said = |e: object::Error| e.to_string();
    let mut objects = Vec::new();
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
        objects.extend(Object::read(data)?.filter(|object| !object.is_mimalloc_for_macos()));
    }
    without_sqlite(&mut objects, sqlite)?;
    let owner = owners(&objects)?;
    let taken = taken(&objects, &owner, called);
    // The sections whose start or end some object asks for.
    let mut gathered = HashSet::new();
    for object in &objects {
        let used = object.symbols.iter().filter(|s| s.is == Is::Used);
        let asked = used.filter(|s| !owner.contains_key(s.name));
        gathered.extend(asked.filter_map(|s| object.gathered(s.name).map(|(_, section)| section)));
    }
    let symbol = |object: &Object, symbol: &Symbol| {
        let (name, plain) = (symbol.name, object.plain(symbol.name));
        if symbol.is == Is::Group || owner.contains_key(name) {
            let one = plain.starts_with(EXPORT)
                || shared(plain)
                || object.is_for_macos() && plain == PERSONALITY;
            return (!one).then(|| [name, suffix.as_bytes()].concat());
        }
        if let Some((before, section)) = object.gathered(name) {
            return Some([before, &object.own_section(section, suffix)].concat());
        }
        let (_, ours) = (ENVIRONMENT.iter())
            .filter(|_| !matches!(object.table, Table::Coff { .. }))
            .find(|(c, _)| c.as_bytes() == plain)?;
        Some([&name[..name.len() - plain.len()], ours.as_bytes()].concat())
    };
    let section = |object: &Object, section: &[u8]| {
        let own = match object.table {
            Table::Coff { .. } => is_ordered(section),
            _ => gathered.contains(section),
        };
        own.then(|| object.own_section(section, suffix))
    };
    let taken = || (objects.iter().zip(&taken)).filter(|(_, taken)| **taken);
    Ok(Own {
        malloc: taken().any(|(object, _)| object.defines(b"malloc")),
        objects: taken()
            .map(|(object, _)| object.renamed(|s| symbol(object, s), |s| section(object, s)))
            .collect(),
    })
}

/// What a program links of the library of a native crate.
#[derive(Debug)]
pub(crate) struct Own {
    pub(crate) objects: Vec<Vec<u8>>,
    /// Whether it has a `malloc` for the whole program.
    pub(crate) malloc: bool,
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
            match owner.entry(symbol.name) {
                Entry::Vacant(entry) => {
                    entry.insert((i, symbol.is));
                }
                Entry::Occupied(mut entry) => {
                    if entry.get().1 == Is::Common && symbol.is == Is::Defined {
                        entry.insert((i, symbol.is));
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
/// has. Data that no object taken so far fills is asked for as well.
fn taken(
    objects: &[Object],
    owner: &HashMap<&[u8], (usize, Is)>,
    called: &HashSet<Vec<u8>>,
) -> Vec<bool> {
    let mut taken = vec![false; objects.len()];
    let mut has: HashMap<&[u8], Is> = HashMap::new();
    let mut first: Vec<&[u8]> = called.iter().map(Vec::as_slice).collect();
    first.sort_unstable();
    let mut asked: VecDeque<(&[u8], Is)> = first.into_iter().map(|n| (n, Is::Used)).collect();
    while let Some((name, how)) = asked.pop_front() {
        let Some(&(i, is)) = owner.get(name) else {
            continue;
        };
        let enough = match has.get(name) {
            Some(Is::Defined) => true,
            Some(_) => how == Is::Used,
            None => false,
        };
        if enough || taken[i] || how == Is::Common && is == Is::Common {
            continue;
        }
        taken[i] = true;
        for symbol in &objects[i].symbols {
            match symbol.is {
                Is::Defined => {
                    has.insert(symbol.name, Is::Defined);
                }
                Is::Common => {
                    has.entry(symbol.name).or_insert(Is::Common);
                    asked.push_back((symbol.name, Is::Common));
                }
                Is::Used => asked.push_back((symbol.name, Is::Used)),
                Is::Group => {}
            }
        }
    }
    taken
}

/// Whether a linker for Windows puts the section `name` in order among
/// others by what is after its `$`, and it is none that compilers write: so
/// a program there makes a table to which every file adds.
fn is_ordered(name: &[u8]) -> bool {
    const KNOWN: [&[u8]; 24] = [
        b".text",
        b".data",
        b".rdata",
        b".bss",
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
    let of = name.iter().position(|b| *b == b'$').map(|at| &name[..at]);
    of.is_some_and(|of| !of.is_empty() && !KNOWN.contains(&of))
}

/// An object file, and the names in it that a linker sees.
struct Object<'a> {
    data: &'a [u8],
    symbols: Vec<Symbol<'a>>,
    /// The name of each section, on macOS `__DATA$plugs` with that of its
    /// segment, and where the object says it.
    sections: Vec<(Vec<u8>, usize)>,
    table: Table,
}

struct Symbol<'a> {
    name: &'a [u8],
    /// Where the object says which name it is.
    at: usize,
    is: Is,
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
            STB_LOCAL,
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
            N_UNDF,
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
                });
            }
            let from = symtab.stroff.get(endian) as usize;
            return Ok(Some(Object {
                data,
                symbols,
                sections,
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
        // What stands for a function of a DLL is part of one table with the
        // others of its library, which the linker finds by the archive that
        // they are in.
        let mut sections = Vec::new();
        for (i, section) in header.sections(data, after)?.iter().enumerate() {
            if section.name.starts_with(b".idata") {
                return Ok(None);
            }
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

    /// The section whose start or end the name `name` is, as a linker gives
    /// it, and what comes before the section in it: `plugs` of
    /// `__start_plugs`. A section that compilers write is the whole
    /// program's. On Windows a table has its start and end in sections of
    /// its own ([`is_ordered`]).
    fn gathered<'n>(&self, name: &'n [u8]) -> Option<(&'n [u8], &'n [u8])> {
        let starts: &[&[u8]] = match self.table {
            Table::Elf { .. } => &[b"__start_", b"__stop_"],
            Table::MachO { .. } => &[b"section$start$", b"section$end$"],
            Table::Coff { .. } => &[],
        };
        let before = starts.iter().find(|before| name.starts_with(before))?;
        let (before, section) = name.split_at(before.len());
        let known = match self.table {
            Table::MachO { .. } => {
                let at = section.iter().position(|b| *b == b'$')?;
                const KNOWN: [&[u8]; 20] = [
                    b"__text",
                    b"__const",
                    b"__data",
                    b"__bss",
                    b"__common",
                    b"__cstring",
                    b"__ustring",
                    b"__cfstring",
                    b"__literal",
                    b"__eh_frame",
                    b"__compact_unwind",
                    b"__unwind_info",
                    b"__gcc_except_tab",
                    b"__mod_init_func",
                    b"__mod_term_func",
                    b"__thread_",
                    b"__objc_",
                    b"__swift5_",
                    b"__got",
                    b"__stubs",
                ];
                KNOWN
                    .iter()
                    .any(|known| section[at + 1..].starts_with(known))
            }
            _ => section.is_empty(),
        };
        (!known).then_some((before, section))
    }

    /// The name of the section `name` when it is the library's of `suffix`:
    /// one that a linker still takes for the start of a table.
    fn own_section(&self, name: &[u8], suffix: &str) -> Vec<u8> {
        let word = suffix.replace('.', "_");
        match self.table {
            Table::Elf { .. } => [name, word.as_bytes()].concat(),
            Table::Coff { .. } => {
                let at = name.iter().position(|b| *b == b'$').unwrap_or(name.len());
                [&name[..at], word.as_bytes(), &name[at..]].concat()
            }
            // Room for 16 bytes.
            Table::MachO { .. } => {
                let at = name.iter().position(|b| *b == b'$').map_or(0, |at| at + 1);
                let (segment, section) = name.split_at(at);
                if section.len() + word.len() <= 16 {
                    return [name, word.as_bytes()].concat();
                }
                let hash = (section.iter()).fold(0x811C_9DC5_u32, |hash, b| {
                    (hash ^ u32::from(*b)).wrapping_mul(0x0100_0193)
                });
                [segment, format!("{hash:08x}{word}").as_bytes()].concat()
            }
        }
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
                for (at, name) in sections {
                    let from = name.iter().position(|b| *b == b'$').map_or(0, |at| at + 1);
                    let mut field = name[from..].to_vec();
                    field.resize(16, 0);
                    put(&mut out, at, &field);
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
        let mut archive = b"!<arch>\n".to_vec();
        for object in objects {
            archive.extend(format!("{:<48}{:<10}`\n", "a.o/", object.len()).bytes());
            archive.extend(object);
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
        let own = own_objects(&library, &called, ".hex0", no_sqlite).unwrap();
        // The second object is not asked for.
        assert_eq!(
            names_in(&own.objects),
            [
                vec!["hex_export_a_one", "?parse.hex0", "?hex_alloc", "?malloc"],
                vec!["parse.hex0", "rust_eh_personality.hex0", "?deep.hex0"],
                vec!["deep.hex0", "malloc", "_Znwm", "?sqlite3_open"],
            ]
        );
        let none = own_objects(&library, &HashSet::new(), ".hex0", no_sqlite).unwrap();
        assert!(none.objects.is_empty() && !none.malloc && own.malloc);
        assert!(own_objects(b"no archive", &called, "", no_sqlite).is_err());
    }

    #[test]
    fn what_cannot_be_linked_alone_is_an_error() {
        let runtime = archive_of(&[elf_of(&["hex_alloc"])]);
        let said = own_objects(&runtime, &HashSet::new(), "", no_sqlite).unwrap_err();
        assert!(said.contains("it defines `hex_alloc`"), "{said}");
        let bitcode = archive_of(&[b"BC\xc0\xde0000".to_vec()]);
        let said = own_objects(&bitcode, &HashSet::new(), "", no_sqlite).unwrap_err();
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
        let own = own_objects(&library, &called_one(), ".hex0", no_sqlite).unwrap();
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
             int hex_export_a_one(void) {{ return first + later + setenv(\"A\", \"b\", 1); }}\n"
        );
        let library = archive_of(&[compiled("a.c", &text, &[])]);
        let own = own_objects(&library, &called_one(), ".hex7", no_sqlite).unwrap();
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
        // What asks for them, and the function that changes the environment,
        // which is the runtime's.
        assert_eq!(
            plain_names(&own.objects),
            [match macos {
                true => vec![
                    "?hex_setenv",
                    "?section$start$__DATA$0359c2ff_hex7",
                    "?section$start$__DATA$plugs_hex7",
                    "hex_export_a_one",
                ],
                false => vec![
                    "?__start_plugs_for_later_hex7",
                    "?__start_plugs_hex7",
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
        let own = own_objects(&library, &called_one(), ".hex0", no_sqlite).unwrap();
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
        let own = own_objects(&library("?strlen"), &called, ".hex0", has).unwrap();
        assert_eq!(
            names_in(&own.objects),
            [["hex_export_a_one", "?sqlite3_open_v2", "?strlen"]]
        );
        // The runtime's has no encryption.
        let own = own_objects(&library("?sqlite3_key"), &called, ".hex0", has).unwrap();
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
        for name in [".plugs$a", ".linkme_X$b", "plugs$"] {
            assert!(is_ordered(name.as_bytes()), "{name}");
        }
        for name in [
            ".text$_ZN1aC1Ev",
            ".CRT$XCU",
            ".tls$",
            ".data",
            "$a",
            ".debug$S",
        ] {
            assert!(!is_ordered(name.as_bytes()), "{name}");
        }
        assert_eq!(place_of_name(1234), b"/1234");
        assert_eq!(place_of_name(10_000_000), b"//AAmJaA");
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
        let own = own_objects(&library, &called, ".hex0", no_sqlite).unwrap();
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
