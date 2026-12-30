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
//! Three things are the whole program's and stay so ([`shared`]). A library
//! that has a `malloc` of its own replaces the C library's, which gives out
//! memory that the crate frees. On macOS mimalloc 3 keeps its state for a
//! thread in a fixed place, so there is one in a program: the runtime's. And
//! a program there has at most three functions that find what to run when a
//! panic unwinds; Rust's is the same in every version of it ([`PERSONALITY`]).
//!
//! The code of an object does not know the names, only the numbers of its
//! symbols, so only the table of the names is written again, at the end of
//! the object. The linker gets the objects that the program needs, and no
//! archive: which ones those are is found here as a linker finds it, from
//! the names that are asked for.

use std::collections::{HashMap, HashSet};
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
            if !symbol.defined && object.plain(symbol.name).starts_with(EXPORT) {
                found.insert(symbol.name.to_vec());
            }
        }
    }
    Ok(found)
}

/// The objects of the library `archive` that the functions `called` need,
/// in which every name of the library's own ends in `suffix`.
pub(crate) fn own_objects(
    archive: &[u8],
    called: &HashSet<Vec<u8>>,
    suffix: &str,
) -> Result<Vec<Vec<u8>>, String> {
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
    // Which object has a name: the first one, as for a linker.
    let mut owner: HashMap<&[u8], usize> = HashMap::new();
    for (i, object) in objects.iter().enumerate() {
        for symbol in object.symbols.iter().filter(|s| s.defined) {
            owner.entry(symbol.name).or_insert(i);
            let name = object.plain(symbol.name);
            if let Some(name) = RUNTIME.iter().find(|n| n.as_bytes() == name) {
                return Err(format!(
                    "it defines `{name}`, which is a function of Hex's runtime that `hex-ffi` \
                     calls; give it another name"
                ));
            }
        }
    }
    let mut needed: Vec<usize> = (called.iter())
        .filter_map(|name| owner.get(name.as_slice()).copied())
        .collect();
    let mut taken = vec![false; objects.len()];
    while let Some(i) = needed.pop() {
        if std::mem::replace(&mut taken[i], true) {
            continue;
        }
        for symbol in objects[i].symbols.iter().filter(|s| !s.defined) {
            needed.extend(owner.get(symbol.name).filter(|&&i| !taken[i]));
        }
    }
    Ok((objects.iter().zip(taken))
        .filter(|(_, taken)| *taken)
        .map(|(object, _)| {
            object.renamed(suffix, |name| {
                let plain = object.plain(name);
                let one = plain.starts_with(EXPORT)
                    || shared(plain)
                    || object.is_for_macos() && plain == PERSONALITY;
                owner.contains_key(name) && !one
            })
        })
        .collect())
}

/// An object file, and the names in it that a linker sees.
struct Object<'a> {
    data: &'a [u8],
    symbols: Vec<Symbol<'a>>,
    table: Table,
}

struct Symbol<'a> {
    name: &'a [u8],
    /// Where the object says which name it is.
    at: usize,
    defined: bool,
}

/// Where in an object its names are, and where it says so.
enum Table {
    Elf {
        names: Range<usize>,
        section: usize,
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
        use object::elf::{FileHeader64, SectionHeader64, Sym64, SHN_UNDEF, SHT_SYMTAB, STB_LOCAL};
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
        let mut symbols = Vec::new();
        for (i, symbol) in table.enumerate() {
            if symbol.st_bind() != STB_LOCAL && symbol.st_name(endian) != 0 {
                symbols.push(Symbol {
                    name: symbol.name(endian, table.strings())?,
                    at: start + i.0 * size_of::<Sym64<Endianness>>(),
                    defined: symbol.st_shndx(endian) != SHN_UNDEF,
                });
            }
        }
        let names = sections.section(table.string_section())?;
        let from = names.sh_offset(endian) as usize;
        let section = header.e_shoff(endian) as usize
            + table.string_section().0 * size_of::<SectionHeader64<Endianness>>();
        Ok(Some(Object {
            data,
            symbols,
            table: Table::Elf {
                names: from..from + names.sh_size(endian) as usize,
                section,
            },
        }))
    }

    fn macho(data: &'a [u8]) -> object::Result<Option<Object<'a>>> {
        use object::macho::{MachHeader64, Nlist64, LC_SYMTAB, N_EXT, N_STAB, N_TYPE, N_UNDF};
        use object::read::macho::{MachHeader, Nlist};
        use object::Endianness;

        let header = MachHeader64::<Endianness>::parse(data, 0)?;
        let endian = header.endian()?;
        let mut commands = header.load_commands(endian, data, 0)?;
        let mut command_at = size_of::<MachHeader64<Endianness>>();
        while let Some(command) = commands.next()? {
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
                    // One that C leaves to be shared has its size there.
                    defined: kind & N_TYPE != N_UNDF.0 || symbol.n_value(endian) != 0,
                });
            }
            let from = symtab.stroff.get(endian) as usize;
            return Ok(Some(Object {
                data,
                symbols,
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
        use object::pe::{IMAGE_SYM_CLASS_EXTERNAL, IMAGE_SYM_CLASS_WEAK_EXTERNAL};
        use object::read::coff::Symbol as _;

        let mut after = 0;
        let header = H::parse(data, &mut after)?;
        let table = header.symbols(data)?;
        // What stands for a function of a DLL is part of one table with the
        // others of its library, which the linker finds by the archive that
        // they are in.
        for section in header.sections(data, after)?.iter() {
            if section.name.starts_with(b".idata") {
                return Ok(None);
            }
        }
        let start = header.pointer_to_symbol_table() as usize;
        let mut symbols = Vec::new();
        for (i, symbol) in table.iter() {
            let weak = symbol.storage_class() == IMAGE_SYM_CLASS_WEAK_EXTERNAL;
            if weak || symbol.storage_class() == IMAGE_SYM_CLASS_EXTERNAL {
                symbols.push(Symbol {
                    name: symbol.name(table.strings())?,
                    at: i.0 * size,
                    defined: weak || symbol.section_number().0 != 0 || symbol.value() != 0,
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
        self.is_for_macos()
            && (self.symbols.iter()).any(|s| s.defined && self.plain(s.name) == b"mi_theap_malloc")
    }

    /// The object with `suffix` after each name that is `own`.
    fn renamed(&self, suffix: &str, own: impl Fn(&[u8]) -> bool) -> Vec<u8> {
        let mut out = self.data.to_vec();
        for symbol in self.symbols.iter().filter(|s| s.defined) {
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
        let mut names = self.data[old].to_vec();
        if let Table::Coff { .. } = self.table {
            names.resize(names.len().max(4), 0);
        }
        let mut changed = Vec::new();
        for symbol in self.symbols.iter().filter(|s| own(s.name)) {
            changed.push((symbol.at, names.len() as u32));
            names.extend(symbol.name);
            names.extend(suffix.bytes());
            names.push(0);
        }
        if changed.is_empty() {
            return out;
        }
        names.resize(names.len().next_multiple_of(8), 0);
        let size = names.len();
        out.resize(out.len().next_multiple_of(8), 0);
        let end = out.len();
        let put = |out: &mut Vec<u8>, at: usize, bytes: &[u8]| {
            out[at..at + bytes.len()].copy_from_slice(bytes);
        };
        match &self.table {
            Table::Elf { section, .. } => {
                for (at, name) in changed {
                    put(&mut out, at, &name.to_le_bytes());
                }
                // `sh_offset`, then `sh_size`.
                put(&mut out, section + 24, &(end as u64).to_le_bytes());
                put(&mut out, section + 32, &(size as u64).to_le_bytes());
            }
            Table::MachO { command, .. } => {
                for (at, name) in changed {
                    put(&mut out, at, &name.to_le_bytes());
                }
                // `stroff`, then `strsize`.
                put(&mut out, command + 16, &(end as u32).to_le_bytes());
                put(&mut out, command + 20, &(size as u32).to_le_bytes());
            }
            Table::Coff {
                symbols, pointer, ..
            } => {
                let mut table = self.data[symbols.clone()].to_vec();
                for (at, name) in changed {
                    // Four bytes of 0 say that a number follows.
                    put(&mut table, at, &[0; 4]);
                    put(&mut table, at + 4, &name.to_le_bytes());
                }
                put(&mut names, 0, &(size as u32).to_le_bytes());
                put(&mut out, *pointer, &(end as u32).to_le_bytes());
                out.extend(table);
            }
        }
        out.extend(names);
        out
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
            let used = if s.defined { "" } else { "?" };
            format!("{used}{}", String::from_utf8_lossy(s.name))
        };
        (objects.iter())
            .map(|data| {
                let object = Object::read(data).unwrap().unwrap();
                object.symbols.iter().map(name).collect()
            })
            .collect()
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
        let own = own_objects(&library, &called, ".hex0").unwrap();
        // The second object is not asked for.
        assert_eq!(
            names_in(&own),
            [
                vec!["hex_export_a_one", "?parse.hex0", "?hex_alloc", "?malloc"],
                vec!["parse.hex0", "rust_eh_personality.hex0", "?deep.hex0"],
                vec!["deep.hex0", "malloc", "_Znwm", "?sqlite3_open"],
            ]
        );
        assert!(own_objects(&library, &HashSet::new(), ".hex0")
            .unwrap()
            .is_empty());
        assert!(own_objects(b"no archive", &called, "").is_err());
    }

    #[test]
    fn what_cannot_be_linked_alone_is_an_error() {
        let runtime = archive_of(&[elf_of(&["hex_alloc"])]);
        let said = own_objects(&runtime, &HashSet::new(), "").unwrap_err();
        assert!(said.contains("it defines `hex_alloc`"), "{said}");
        let bitcode = archive_of(&[b"BC\xc0\xde0000".to_vec()]);
        let said = own_objects(&bitcode, &HashSet::new(), "").unwrap_err();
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

    /// The runtime has mimalloc, and two of them would share the place of
    /// their state.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_program_for_macos_has_one_mimalloc() {
        let dir = crate::cli::TempDir::new("hex-names").unwrap();
        let object = |name: &str, text: &str| {
            let (source, out) = (dir.path().join("a.c"), dir.path().join(name));
            std::fs::write(&source, text).unwrap();
            let built = (std::process::Command::new("cc").arg("-c"))
                .args([&source, std::path::Path::new("-o"), &out])
                .status()
                .unwrap();
            assert!(built.success());
            let mut data = std::fs::read(out).unwrap();
            data.resize(data.len().next_multiple_of(8), 0);
            data
        };
        let library = archive_of(&[
            object(
                "one.o",
                "int parse(void); void *mi_malloc(unsigned long n); int shared_size;\n\
                 void *hex_export_a_one(void) { return mi_malloc(parse() + shared_size); }",
            ),
            object("two.o", "int parse(void) { return 1; }"),
            object(
                "three.o",
                "void *mi_theap_malloc(void *h, unsigned long n) { return h; }\n\
                 void *mi_malloc(unsigned long n) { return mi_theap_malloc(0, n); }",
            ),
        ]);
        let called = HashSet::from([b"_hex_export_a_one".to_vec()]);
        let own = own_objects(&library, &called, ".hex0").unwrap();
        let mut names = names_in(&own);
        names.iter_mut().for_each(|names| names.sort());
        assert_eq!(
            names,
            [
                vec![
                    "?_mi_malloc",
                    "?_parse.hex0",
                    "_hex_export_a_one",
                    "_shared_size.hex0"
                ],
                vec!["_parse.hex0"],
            ]
        );
    }
}
