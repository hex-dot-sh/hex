//! How an array stores its elements (§7).
//!
//! Each element is stored at its natural size, and a compound value is a
//! pointer to its object, but for one kind (D364): a record whose fields
//! are all numbers, `bool` or `char`, at most [`FIELDS`] of them, is stored
//! **flat**, its fields one after another, each in 8 bytes as in the
//! record's object. Such an array needs no allocation for each element,
//! holds no objects to count or release, and is read in the order of its
//! memory.
//!
//! Everywhere else the record is an object as before. Reading an element
//! makes one of the fields, and storing an element reads the fields of
//! one; where the record does not leave the function, which inlining makes
//! the common case, [`crate::parts`] turns that object into plain
//! variables, and the fields nothing reads are not read from the array
//! either. `xs[i].f` and `xs[i].f = v` touch the one field.
//!
//! A flat array is no new layout for the runtime or the backends: its
//! elements are `8 * n` bytes of no object, and a field is read and written
//! as an element of an array of the field's type, at the index it has
//! there ([`Builder::part_index`]).
//!
//! A record of the standard library is never flat, since the runtime makes
//! and reads arrays of some of them, nor is one of a `[native]` crate's
//! bindings, which `hex-ffi` does.

use std::rc::Rc;

use hex_syntax::Span;
use hex_types::{TyCon, Type};

use super::arrays::{I64, U64};
use super::intrinsics::empty_of;
use super::{Builder, Lowerer};
use crate::backend::element_size;
use crate::ir::{ArithOp, Const, Stmt, Ty, Value, VarId};
use crate::rc::may_panic;

/// The most fields a record stored flat has: a larger one costs more to
/// copy each time it is read whole than a pointer to it.
const FIELDS: usize = 4;

/// How an array stores an element.
#[derive(Clone)]
pub(super) struct Element {
    /// How a variable holds the element.
    pub(super) stored: Ty,
    /// The fields in the array itself, for a record stored flat.
    pub(super) flat: Option<Flat>,
}

/// A record stored flat: its tag, and how each field is stored.
#[derive(Clone)]
pub(super) struct Flat {
    tag: u32,
    fields: Rc<[Ty]>,
}

impl Element {
    /// Whether the array holds a reference to an object.
    pub(super) fn is_object(&self) -> bool {
        self.stored == Ty::Obj && self.flat.is_none()
    }

    fn size(&self) -> u32 {
        match &self.flat {
            Some(flat) => 8 * flat.fields.len() as u32,
            None => element_size(self.stored),
        }
    }
}

impl Lowerer<'_> {
    /// How an array stores elements of the concrete type `ty`.
    pub(super) fn element(&mut self, ty: &Type, at: Span) -> Element {
        Element {
            stored: self.ty(ty, at),
            flat: self.flat(ty, at),
        }
    }

    fn flat(&mut self, ty: &Type, at: Span) -> Option<Flat> {
        let ty = self.unfold(ty);
        let Type::Con(TyCon::Named(id), _) = &ty else {
            return None;
        };
        let file = self.res.def(*id).file;
        if self.res.stdlib_files.contains(&file) || self.res.native_crate(file).is_some() {
            return None;
        }
        let (tag, fields) = self.record(&ty)?;
        if fields.is_empty() || fields.len() > FIELDS {
            return None;
        }
        let mut stored = Vec::with_capacity(fields.len());
        for field in &fields {
            match self.ty(&field.ty, at) {
                Ty::Obj | Ty::Unit | Ty::Int { bits: 128, .. } => return None,
                ty => stored.push(ty),
            }
        }
        Some(Flat {
            tag,
            fields: stored.into(),
        })
    }
}

impl Builder<'_, '_> {
    /// [`Lowerer::element`] of the array at the place `place`.
    pub(super) fn element_of(&mut self, place: &hex_syntax::ast::Expr) -> Element {
        let array = self.type_at(place.span);
        let element = self.cx.element_type(&array).unwrap_or(Type::Error);
        self.cx.element(&element, place.span)
    }

    /// The size of an element and whether it is an object, as the runtime
    /// takes them for a new array.
    pub(super) fn element_layout(&mut self, element: &Element) -> (VarId, VarId) {
        let size = self.let_(U64, Value::Const(Const::Int(element.size().into())));
        let objects = Const::Bool(element.is_object());
        let objects = self.let_(Ty::Bool, Value::Const(objects));
        (size, objects)
    }

    /// The element at `index`, which is one of `array`'s.
    pub(super) fn element(&mut self, array: VarId, index: VarId, element: &Element) -> VarId {
        match &element.flat {
            Some(flat) => self.flat_element(array, index, flat),
            None => self.let_(element.stored, Value::Element(array, index)),
        }
    }

    /// The element at `index` for the derived functions, which are written
    /// with their counts: borrowed from the array, or for a record stored
    /// flat an object of its own, which [`Builder::with_peeked`] releases.
    pub(super) fn peek_element(&mut self, array: VarId, index: VarId, element: &Element) -> VarId {
        match &element.flat {
            Some(flat) => self.flat_element(array, index, flat),
            None => self.let_(element.stored, Value::PeekElement(array, index)),
        }
    }

    /// Does `f` with `values`, from [`Builder::peek_element`], which nothing
    /// uses after it, nor when it panics.
    pub(super) fn with_peeked<R>(
        &mut self,
        values: &[VarId],
        element: &Element,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        if element.flat.is_none() {
            return f(self);
        }
        let before = std::mem::take(&mut self.body);
        let result = f(self);
        for stmt in std::mem::replace(&mut self.body, before) {
            if may_panic(&stmt, &self.vars) {
                self.push(Stmt::OnPanic(values.to_vec()));
            }
            self.push(stmt);
        }
        for value in values {
            self.push(Stmt::Dec(*value));
        }
        result
    }

    /// Each field of the flat records at `index` of `a` and of `b`.
    pub(super) fn flat_pairs(
        &mut self,
        a: VarId,
        b: VarId,
        index: VarId,
        flat: &Flat,
    ) -> Vec<(VarId, VarId)> {
        let start = self.part_start(index, flat);
        (flat.fields.iter().enumerate())
            .map(|(slot, ty)| {
                let at = self.part_index(start, slot as u32, *ty);
                let x = self.let_(*ty, Value::Element(a, at));
                (x, self.let_(*ty, Value::Element(b, at)))
            })
            .collect()
    }

    fn flat_element(&mut self, array: VarId, index: VarId, flat: &Flat) -> VarId {
        let start = self.part_start(index, flat);
        let fields = (0..flat.fields.len())
            .map(|slot| {
                let ty = flat.fields[slot];
                let at = self.part_index(start, slot as u32, ty);
                self.let_(ty, Value::Element(array, at))
            })
            .collect();
        self.construct_fields(flat.tag, fields)
    }

    /// Writes `value` at `index`, which is one of `array`'s. What was there
    /// is not released.
    pub(super) fn store_element(
        &mut self,
        array: VarId,
        index: VarId,
        element: &Element,
        value: VarId,
    ) {
        match &element.flat {
            Some(flat) => {
                self.shape(value, flat.tag, &flat.fields);
                let start = self.part_start(index, flat);
                for (slot, ty) in flat.fields.iter().enumerate() {
                    let part = self.let_(*ty, Value::Field(value, slot as u32));
                    let at = self.part_index(start, slot as u32, *ty);
                    self.push(Stmt::StoreElement(array, at, part));
                }
            }
            None if element.stored == Ty::Unit => {}
            None => self.push(Stmt::StoreElement(array, index, value)),
        }
    }

    /// Writes the field at `slot` of the flat record at `index`.
    pub(super) fn store_part(
        &mut self,
        array: VarId,
        index: VarId,
        element: &Element,
        slot: u32,
        value: VarId,
    ) {
        let flat = element.flat.as_ref().expect("a record stored flat");
        let start = self.part_start(index, flat);
        let at = self.part_index(start, slot, flat.fields[slot as usize]);
        self.push(Stmt::StoreElement(array, at, value));
    }

    /// The record of zeros.
    pub(super) fn zeros(&mut self, flat: &Flat) -> VarId {
        let fields = (flat.fields.iter())
            .map(|ty| self.let_(*ty, Value::Const(empty_of(*ty))))
            .collect();
        self.construct_fields(flat.tag, fields)
    }

    /// The word the flat record at `index` starts at.
    fn part_start(&mut self, index: VarId, flat: &Flat) -> VarId {
        self.scaled(index, flat.fields.len() as u32)
    }

    /// Where an array of `ty` has what is at the word `start + slot`.
    fn part_index(&mut self, start: VarId, slot: u32, ty: Ty) -> VarId {
        let word = match slot {
            0 => start,
            _ => {
                let here = self.cx.loc(Span::empty(0));
                let slot = self.let_(I64, Value::Const(Const::Int(slot.into())));
                self.let_(I64, Value::Arith(ArithOp::WrappingAdd, start, slot, here))
            }
        };
        self.scaled(word, 8 / element_size(ty))
    }

    fn scaled(&mut self, index: VarId, by: u32) -> VarId {
        if by == 1 {
            return index;
        }
        let here = self.cx.loc(Span::empty(0));
        let by = self.let_(I64, Value::Const(Const::Int(by.into())));
        self.let_(I64, Value::Arith(ArithOp::WrappingMul, index, by, here))
    }
}
