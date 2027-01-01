//! `#[export]` turns one Rust function into the C entry Hex calls.
//! `#[record]`, `#[variant]` and `#[opaque]` give that value the Hex layout.

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{format_ident, quote};
use syn::ext::IdentExt;

mod abi;
mod read;
mod types;

/// A struct Hex sees as a record. Fields are stored in the runtime's slots.
#[proc_macro_attribute]
pub fn record(attr: TokenStream, item: TokenStream) -> TokenStream {
    finish(attr, item, "record", types::expand_record)
}

/// An enum Hex sees as a variant. Cases are numbered in declaration order.
#[proc_macro_attribute]
pub fn variant(attr: TokenStream, item: TokenStream) -> TokenStream {
    finish(attr, item, "variant", types::expand_variant)
}

/// A struct Hex cannot inspect. Its `Drop` runs when the last Hex holder
/// is released.
#[proc_macro_attribute]
pub fn opaque(attr: TokenStream, item: TokenStream) -> TokenStream {
    finish(attr, item, "opaque", types::expand_opaque)
}

fn finish(
    attr: TokenStream,
    item: TokenStream,
    kind: &str,
    expand: fn(proc_macro2::TokenStream) -> syn::Result<proc_macro2::TokenStream>,
) -> TokenStream {
    if !attr.is_empty() {
        return syn::Error::new(Span::call_site(), "write this attribute with no arguments")
            .to_compile_error()
            .into();
    }
    let item = proc_macro2::TokenStream::from(item);
    let once = declared_once(&item);
    match read::check(&item, kind).and_then(|read| Ok((read, expand(item)?))) {
        Ok((read, tokens)) => quote!(#read #once #tokens).into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// A symbol of the library with the name of the type `item`, so that a crate
/// has one type of each name: Rust refuses the second, as it does a second
/// function of one name. A macro, or one file that is two modules, writes two
/// types of one text, of which `hex build` sees one, and Rust would read one
/// as the other.
fn declared_once(item: &proc_macro2::TokenStream) -> proc_macro2::TokenStream {
    let name = match syn::parse2::<syn::Item>(item.clone()) {
        Ok(syn::Item::Struct(item)) => item.ident,
        Ok(syn::Item::Enum(item)) => item.ident,
        // What is wrong with it is said where it is expanded.
        _ => return quote!(),
    };
    let package = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "crate".to_string());
    // `hex build` reads no other crate's types: for the runtime's own the
    // library in Hex says what each function gives.
    if !read::builds() {
        return quote!();
    }
    let symbol = format_ident!(
        "hex_type_{}_{}",
        package_ident(&package),
        name.unraw(),
        span = ours(name.span())
    );
    quote! {
        #[doc(hidden)]
        #[no_mangle]
        pub static #symbol: ::hex_ffi::rt::u8 = 0;
    }
}

/// Builds the C entry Hex calls for this function.
///
/// The code it writes takes nothing by a bare name, nor do the others: it is
/// in the user's crate, where `usize` and `panic!` may be that crate's own,
/// and so may a method of the name of one called here (D489). What it needs
/// is in `hex_ffi` and its `rt`, and what is not a path to there is a name
/// that starts with `__hex_`.
///
/// The Hex name is lower camel case: `resize_image` becomes `resizeImage`.
/// The symbol is `hex_export_<crate>_resizeImage`, where `<crate>` is the
/// Cargo package name with every character that is not a letter or digit
/// replaced by `_`; only the crate that `hex build` builds has it, and not
/// one that it depends on. A `String` and arrays are copied, and a `&str` is
/// lent. The caller keeps the argument objects and owns the returned
/// object.
#[proc_macro_attribute]
pub fn export(attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut package = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "crate".to_string());
    let mut symbols = read::builds();
    // The runtime's code is the package `hex-runtime-core`, wrapped by
    // `hex-runtime` into the archive (T459); the compiler calls its exports
    // by the name of the archive's package.
    if package == "hex-runtime-core" {
        package = "hex-runtime".to_string();
        symbols = !read::is_native();
    }
    let item = proc_macro2::TokenStream::from(item);
    let read = read::check(&item, "export");
    match read.and_then(|read| Ok((read, expand_in(&package, symbols, attr.into(), item)?))) {
        Ok((read, tokens)) => quote!(#read #tokens).into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// The C entry of a function of the runtime, under the function's own
/// name. Not for a `[native]` crate, which `hex-ffi` gives [`macro@export`].
#[doc(hidden)]
#[proc_macro_attribute]
pub fn abi(attr: TokenStream, item: TokenStream) -> TokenStream {
    if read::is_native() {
        return syn::Error::new(
            Span::call_site(),
            "only Hex's runtime has this; write `#[export]`",
        )
        .to_compile_error()
        .into();
    }
    match abi::expand(attr.into(), item.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// `resize_image` becomes `resizeImage`: the first word stays, and each
/// later word starts with an uppercase letter.
fn camel(name: &str) -> String {
    let mut parts = name.split('_').filter(|part| !part.is_empty());
    let Some(first) = parts.next() else {
        return name.to_string();
    };
    let mut out = first.to_string();
    for part in parts {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

fn package_ident(package: &str) -> String {
    package
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// The function `item` with its C entry, which is a symbol of the library
/// with `symbols`: the linker takes the first one of a name, also that of
/// another version of the crate, for which Hex would have another type.
fn expand_in(
    package: &str,
    symbols: bool,
    attr: proc_macro2::TokenStream,
    item: proc_macro2::TokenStream,
) -> syn::Result<proc_macro2::TokenStream> {
    let blocking = check_attr(attr)?;
    let func: syn::ItemFn = syn::parse2(item)?;
    check_fn(&func)?;
    let camel = camel(&func.sig.ident.unraw().to_string());
    let export_name = format_ident!(
        "hex_export_{}_{}",
        package_ident(package),
        camel,
        span = ours(func.sig.ident.span())
    );
    let fn_name = &func.sig.ident;
    let mut c_args = Vec::new();
    let mut binds = Vec::new();
    let mut raw_lets = Vec::new();
    let mut blocking_binds = Vec::new();
    let mut call = Vec::new();
    let mut checks = Vec::new();
    for (index, arg) in func.sig.inputs.iter().enumerate() {
        let syn::FnArg::Typed(typed) = arg else {
            return Err(syn::Error::new_spanned(
                arg,
                "export a free function. A method has no C entry of its own",
            ));
        };
        param_name(&typed.pat)?;
        // Not its own name, which may be that of the function called below.
        let name = format_ident!("__hex_in{index}");
        let abi = classify(&typed.ty, Place::Param)?;
        let c_ty = c_type(&typed.ty, abi);
        match (abi, strip(&typed.ty)) {
            // Rust checks these itself: they are passed as they are.
            (Abi::Str | Abi::Bytes, _) => {}
            (Abi::Borrow, syn::Type::Reference(refer)) => {
                checks.push(types::shape_check(&refer.elem));
            }
            _ => checks.push(types::shape_check(&typed.ty)),
        }
        let binding = format_ident!("__hex_arg{index}");
        let raw = format_ident!("__hex_raw{index}");
        c_args.push(quote!(#name: #c_ty));
        match abi {
            Abi::Str => {
                // Borrowed, not copied: the caller keeps the string, and
                // a short one lives in `#name` itself (D131).
                binds.push(quote! {
                    let #binding: &::hex_ffi::rt::str = unsafe { ::hex_ffi::str_of(&#name) };
                });
                raw_lets.push(quote! { let #raw = #name as ::hex_ffi::rt::usize; });
                blocking_binds.push(quote! {
                    let #name = #raw as #c_ty;
                    let #binding: &::hex_ffi::rt::str = unsafe { ::hex_ffi::str_of(&#name) };
                });
                call.push(quote!(#binding));
            }
            Abi::Bytes => {
                binds.push(quote! {
                    let #binding: &[::hex_ffi::rt::u8] = unsafe { ::hex_ffi::bytes_of(&#name) };
                });
                raw_lets.push(quote! { let #raw = #name as ::hex_ffi::rt::usize; });
                blocking_binds.push(quote! {
                    let #name = #raw as #c_ty;
                    let #binding: &[::hex_ffi::rt::u8] = unsafe { ::hex_ffi::bytes_of(&#name) };
                });
                call.push(quote!(#binding));
            }
            Abi::Borrow => {
                let syn::Type::Reference(refer) = strip(&typed.ty) else {
                    unreachable!("a borrow is a reference");
                };
                let ty = &*refer.elem;
                binds.push(quote! {
                    let #binding: &#ty = unsafe { <#ty as ::hex_ffi::HexOpaque>::borrow(&#name) };
                });
                raw_lets.push(quote! { let #raw = #name as ::hex_ffi::rt::usize; });
                blocking_binds.push(quote! {
                    let #name = #raw as #c_ty;
                    let #binding: &#ty = unsafe { <#ty as ::hex_ffi::HexOpaque>::borrow(&#name) };
                });
                call.push(quote!(#binding));
            }
            Abi::Object => {
                let ty = &*typed.ty;
                // Hex keeps an opaque value; Rust only borrows it (D79).
                checks.push(quote::quote_spanned! {ty_span(ty)=>
                    const _: () = if <#ty as ::hex_ffi::HexValue>::HOLDS_OPAQUE {
                        ::hex_ffi::rt::panic!("this holds an `#[opaque]` value, which Hex keeps: take the opaque value itself as `&T`");
                    };
                });
                binds.push(quote! {
                    let #binding = unsafe { <#ty as ::hex_ffi::HexValue>::from_abi(#name) };
                });
                raw_lets.push(quote! { let #raw = #name as ::hex_ffi::rt::usize; });
                blocking_binds.push(quote! {
                    let #name = #raw as #c_ty;
                    let #binding = unsafe { <#ty as ::hex_ffi::HexValue>::from_abi(#name) };
                });
                call.push(quote!(#binding));
            }
            Abi::Scalar => {
                let ty = &*typed.ty;
                binds.push(quote! {
                    let #binding = unsafe { <#ty as ::hex_ffi::HexValue>::from_abi(#name) };
                });
                raw_lets.push(quote! { let #raw = #name; });
                blocking_binds.push(quote! {
                    let #binding = unsafe { <#ty as ::hex_ffi::HexValue>::from_abi(#raw) };
                });
                call.push(quote!(#binding));
            }
        }
    }
    let (c_ret, ret_ty, ret_abi) = match &func.sig.output {
        syn::ReturnType::Default => {
            return Err(syn::Error::new_spanned(
                &func.sig,
                "write a return type Hex can hold, such as `String`, `Vec<u8>`, or `i32`",
            ));
        }
        syn::ReturnType::Type(_, ty) => {
            let abi = classify(ty, Place::Return)?;
            checks.push(types::shape_check(ty));
            (c_type(ty, abi), ty, abi)
        }
    };
    let wide = is_wide(ret_ty)
        || func
            .sig
            .inputs
            .iter()
            .any(|arg| matches!(arg, syn::FnArg::Typed(typed) if is_wide(&typed.ty)));
    let fallback = match ret_abi {
        Abi::Object | Abi::Str | Abi::Bytes | Abi::Borrow => {
            quote!(unsafe { ::hex_ffi::placeholder() })
        }
        Abi::Scalar => quote!(unsafe { ::hex_ffi::rt::zeroed() }),
    };
    let body = if blocking {
        quote! {
            #(#raw_lets)*
            let mut __hex_slot = ::hex_ffi::rt::MaybeUninit::<#c_ret>::uninit();
            let __hex_slot_ptr =
                ::hex_ffi::rt::MaybeUninit::as_mut_ptr(&mut __hex_slot) as ::hex_ffi::rt::usize;
            let __hex_work = move || {
                #(#blocking_binds)*
                let __hex_result = #fn_name(#(#call),*);
                ::hex_ffi::came_back(false);
                let __hex_abi = <#ret_ty as ::hex_ffi::HexValue>::into_abi(__hex_result);
                unsafe { ::hex_ffi::rt::write(__hex_slot_ptr as *mut #c_ret, __hex_abi) };
            };
            let __hex_panicked = unsafe { ::hex_ffi::guard_blocking(__hex_work) };
            if __hex_panicked {
                #fallback
            } else {
                unsafe { ::hex_ffi::rt::MaybeUninit::assume_init(__hex_slot) }
            }
        }
    } else {
        quote! {
            match ::hex_ffi::guard(|| {
                #(#binds)*
                let __hex_result = #fn_name(#(#call),*);
                ::hex_ffi::came_back(false);
                <#ret_ty as ::hex_ffi::HexValue>::into_abi(__hex_result)
            }) {
                ::hex_ffi::rt::Option::Some(__hex_abi) => __hex_abi,
                ::hex_ffi::rt::Option::None => #fallback,
            }
        }
    };
    let symbol = if symbols {
        quote!(#[no_mangle])
    } else {
        quote!(#[allow(dead_code)])
    };
    // The entry calls a deprecated function in the user's stead, who asked
    // for it with `#[export]`.
    let is_deprecated = func.attrs.iter().any(|a| a.path().is_ident("deprecated"));
    let deprecated = is_deprecated.then(|| quote!(#[allow(deprecated)]));
    // The runtime sets up SQLite and writes its standard output itself.
    let ready = (symbols && package != "hex-runtime").then(|| quote!(::hex_ffi::ready();));
    let entry = quote! {
        /// # Safety
        ///
        /// Object arguments are live Hex values and stay owned by the caller.
        /// The caller owns the returned object.
        #deprecated
        #symbol
        pub unsafe extern "C" fn #export_name(#(#c_args),*) -> #c_ret {
            #(#checks)*
            #ready
            #body
        }
    };
    // On Windows a call with 128-bit numbers has another convention (D398).
    let entry = if wide {
        quote!(::hex_ffi::wide_abi! { #entry })
    } else {
        entry
    };
    let says = symbols.then(|| says_what_was_read(&camel)).flatten();
    Ok(quote! {
        #func

        #entry

        #says
    })
}

/// A name in the library that says what `hex build` read before this was
/// built ([`read::mark`]), for `hex build` to know that the library it links
/// is the one it asked for. Of each export there is one, as no macro knows
/// which is the first. And a crate that Rust builds to end the program at a
/// panic is refused.
fn says_what_was_read(export: &str) -> Option<proc_macro2::TokenStream> {
    let mark = format_ident!("{}_{export}", read::mark()?);
    Some(quote! {
        #[doc(hidden)]
        #[no_mangle]
        pub static #mark: ::hex_ffi::rt::u8 = 0;

        #[cfg(panic = "abort")]
        ::hex_ffi::rt::compile_error!(
            "this crate is built with `panic = \"abort\"`, by a flag such as `-C panic=abort` in \
             `RUSTFLAGS`, so a panic in it would end the whole program: Hex makes it a panic of the \
             task that called; build it without"
        );
    })
}

/// The place of `span` in the source, for what goes wrong with a name made
/// here, but not as something the user wrote: a lint of theirs about names,
/// such as `non_snake_case`, has nothing to say about it. An `allow` would be
/// refused in a crate that forbids the lint (D490).
fn ours(span: Span) -> Span {
    span.resolved_at(Span::call_site())
}

/// Whether `ty` is a 128-bit number, passed as it is.
fn is_wide(ty: &syn::Type) -> bool {
    matches!(strip(ty), syn::Type::Path(path) if path
        .path
        .segments
        .last()
        .is_some_and(|seg| seg.ident == "i128" || seg.ident == "u128"))
}

fn check_attr(attr: proc_macro2::TokenStream) -> syn::Result<bool> {
    if attr.is_empty() {
        return Ok(false);
    }
    if let Ok(ident) = syn::parse2::<syn::Ident>(attr.clone()) {
        if ident == "blocking" {
            return Ok(true);
        }
    }
    Err(syn::Error::new(
        Span::call_site(),
        "write `#[export]` or `#[export(blocking)]`",
    ))
}

fn check_fn(func: &syn::ItemFn) -> syn::Result<()> {
    if !matches!(func.vis, syn::Visibility::Public(_)) {
        return Err(syn::Error::new_spanned(
            &func.sig.ident,
            "mark this function `pub` so the generated entry can call it",
        ));
    }
    if func.sig.asyncness.is_some() {
        return Err(syn::Error::new_spanned(
            func.sig.asyncness,
            "export a function that returns a value. Move the async work behind a plain function",
        ));
    }
    if func.sig.unsafety.is_some() {
        return Err(syn::Error::new_spanned(
            func.sig.unsafety,
            "export a safe function. The generated entry is the unsafe boundary",
        ));
    }
    if let Some(abi) = &func.sig.abi {
        return Err(syn::Error::new_spanned(
            abi,
            "export a Rust function. The C entry is generated next to it",
        ));
    }
    if !func.sig.generics.params.is_empty() || func.sig.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(
            &func.sig.generics,
            "write concrete types on this function. A generic function has no single entry Hex can call",
        ));
    }
    Ok(())
}

fn param_name(pat: &syn::Pat) -> syn::Result<&syn::Ident> {
    match pat {
        syn::Pat::Ident(pat) => Ok(&pat.ident),
        _ => Err(syn::Error::new_spanned(pat, "give this parameter a name")),
    }
}

#[derive(Clone, Copy)]
enum Place {
    Param,
    Return,
    Nested,
}

#[derive(Clone, Copy)]
enum Abi {
    Object,
    Str,
    /// `&[u8]`, borrowed for the call. The bytes are not copied (D90).
    Bytes,
    /// `&T` for an `#[opaque]` type `T`, borrowed for the call (D79).
    Borrow,
    Scalar,
}

/// `ty` without parentheses or invisible groups.
fn strip(ty: &syn::Type) -> &syn::Type {
    match ty {
        syn::Type::Paren(inner) => strip(&inner.elem),
        syn::Type::Group(inner) => strip(&inner.elem),
        _ => ty,
    }
}

fn ty_span(ty: &syn::Type) -> Span {
    syn::spanned::Spanned::span(ty)
}

fn c_type(ty: &syn::Type, abi: Abi) -> proc_macro2::TokenStream {
    match abi {
        Abi::Object | Abi::Str | Abi::Bytes | Abi::Borrow => quote!(*mut ::hex_ffi::Header),
        Abi::Scalar => quote!(#ty),
    }
}

fn classify(ty: &syn::Type, place: Place) -> syn::Result<Abi> {
    match ty {
        syn::Type::Paren(inner) => classify(&inner.elem, place),
        syn::Type::Group(inner) => classify(&inner.elem, place),
        syn::Type::Reference(refer) => classify_ref(refer, place),
        syn::Type::Path(path) => classify_path(path),
        _ => Err(unsupported(ty)),
    }
}

fn classify_ref(refer: &syn::TypeReference, place: Place) -> syn::Result<Abi> {
    if is_byte_slice(&refer.elem) {
        if refer.mutability.is_some() {
            return Err(syn::Error::new_spanned(
                refer,
                "take `&[u8]`. The bridge borrows the bytes and cannot change them",
            ));
        }
        return match place {
            Place::Param => Ok(Abi::Bytes),
            Place::Return => Err(syn::Error::new_spanned(
                refer,
                "return `hex_ffi::Bytes`. A reference does not outlive the call",
            )),
            Place::Nested => Err(syn::Error::new_spanned(
                refer,
                "`&[u8]` is only a parameter. Use `hex_ffi::Bytes` inside `Vec`, `Option`, or `Result`",
            )),
        };
    }
    if !is_str(&refer.elem) && matches!(&*refer.elem, syn::Type::Path(_)) {
        // `&T` for an `#[opaque]` type; the `HexOpaque` bound says which.
        return match (place, refer.mutability) {
            (_, Some(_)) => Err(syn::Error::new_spanned(
                refer,
                "take `&T`. Hex may share the value between tasks, so Rust cannot change it",
            )),
            (Place::Param, None) => Ok(Abi::Borrow),
            (Place::Return, None) => Err(syn::Error::new_spanned(
                refer,
                "return the value itself. A reference does not outlive the call",
            )),
            (Place::Nested, None) => Err(syn::Error::new_spanned(
                refer,
                "a borrowed opaque value is only a parameter. Pass it on its own, as `&T`",
            )),
        };
    }
    if refer.mutability.is_some() || !is_str(&refer.elem) {
        return Err(if is_str(&refer.elem) {
            syn::Error::new_spanned(
                refer,
                "take `&str` or `String`. The bridge lends a `&str` and copies a `String`",
            )
        } else {
            unsupported(refer)
        });
    }
    match place {
        Place::Param => Ok(Abi::Str),
        Place::Return => Err(syn::Error::new_spanned(
            refer,
            "return a `String`. A reference does not outlive the call",
        )),
        Place::Nested => Err(syn::Error::new_spanned(
            refer,
            "`&str` is only a parameter. Use `String` inside `Vec`, `Option`, or `Result`",
        )),
    }
}

fn classify_path(path: &syn::TypePath) -> syn::Result<Abi> {
    if path.qself.is_some() {
        return Err(unsupported(path));
    }
    let Some(seg) = path.path.segments.last() else {
        return Err(unsupported(path));
    };
    match seg.ident.to_string().as_str() {
        "i8" | "i16" | "i32" | "i64" | "i128" | "u8" | "u16" | "u32" | "u64" | "u128" | "f32"
        | "f64" => {
            no_args(seg)?;
            Ok(Abi::Scalar)
        }
        "String" => {
            no_args(seg)?;
            Ok(Abi::Object)
        }
        "str" => Err(syn::Error::new_spanned(
            seg,
            "use `String`, or `&str` as a parameter. The bridge lends a `&str` and copies a `String`",
        )),
        "Vec" => {
            let [inner] = one(seg, "`Vec` takes one type, such as `Vec<u8>`")?;
            classify(inner, Place::Nested)?;
            Ok(Abi::Object)
        }
        "Option" => {
            let [inner] = one(seg, "`Option` takes one type, such as `Option<String>`")?;
            classify(inner, Place::Nested)?;
            Ok(Abi::Object)
        }
        "Result" => {
            let [ok, err] = two(
                seg,
                "`Result` takes two types, such as `Result<Vec<u8>, String>`",
            )?;
            classify(ok, Place::Nested)?;
            classify(err, Place::Nested)?;
            Ok(Abi::Object)
        }
        "bool" | "char" | "isize" | "usize" => Err(unsupported(seg)),
        // A `#[record]`, `#[variant]`, or `#[opaque]` type. It implements
        // `HexValue`; a missing impl is reported when this crate is compiled.
        _ => {
            no_args(seg)?;
            Ok(Abi::Object)
        }
    }
}

fn no_args(seg: &syn::PathSegment) -> syn::Result<()> {
    if seg.arguments.is_none() {
        Ok(())
    } else {
        Err(unsupported(seg))
    }
}

fn type_args(seg: &syn::PathSegment) -> syn::Result<Vec<&syn::Type>> {
    let syn::PathArguments::AngleBracketed(args) = &seg.arguments else {
        return Err(syn::Error::new_spanned(
            seg,
            "write the type arguments in angle brackets",
        ));
    };
    let mut types = Vec::new();
    for arg in &args.args {
        match arg {
            syn::GenericArgument::Type(ty) => types.push(ty),
            _ => {
                return Err(syn::Error::new_spanned(
                    arg,
                    "write a type argument. A lifetime or a const cannot cross the bridge",
                ));
            }
        }
    }
    Ok(types)
}

fn one<'a>(seg: &'a syn::PathSegment, message: &str) -> syn::Result<[&'a syn::Type; 1]> {
    let types = type_args(seg)?;
    if types.len() == 1 {
        Ok([types[0]])
    } else {
        Err(syn::Error::new_spanned(seg, message))
    }
}

fn two<'a>(seg: &'a syn::PathSegment, message: &str) -> syn::Result<[&'a syn::Type; 2]> {
    let types = type_args(seg)?;
    if types.len() == 2 {
        Ok([types[0], types[1]])
    } else {
        Err(syn::Error::new_spanned(seg, message))
    }
}

fn is_byte_slice(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Paren(inner) => is_byte_slice(&inner.elem),
        syn::Type::Group(inner) => is_byte_slice(&inner.elem),
        syn::Type::Slice(slice) => match &*slice.elem {
            syn::Type::Path(path) => {
                path.qself.is_none()
                    && path.path.segments.len() == 1
                    && path.path.segments[0].ident == "u8"
                    && path.path.segments[0].arguments.is_none()
            }
            _ => false,
        },
        _ => false,
    }
}

fn is_str(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Paren(inner) => is_str(&inner.elem),
        syn::Type::Group(inner) => is_str(&inner.elem),
        syn::Type::Path(path) => {
            path.qself.is_none()
                && path.path.segments.len() == 1
                && path.path.segments[0].ident == "str"
                && path.path.segments[0].arguments.is_none()
        }
        _ => false,
    }
}

fn unsupported(tokens: impl quote::ToTokens) -> syn::Error {
    syn::Error::new_spanned(
        tokens,
        "this type cannot cross the bridge. Use `String`, `&str` (only as a parameter), \
         `Vec<T>`, `Option<T>`, `Result<T, E>`, or a number \
         (`i8`, `i16`, `i32`, `i64`, `i128`, `u8`, `u16`, `u32`, `u64`, `u128`, `f32`, `f64`)",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand(attr: &str, item: &str) -> Result<String, String> {
        let attr = if attr.is_empty() {
            proc_macro2::TokenStream::new()
        } else {
            syn::parse_str(attr).unwrap()
        };
        let item = syn::parse_str(item).unwrap();
        match expand_in("native", true, attr, item) {
            Ok(tokens) => Ok(pretty(tokens)),
            Err(error) => Err(error.to_string()),
        }
    }

    fn pretty(tokens: proc_macro2::TokenStream) -> String {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "hex-ffi-expand-{}-{}.rs",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&path, tokens.to_string()).unwrap();
        let status = std::process::Command::new("rustfmt")
            .args(["--edition", "2021"])
            .arg(&path)
            .status()
            .expect("rustfmt");
        assert!(status.success(), "rustfmt");
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        text
    }

    #[test]
    fn names_become_lower_camel_case() {
        assert_eq!(camel("resize_image"), "resizeImage");
        assert_eq!(camel("slugify"), "slugify");
        assert_eq!(camel("decode_u8"), "decodeU8");
        assert_eq!(package_ident("hex-ffi"), "hex_ffi");
    }

    #[test]
    fn export_builds_a_c_entry() {
        let item = r#"
            pub fn slugify(title: String) -> String { title }
        "#;
        let image = r#"
            pub fn resize_image(bytes: Vec<u8>, width: u32) -> Result<Vec<u8>, String> {
                let _ = width;
                Ok(bytes)
            }
        "#;
        let text = r#"
            pub fn len_of(title: &str) -> i64 { title.len() as i64 }
        "#;
        let nested = r#"
            pub fn first(values: Option<Vec<String>>) -> Option<String> { None }
        "#;
        let ready = "pub fn ready() -> i32 { 1 }";
        let hold = "pub fn hold() -> i64 { 1 }";
        let wide = "pub fn double(n: i128) -> i128 { n * 2 }";
        let mut out = String::new();
        for (attr, item) in [
            ("", item),
            ("", image),
            ("", text),
            ("", nested),
            ("", ready),
            ("blocking", hold),
            ("", wide),
        ] {
            out.push_str(&expand(attr, item).unwrap());
            out.push('\n');
        }
        insta::assert_snapshot!(out);
    }

    #[test]
    fn export_rejects_what_cannot_cross() {
        let cases = [
            ("private", "", "fn f(n: i32) -> i32 { n }"),
            ("generic", "", "pub fn f<T>(value: T) -> T { value }"),
            ("unit", "", "pub fn f(n: i32) { let _ = n; }"),
            ("reference", "", "pub fn f(title: &str) -> &str { title }"),
            (
                "nested reference",
                "",
                "pub fn f(parts: Vec<&str>) -> i32 { 0 }",
            ),
            ("bool", "", "pub fn f(value: bool) -> bool { value }"),
            ("arguments", "name = \"x\"", "pub fn f(n: i32) -> i32 { n }"),
        ];
        let mut out = String::new();
        for (name, attr, item) in cases {
            let err = expand(attr, item).unwrap_err();
            out.push_str(name);
            out.push_str(":\n");
            out.push_str(&err);
            out.push_str("\n\n");
        }
        insta::assert_snapshot!(out);
    }
}
