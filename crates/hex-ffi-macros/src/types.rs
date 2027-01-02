//! `#[record]`, `#[variant]` and `#[opaque]` implement [`hex_ffi::HexValue`]
//! with the runtime's object layout: a tag, then slots of 8 bytes (16 for
//! a 128-bit number).

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};

use crate::ours;

struct Slot {
    bytes: u64,
    /// A pointer to another Hex object, which the container releases.
    object: bool,
}

pub fn expand_record(item: TokenStream) -> syn::Result<TokenStream> {
    let strukt: syn::ItemStruct = syn::parse2(item)?;
    reject_generics(&strukt.generics)?;
    let syn::Fields::Named(fields) = &strukt.fields else {
        return Err(syn::Error::new_spanned(
            &strukt.fields,
            "give the record named fields, as in `struct Point { x: f64, y: f64 }`",
        ));
    };
    if fields.named.is_empty() {
        return Err(syn::Error::new_spanned(
            &strukt.ident,
            "a record needs at least one field",
        ));
    }
    let mut offset = 0u64;
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    let mut drops = Vec::new();
    let field_types: Vec<&syn::Type> = fields.named.iter().map(|f| &f.ty).collect();
    for field in &fields.named {
        let name = field.ident.as_ref().expect("named field");
        // The type is said, and not left to what the field has: an attribute
        // below this one may give it another, which Hex does not know of.
        let ty = &field.ty;
        let slot = slot_of(ty)?;
        let off = offset as usize;
        offset += slot.bytes;
        reads.push(quote! {
            #name: unsafe { ::hex_ffi::read_field::<#ty>(__hex_value, #off) }
        });
        writes.push(quote! {
            unsafe { ::hex_ffi::write_field::<#ty>(__hex_object, #off, self.#name) }
        });
        if slot.object {
            drops.push(quote! {
                unsafe { ::hex_ffi::field_mode(__hex_object, #off, __hex_mode) }
            });
        }
    }
    let name = &strukt.ident;
    let shape_name = shape_name(name);
    let checks = field_types.iter().map(|ty| shape_check(ty));
    let drop_expr = drop_expr(name, &drops, None);
    Ok(quote! {
        #strukt
        #(#checks)*
        #drop_expr
        unsafe impl ::hex_ffi::HexValue for #name {
            type Abi = *mut ::hex_ffi::Header;
            const SHAPE: ::hex_ffi::rt::u64 = ::hex_ffi::shape(#shape_name, &[]);
            const OBJECT: ::hex_ffi::rt::bool = true;
            const ELEM: ::hex_ffi::rt::u64 = 8;
            const SLOT: ::hex_ffi::rt::u64 = 8;
            const HOLDS_OPAQUE: ::hex_ffi::rt::bool =
                false #(|| <#field_types as ::hex_ffi::HexValue>::HOLDS_OPAQUE)*;

            unsafe fn from_abi(__hex_value: *mut ::hex_ffi::Header) -> Self {
                Self { #(#reads),* }
            }

            fn into_abi(self) -> *mut ::hex_ffi::Header {
                let __hex_object =
                    unsafe { ::hex_ffi::alloc_tagged(#offset, 0, #name::HEX_DROP) };
                #(#writes)*
                __hex_object
            }

            unsafe fn read_elem(__hex_ptr: *const ::hex_ffi::rt::u8) -> Self {
                unsafe {
                    <Self as ::hex_ffi::HexValue>::from_abi(::hex_ffi::rt::read_unaligned(
                        __hex_ptr as *const *mut ::hex_ffi::Header,
                    ))
                }
            }

            unsafe fn write_elem(__hex_ptr: *mut ::hex_ffi::rt::u8, __hex_value: Self) {
                let __hex_object = <Self as ::hex_ffi::HexValue>::into_abi(__hex_value);
                unsafe {
                    ::hex_ffi::rt::write_unaligned(
                        __hex_ptr as *mut *mut ::hex_ffi::Header,
                        __hex_object,
                    );
                }
            }
        }
    })
}

pub fn expand_variant(item: TokenStream) -> syn::Result<TokenStream> {
    let enm: syn::ItemEnum = syn::parse2(item)?;
    reject_generics(&enm.generics)?;
    if enm.variants.is_empty() {
        return Err(syn::Error::new_spanned(
            &enm.ident,
            "a variant needs at least one case",
        ));
    }
    let name = &enm.ident;
    let mut into_arms = Vec::new();
    let mut from_arms = Vec::new();
    let mut drop_arms = Vec::new();
    let mut any_object = false;
    let payload_types: Vec<&syn::Type> = (enm.variants.iter())
        .flat_map(|variant| variant.fields.iter().map(|f| &f.ty))
        .collect();
    for (index, variant) in enm.variants.iter().enumerate() {
        if variant.discriminant.is_some() {
            return Err(syn::Error::new_spanned(
                variant,
                "cases are numbered in declaration order; remove the explicit discriminant",
            ));
        }
        let vname = &variant.ident;
        let tag = index as u64;
        let (pattern, bytes, writes, drops) = variant_payload(variant)?;
        if !drops.is_empty() {
            any_object = true;
        }
        into_arms.push(quote! {
            #name::#pattern => {
                let __hex_object =
                    unsafe { ::hex_ffi::alloc_tagged(#bytes, #tag, #name::HEX_DROP) };
                #(#writes)*
                __hex_object
            }
        });
        let build = from_payload(name, vname, &variant.fields);
        from_arms.push(quote! { #tag => #build });
        drop_arms.push(quote! {
            #tag => { #(#drops)* }
        });
    }
    let drop_expr = if any_object {
        drop_expr(name, &[], Some(&drop_arms))
    } else {
        quote! {
            impl #name {
                const HEX_DROP: ::hex_ffi::rt::Option<::hex_ffi::DropFn> =
                    ::hex_ffi::rt::Option::None;
            }
        }
    };
    let (shape_name, type_name) = (shape_name(name), name.to_string());
    let checks = payload_types.iter().map(|ty| shape_check(ty));
    Ok(quote! {
        #enm
        #(#checks)*
        #drop_expr
        unsafe impl ::hex_ffi::HexValue for #name {
            type Abi = *mut ::hex_ffi::Header;
            const SHAPE: ::hex_ffi::rt::u64 = ::hex_ffi::shape(#shape_name, &[]);
            const OBJECT: ::hex_ffi::rt::bool = true;
            const ELEM: ::hex_ffi::rt::u64 = 8;
            const SLOT: ::hex_ffi::rt::u64 = 8;
            const HOLDS_OPAQUE: ::hex_ffi::rt::bool =
                false #(|| <#payload_types as ::hex_ffi::HexValue>::HOLDS_OPAQUE)*;

            unsafe fn from_abi(__hex_value: *mut ::hex_ffi::Header) -> Self {
                match unsafe { ::hex_ffi::tag_of(__hex_value) } {
                    #(#from_arms,)*
                    __hex_tag => ::hex_ffi::rt::panic!(
                        "variant tag {} is not a case of {}", __hex_tag, #type_name
                    ),
                }
            }

            fn into_abi(self) -> *mut ::hex_ffi::Header {
                match self {
                    #(#into_arms)*
                }
            }

            unsafe fn read_elem(__hex_ptr: *const ::hex_ffi::rt::u8) -> Self {
                unsafe {
                    <Self as ::hex_ffi::HexValue>::from_abi(::hex_ffi::rt::read_unaligned(
                        __hex_ptr as *const *mut ::hex_ffi::Header,
                    ))
                }
            }

            unsafe fn write_elem(__hex_ptr: *mut ::hex_ffi::rt::u8, __hex_value: Self) {
                let __hex_object = <Self as ::hex_ffi::HexValue>::into_abi(__hex_value);
                unsafe {
                    ::hex_ffi::rt::write_unaligned(
                        __hex_ptr as *mut *mut ::hex_ffi::Header,
                        __hex_object,
                    );
                }
            }
        }
    })
}

pub fn expand_opaque(item: TokenStream) -> syn::Result<TokenStream> {
    let strukt: syn::ItemStruct = syn::parse2(item)?;
    reject_generics(&strukt.generics)?;
    let name = &strukt.ident;
    let drop_name = format_ident!("__hex_drop_{}", name, span = ours(name.span()));
    let type_name = name.to_string();
    let shape_name = shape_name(name);
    Ok(quote! {
        #strukt

        // Hex may share the value between tasks, so it is borrowed and
        // dropped on any thread (D79).
        const _: fn() = || {
            fn send_and_sync<T: ::hex_ffi::rt::Send + ::hex_ffi::rt::Sync>() {}
            send_and_sync::<#name>();
        };

        unsafe extern "C" fn #drop_name(
            __hex_object: *mut ::hex_ffi::Header,
            __hex_mode: ::hex_ffi::rt::u64,
        ) {
            // Sharing keeps the same box. The object is on the heap, never
            // in an arena, so it is not copied by a promotion.
            if __hex_mode != 0 {
                return;
            }
            let __hex_ptr = unsafe { ::hex_ffi::read_ptr(__hex_object, 0) } as *mut #name;
            if <*mut #name>::is_null(__hex_ptr) {
                return;
            }
            unsafe {
                ::hex_ffi::write_ptr(__hex_object, 0, ::hex_ffi::rt::null_mut());
                ::hex_ffi::drop_guarded(::hex_ffi::rt::Box::from_raw(__hex_ptr), #type_name);
            }
        }

        impl #name {
            const HEX_DROP: ::hex_ffi::rt::Option<::hex_ffi::DropFn> =
                ::hex_ffi::rt::Option::Some(#drop_name);
        }

        unsafe impl ::hex_ffi::HexOpaque for #name {
            unsafe fn borrow(__hex_value: &*mut ::hex_ffi::Header) -> &Self {
                unsafe { &*(::hex_ffi::read_ptr(*__hex_value, 0) as *const Self) }
            }
        }

        unsafe impl ::hex_ffi::HexValue for #name {
            type Abi = *mut ::hex_ffi::Header;
            const SHAPE: ::hex_ffi::rt::u64 = ::hex_ffi::shape(#shape_name, &[]);
            const OBJECT: ::hex_ffi::rt::bool = true;
            const ELEM: ::hex_ffi::rt::u64 = 8;
            const SLOT: ::hex_ffi::rt::u64 = 8;
            const HOLDS_OPAQUE: ::hex_ffi::rt::bool = true;

            unsafe fn from_abi(_: *mut ::hex_ffi::Header) -> Self {
                ::hex_ffi::rt::unreachable!("an opaque value is only borrowed, which `#[export]` checks")
            }

            fn into_abi(self) -> *mut ::hex_ffi::Header {
                let __hex_ptr = ::hex_ffi::rt::Box::into_raw(::hex_ffi::rt::Box::new(self));
                let __hex_object =
                    unsafe { ::hex_ffi::alloc_heap_tagged(8, 0, #name::HEX_DROP) };
                unsafe {
                    ::hex_ffi::write_ptr(__hex_object, 0, __hex_ptr as *mut ::hex_ffi::rt::u8)
                };
                __hex_object
            }

            unsafe fn read_elem(_: *const ::hex_ffi::rt::u8) -> Self {
                ::hex_ffi::rt::unreachable!("an opaque value is only borrowed, which `#[export]` checks")
            }

            unsafe fn write_elem(__hex_ptr: *mut ::hex_ffi::rt::u8, __hex_value: Self) {
                let __hex_object = <Self as ::hex_ffi::HexValue>::into_abi(__hex_value);
                unsafe {
                    ::hex_ffi::rt::write_unaligned(
                        __hex_ptr as *mut *mut ::hex_ffi::Header,
                        __hex_object,
                    );
                }
            }
        }
    })
}

/// The name a type declared here has in its shape (`HexValue::SHAPE`): with
/// the package, whose types `hex build` knows by name, and another one in
/// the crate that it builds than in one of the same name which that crate
/// depends on.
fn shape_name(name: &syn::Ident) -> String {
    let package = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "crate".to_string());
    let read = if crate::read::builds() { "read " } else { "" };
    format!("{read}{package}::{name}")
}

/// The shape of `ty` as `hex build` reads it: by the last name of its path.
fn expected_shape(ty: &syn::Type) -> TokenStream {
    let path = match ty {
        syn::Type::Paren(inner) => return expected_shape(&inner.elem),
        syn::Type::Group(inner) => return expected_shape(&inner.elem),
        syn::Type::Path(path) => path,
        // Refused where the type is classified.
        _ => return quote!(<#ty as ::hex_ffi::HexValue>::SHAPE),
    };
    let Some(seg) = path.path.segments.last() else {
        return quote!(<#ty as ::hex_ffi::HexValue>::SHAPE);
    };
    let name = seg.ident.to_string();
    let args: Vec<TokenStream> = match &seg.arguments {
        syn::PathArguments::AngleBracketed(args) => (args.args.iter())
            .filter_map(|arg| match arg {
                syn::GenericArgument::Type(ty) => Some(expected_shape(ty)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    match name.as_str() {
        "i8" | "i16" | "i32" | "i64" | "i128" | "u8" | "u16" | "u32" | "u64" | "u128" | "f32"
        | "f64" | "String" | "Vec" | "Option" | "Result" => {
            quote!(::hex_ffi::shape(#name, &[#(#args),*]))
        }
        "Bytes" => {
            let own = shape_name(&seg.ident);
            quote!(::hex_ffi::bytes_shape(<#ty as ::hex_ffi::HexValue>::SHAPE, #own))
        }
        _ => {
            let own = shape_name(&seg.ident);
            quote!(::hex_ffi::shape(#own, &[]))
        }
    }
}

/// Stops the build where the name of `ty` stands for another type than the
/// one `hex build` takes it for: Hex would give the function a value of
/// one type, and Rust would read it as the other.
pub(crate) fn shape_check(ty: &syn::Type) -> TokenStream {
    let expected = expected_shape(ty);
    quote::quote_spanned! {syn::spanned::Spanned::span(ty)=>
        const _: () = if <#ty as ::hex_ffi::HexValue>::SHAPE != #expected {
            ::hex_ffi::rt::panic!("a name in this type stands for another type here, by a `type` or a `use`, and Hex reads types by name: write the type's own name, of a type of this crate");
        };
    }
}

fn drop_expr(
    name: &syn::Ident,
    field_drops: &[TokenStream],
    variant_arms: Option<&[TokenStream]>,
) -> TokenStream {
    let Some(body) = drop_body(field_drops, variant_arms) else {
        return quote! {
            impl #name {
                const HEX_DROP: ::hex_ffi::rt::Option<::hex_ffi::DropFn> =
                    ::hex_ffi::rt::Option::None;
            }
        };
    };
    let drop_name = format_ident!("__hex_drop_{}", name, span = ours(name.span()));
    quote! {
        unsafe extern "C" fn #drop_name(
            __hex_object: *mut ::hex_ffi::Header,
            __hex_mode: ::hex_ffi::rt::u64,
        ) {
            #body
        }
        impl #name {
            const HEX_DROP: ::hex_ffi::rt::Option<::hex_ffi::DropFn> =
                ::hex_ffi::rt::Option::Some(#drop_name);
        }
    }
}

fn drop_body(
    field_drops: &[TokenStream],
    variant_arms: Option<&[TokenStream]>,
) -> Option<TokenStream> {
    match variant_arms {
        Some(arms) if arms.iter().any(|arm| !arm.is_empty()) => Some(quote! {
            match unsafe { ::hex_ffi::tag_of(__hex_object) } {
                #(#arms)*
                _ => {}
            }
        }),
        Some(_) => None,
        None if field_drops.is_empty() => None,
        None => Some(quote! { #(#field_drops)* }),
    }
}

fn variant_payload(
    variant: &syn::Variant,
) -> syn::Result<(TokenStream, u64, Vec<TokenStream>, Vec<TokenStream>)> {
    let vname = &variant.ident;
    match &variant.fields {
        syn::Fields::Unit => Ok((quote!(#vname), 0, Vec::new(), Vec::new())),
        syn::Fields::Unnamed(fields) => {
            let mut bytes = 0u64;
            let mut binds = Vec::new();
            let mut writes = Vec::new();
            let mut drops = Vec::new();
            for (index, field) in fields.unnamed.iter().enumerate() {
                let ty = &field.ty;
                let slot = slot_of(ty)?;
                let bind = format_ident!("__hex_{}", index);
                let off = bytes as usize;
                bytes += slot.bytes;
                binds.push(quote!(#bind));
                writes.push(quote! {
                    unsafe { ::hex_ffi::write_field::<#ty>(__hex_object, #off, #bind) }
                });
                if slot.object {
                    drops.push(quote! {
                        unsafe { ::hex_ffi::field_mode(__hex_object, #off, __hex_mode) }
                    });
                }
            }
            Ok((quote!(#vname(#(#binds),*)), bytes, writes, drops))
        }
        syn::Fields::Named(fields) => {
            let mut bytes = 0u64;
            let mut binds = Vec::new();
            let mut writes = Vec::new();
            let mut drops = Vec::new();
            for (index, field) in fields.named.iter().enumerate() {
                let fname = field.ident.as_ref().expect("named field");
                let ty = &field.ty;
                let slot = slot_of(ty)?;
                // Not the field's own name, which may be one of those below.
                let bind = format_ident!("__hex_{}", index);
                let off = bytes as usize;
                bytes += slot.bytes;
                binds.push(quote!(#fname: #bind));
                writes.push(quote! {
                    unsafe { ::hex_ffi::write_field::<#ty>(__hex_object, #off, #bind) }
                });
                if slot.object {
                    drops.push(quote! {
                        unsafe { ::hex_ffi::field_mode(__hex_object, #off, __hex_mode) }
                    });
                }
            }
            Ok((quote!(#vname { #(#binds),* }), bytes, writes, drops))
        }
    }
}

fn from_payload(enum_name: &syn::Ident, variant: &syn::Ident, fields: &syn::Fields) -> TokenStream {
    match fields {
        syn::Fields::Unit => quote!(#enum_name::#variant),
        syn::Fields::Unnamed(fields) => {
            let mut reads = Vec::new();
            let mut offset = 0usize;
            for field in &fields.unnamed {
                let ty = &field.ty;
                let bytes = slot_bytes_or_zero(ty);
                let off = offset;
                offset += bytes;
                reads.push(quote!(unsafe { ::hex_ffi::read_field::<#ty>(__hex_value, #off) }));
            }
            quote!(#enum_name::#variant(#(#reads),*))
        }
        syn::Fields::Named(fields) => {
            let mut reads = Vec::new();
            let mut offset = 0usize;
            for field in &fields.named {
                let fname = field.ident.as_ref().expect("named field");
                let ty = &field.ty;
                let bytes = slot_bytes_or_zero(ty);
                let off = offset;
                offset += bytes;
                reads.push(
                    quote!(#fname: unsafe { ::hex_ffi::read_field::<#ty>(__hex_value, #off) }),
                );
            }
            quote!(#enum_name::#variant { #(#reads),* })
        }
    }
}

fn slot_bytes_or_zero(ty: &syn::Type) -> usize {
    slot_of(ty).map(|slot| slot.bytes as usize).unwrap_or(0)
}

fn slot_of(ty: &syn::Type) -> syn::Result<Slot> {
    match ty {
        syn::Type::Paren(inner) => slot_of(&inner.elem),
        syn::Type::Group(inner) => slot_of(&inner.elem),
        syn::Type::Reference(_) => Err(syn::Error::new_spanned(
            ty,
            "store an owned value. A reference does not outlive the object",
        )),
        syn::Type::Path(path) => slot_of_path(path),
        _ => Err(syn::Error::new_spanned(
            ty,
            "this field cannot be stored in a Hex object. Use a number, `String`, `Vec`, `Option`, `Result`, or another `#[record]`, `#[variant]` or `#[opaque]` type",
        )),
    }
}

fn slot_of_path(path: &syn::TypePath) -> syn::Result<Slot> {
    let Some(seg) = path.path.segments.last() else {
        return Err(syn::Error::new(Span::call_site(), "missing type"));
    };
    let name = seg.ident.to_string();
    let wide = matches!(name.as_str(), "i128" | "u128");
    match name.as_str() {
        "i8" | "i16" | "i32" | "i64" | "i128" | "u8" | "u16" | "u32" | "u64" | "u128" | "f32"
        | "f64" => {
            if !seg.arguments.is_empty() {
                return Err(syn::Error::new_spanned(
                    seg,
                    "a number has no type arguments",
                ));
            }
            Ok(Slot {
                bytes: if wide { 16 } else { 8 },
                object: false,
            })
        }
        "String" => Ok(Slot {
            bytes: 8,
            object: true,
        }),
        "Vec" | "Option" | "Result" => {
            for arg in type_args(seg)? {
                slot_of(arg)?;
            }
            Ok(Slot {
                bytes: 8,
                object: true,
            })
        }
        _ => {
            if !seg.arguments.is_empty() {
                return Err(syn::Error::new_spanned(
                    seg,
                    "a record, variant or opaque type has no type arguments",
                ));
            }
            Ok(Slot {
                bytes: 8,
                object: true,
            })
        }
    }
}

fn type_args(seg: &syn::PathSegment) -> syn::Result<Vec<&syn::Type>> {
    let syn::PathArguments::AngleBracketed(args) = &seg.arguments else {
        return Ok(Vec::new());
    };
    let mut types = Vec::new();
    for arg in &args.args {
        match arg {
            syn::GenericArgument::Type(ty) => types.push(ty),
            _ => {
                return Err(syn::Error::new_spanned(arg, "write a type argument"));
            }
        }
    }
    Ok(types)
}

fn reject_generics(generics: &syn::Generics) -> syn::Result<()> {
    if generics.params.is_empty() && generics.where_clause.is_none() {
        Ok(())
    } else {
        Err(syn::Error::new_spanned(
            generics,
            "write concrete fields. A generic type has no single Hex layout",
        ))
    }
}
