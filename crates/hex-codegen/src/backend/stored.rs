//! A compiled function as the cache holds it (D406): its code, and what
//! each relocation refers to by what it is instead of by number, as the
//! numbers of the next build are others. Numbers take as few bytes as they
//! need (LEB128), and each runtime function is named once.

use std::collections::HashMap;

use cranelift_codegen::binemit::Reloc;
use cranelift_module::ModuleRelocTarget;

use super::{Code, Use};
use crate::key::Ref;

/// What a function's code is made of, read from the cache.
pub(super) struct Stored<'a> {
    pub bytes: &'a [u8],
    pub alignment: u64,
    pub size: u32,
    pub pads: Vec<[u32; 3]>,
    pub uses: Vec<Use>,
    pub relocs: Vec<StoredReloc<'a>>,
}

pub(super) struct StoredReloc<'a> {
    pub offset: u32,
    pub kind: Reloc,
    pub addend: i64,
    pub target: Target<'a>,
}

pub(super) enum Target<'a> {
    Ref(Ref),
    /// One of [`Stored::uses`].
    Use(usize),
    Runtime(&'a str),
    /// The coverage counters.
    Cover,
}

/// What a relocation of a compiled function names, by the number that
/// Cranelift's module gave it.
pub(super) type Names = HashMap<(u32, u32), Name>;

pub(super) enum Name {
    Ref(Ref),
    Use(Use),
    Runtime(&'static str),
    Cover,
}

/// The relocations the two processors use, by their number in the cache.
const KINDS: &[Reloc] = &[
    Reloc::Abs8,
    Reloc::Arm64Call,
    Reloc::Aarch64AdrPrelPgHi21,
    Reloc::Aarch64AddAbsLo12Nc,
    Reloc::Aarch64AdrGotPage21,
    Reloc::Aarch64Ld64GotLo12Nc,
    Reloc::X86PCRel4,
    Reloc::X86CallPCRel4,
    Reloc::X86CallPLTRel4,
    Reloc::X86GOTPCRel4,
    Reloc::Abs4,
];

/// The function for the cache, or `None` when its code refers to something
/// that has no place there: it is then compiled in each build.
pub(super) fn write(code: &Code, uses: &[Use], refs: &[Ref], names: &Names) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(64 + code.bytes.len() + 24 * code.relocs.len());
    number(&mut out, code.alignment);
    number(&mut out, u64::from(code.size));
    text(&mut out, &code.bytes);
    number(&mut out, code.pads.len() as u64);
    for n in code.pads.iter().flatten() {
        number(&mut out, u64::from(*n));
    }
    number(&mut out, uses.len() as u64);
    for used in uses {
        match used {
            Use::NoReuse => out.push(0),
            Use::Bytes(t) => {
                out.push(1);
                text(&mut out, t.as_bytes());
            }
        }
    }
    let places: HashMap<Ref, usize> = refs.iter().enumerate().map(|(n, r)| (*r, n)).collect();
    let mut symbols: Vec<&'static str> = Vec::new();
    let mut relocs = Vec::with_capacity(8 * code.relocs.len());
    for reloc in &code.relocs {
        let ModuleRelocTarget::User { namespace, index } = reloc.name else {
            debug_assert!(false, "a relocation to {:?}", reloc.name);
            return None;
        };
        let Some(kind) = KINDS.iter().position(|kind| *kind == reloc.kind) else {
            debug_assert!(false, "a relocation of kind {:?}", reloc.kind);
            return None;
        };
        let (target, n) = match names.get(&(namespace, index))? {
            Name::Ref(r) => (0, *places.get(r)?),
            Name::Use(used) => (1, uses.iter().position(|u| u == used)?),
            Name::Runtime(symbol) => {
                let known = symbols.iter().position(|s| s == symbol);
                let n = known.unwrap_or_else(|| {
                    symbols.push(symbol);
                    symbols.len() - 1
                });
                (2, n)
            }
            Name::Cover => (3, 0),
        };
        number(&mut relocs, u64::from(reloc.offset));
        relocs.push((kind << 2) as u8 | target);
        number(&mut relocs, n as u64);
        // The sign in the lowest bit, as an addend is a small number of
        // either sign.
        let addend = reloc.addend;
        number(&mut relocs, ((addend << 1) ^ (addend >> 63)) as u64);
    }
    number(&mut out, symbols.len() as u64);
    for symbol in symbols {
        text(&mut out, symbol.as_bytes());
    }
    number(&mut out, code.relocs.len() as u64);
    out.extend_from_slice(&relocs);
    Some(out)
}

fn number(out: &mut Vec<u8>, mut n: u64) {
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn text(out: &mut Vec<u8>, text: &[u8]) {
    number(out, text.len() as u64);
    out.extend_from_slice(text);
}

/// What [`write`] wrote for a function whose key has `refs`; `None` when it
/// is not whole, so that the function is compiled.
pub(super) fn read<'a>(blob: &'a [u8], refs: &[Ref]) -> Option<Stored<'a>> {
    let mut r = Reader(blob);
    let alignment = r.number()?;
    let size = r.small()?;
    let bytes = r.text()?;
    let pads = (0..r.number()?)
        .map(|_| Some([r.small()?, r.small()?, r.small()?]))
        .collect::<Option<_>>()?;
    let uses: Vec<Use> = (0..r.number()?)
        .map(|_| {
            Some(match r.byte()? {
                0 => Use::NoReuse,
                1 => Use::Bytes(std::str::from_utf8(r.text()?).ok()?.to_string()),
                _ => return None,
            })
        })
        .collect::<Option<_>>()?;
    let symbols: Vec<&str> = (0..r.number()?)
        .map(|_| std::str::from_utf8(r.text()?).ok())
        .collect::<Option<_>>()?;
    let relocs = (0..r.number()?)
        .map(|_| {
            let offset = r.small()?;
            let how = r.byte()?;
            let n = r.small()? as usize;
            let addend = r.number()?;
            Some(StoredReloc {
                offset,
                kind: *KINDS.get(usize::from(how >> 2))?,
                addend: (addend >> 1) as i64 ^ -((addend & 1) as i64),
                target: match how & 3 {
                    0 => Target::Ref(*refs.get(n)?),
                    1 => Target::Use((n < uses.len()).then_some(n)?),
                    2 => Target::Runtime(symbols.get(n)?),
                    _ => Target::Cover,
                },
            })
        })
        .collect::<Option<_>>()?;
    r.0.is_empty().then_some(Stored {
        bytes,
        alignment,
        size,
        pads,
        uses,
        relocs,
    })
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn number(&mut self) -> Option<u64> {
        let mut n = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            n |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some(n);
            }
        }
        None
    }

    fn small(&mut self) -> Option<u32> {
        self.number()?.try_into().ok()
    }

    fn text(&mut self) -> Option<&'a [u8]> {
        let length = self.number()?.try_into().ok()?;
        self.take(length)
    }
}

#[cfg(test)]
mod tests {
    use cranelift_module::ModuleReloc;

    use super::*;

    #[test]
    fn numbers_of_any_size_are_read_back() {
        let mut out = Vec::new();
        let numbers = [0, 1, 127, 128, 300, u64::from(u32::MAX), u64::MAX];
        for n in numbers {
            number(&mut out, n);
        }
        let mut r = Reader(&out);
        for n in numbers {
            assert_eq!(r.number(), Some(n));
        }
        assert_eq!(r.number(), None);
        assert_eq!(Reader(&[0xff; 12]).number(), None, "never ends");
    }

    #[test]
    fn a_function_is_read_back_as_it_was_written() {
        let refs = [
            Ref::Function(crate::ir::FuncId(7)),
            Ref::String(crate::ir::StrId(9)),
        ];
        let uses = [Use::Bytes("main.hex".to_string()), Use::NoReuse];
        let names = Names::from([
            ((0, 1), Name::Ref(refs[0])),
            ((1, 1), Name::Ref(refs[1])),
            ((1, 2), Name::Use(uses[1].clone())),
            ((0, 2), Name::Runtime("hex_dec")),
            ((1, 3), Name::Cover),
        ]);
        let targets = [(0, 1), (1, 1), (1, 2), (0, 2), (0, 2), (1, 3)];
        let addends = [0, -4, 4, i64::MIN, i64::MAX, 1 << 40];
        let code = Code {
            bytes: vec![1, 2, 3].into(),
            alignment: 16,
            relocs: (targets.iter().zip(addends).enumerate())
                .map(|(i, ((namespace, index), addend))| ModuleReloc {
                    offset: 1000 * i as u32,
                    kind: KINDS[i],
                    name: ModuleRelocTarget::user(*namespace, *index),
                    addend,
                })
                .collect(),
            size: 3,
            pads: vec![[1, 200, 70_000]],
        };
        let blob = write(&code, &uses, &refs, &names).unwrap();
        let read_back = read(&blob, &refs).unwrap();
        assert_eq!(read_back.bytes, [1, 2, 3]);
        assert_eq!((read_back.alignment, read_back.size), (16, 3));
        assert_eq!(read_back.pads, code.pads);
        assert_eq!(read_back.uses, uses);
        assert_eq!(read_back.relocs.len(), 6);
        for (i, reloc) in read_back.relocs.iter().enumerate() {
            assert_eq!(reloc.offset, 1000 * i as u32);
            assert_eq!(reloc.kind, KINDS[i]);
            assert_eq!(reloc.addend, addends[i]);
            let right = match (i, &reloc.target) {
                (0 | 1, Target::Ref(r)) => *r == refs[i],
                (2, Target::Use(n)) => *n == 1,
                (3 | 4, Target::Runtime(symbol)) => *symbol == "hex_dec",
                (5, Target::Cover) => true,
                _ => false,
            };
            assert!(right, "relocation {i}");
        }
        for end in 0..blob.len() {
            assert!(read(&blob[..end], &refs).is_none(), "cut at {end}");
        }
    }
}
