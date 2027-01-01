//! `#[export]` turns one Rust function into the C entry Hex calls.
//! `#[record]`, `#[variant]` and `#[opaque]` give that value the Hex layout.

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{format_ident, quote};

mod types;

/// A struct Hex sees as a record. Fields are stored in the runtime's slots.
#[proc_macro_attribute]
pub fn record(attr: TokenStream, item: TokenStream) -> TokenStream {
    finish(attr, item, types::expand_record)
}

/// An enum Hex sees as a variant. Cases are numbered in declaration order.
#[proc_macro_attribute]
pub fn variant(attr: TokenStream, item: TokenStream) -> TokenStream {
    finish(attr, item, types::expand_variant)
}

/// A struct Hex cannot inspect. Its `Drop` runs when the last Hex holder
/// is released.
#[proc_macro_attribute]
pub fn opaque(attr: TokenStream, item: TokenStream) -> TokenStream {
    finish(attr, item, types::expand_opaque)
}

/// The function that starts the app on iOS, where the system, or a library
/// such as SDL, wants to be first and to call the program itself (D462):
///
/// ```ignore
/// #[start]
/// fn start(argc: c_int, argv: *mut *mut c_char, program: Program) -> c_int {
///     // SAFETY: `program` is the `main` that SDL asks for.
///     unsafe { SDL_RunApp(argc, argv, Some(program), std::ptr::null_mut()) }
/// }
/// ```
///
/// It is given what the C `main` is, and the Hex program, which it calls once
/// on the main thread. On other systems a program starts by itself, and the
/// function is left out. One crate of a program can have it.
#[proc_macro_attribute]
pub fn start(attr: TokenStream, item: TokenStream) -> TokenStream {
    finish(attr, item, expand_start)
}

fn expand_start(item: proc_macro2::TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    let func: syn::ItemFn = syn::parse2(item)?;
    let sig = &func.sig;
    let is_plain = sig.asyncness.is_none()
        && sig.unsafety.is_none()
        && sig.abi.is_none()
        && sig.generics.params.is_empty();
    if !is_plain || sig.inputs.len() != 3 || matches!(sig.output, syn::ReturnType::Default) {
        return Err(syn::Error::new_spanned(
            sig,
            "write it as `fn start(argc: c_int, argv: *mut *mut c_char, \
             program: hex_ffi::Program) -> c_int`",
        ));
    }
    let name = &sig.ident;
    Ok(quote! {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        #func

        #[cfg(any(target_os = "ios", target_os = "android"))]
        const _: () = {
            use ::std::ffi::{c_char, c_int};
            extern "C" {
                /// That of the Hex program.
                fn main(argc: c_int, argv: *mut *mut c_char) -> c_int;
            }
            /// Where the app begins, as `hex build` tells the linker; on
            /// Android the Java of the crate calls it.
            #[no_mangle]
            extern "C" fn hex_start_app(argc: c_int, argv: *mut *mut c_char) -> c_int {
                #[cfg(target_os = "android")]
                ::hex_ffi::log_output();
                #name(argc, argv, main)
            }
        };
    })
}

fn finish(
    attr: TokenStream,
    item: TokenStream,
    expand: fn(proc_macro2::TokenStream) -> syn::Result<proc_macro2::TokenStream>,
) -> TokenStream {
    if !attr.is_empty() {
        return syn::Error::new(Span::call_site(), "write this attribute with no arguments")
            .to_compile_error()
            .into();
    }
    match expand(item.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Builds the C entry Hex calls for this function.
///
/// The Hex name is lower camel case: `resize_image` becomes `resizeImage`.
/// The symbol is `hex_export_<crate>_resizeImage`, where `<crate>` is the
/// Cargo package name with every character that is not a letter or digit
/// replaced by `_`. A `String` and arrays are copied, and a `&str` is
/// lent. The caller keeps the argument objects and owns the returned
/// object.
#[proc_macro_attribute]
pub fn export(attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut package = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "crate".to_string());
    // The runtime's code is the package `hex-runtime-core`, wrapped by
    // `hex-runtime` into the archive (T459); the compiler calls its exports
    // by the name of the archive's package.
    if package == "hex-runtime-core" {
        package = "hex-runtime".to_string();
    }
    match expand_in(&package, attr.into(), item.into()) {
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

fn expand_in(
    package: &str,
    attr: proc_macro2::TokenStream,
    item: proc_macro2::TokenStream,
) -> syn::Result<proc_macro2::TokenStream> {
    let runs = check_attr(attr)?;
    let func: syn::ItemFn = syn::parse2(item)?;
    check_fn(&func)?;
    let camel = camel(&func.sig.ident.to_string());
    let export_name = format_ident!(
        "hex_export_{}_{}",
        package_ident(package),
        camel,
        span = func.sig.ident.span()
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
        let name = param_name(&typed.pat)?;
        let abi = classify(&typed.ty, Place::Param)?;
        let c_ty = c_type(&typed.ty, abi);
        let binding = format_ident!("__hex_arg{index}");
        let raw = format_ident!("__hex_raw{index}");
        c_args.push(quote!(#name: #c_ty));
        match abi {
            Abi::Str => {
                // Borrowed, not copied: the caller keeps the string, and
                // a short one lives in `#name` itself (D131).
                binds.push(quote! {
                    let #binding: &str = unsafe { ::hex_ffi::str_of(&#name) };
                });
                raw_lets.push(quote! { let #raw = #name as usize; });
                blocking_binds.push(quote! {
                    let #name = #raw as #c_ty;
                    let #binding: &str = unsafe { ::hex_ffi::str_of(&#name) };
                });
                call.push(quote!(#binding));
            }
            Abi::Bytes => {
                binds.push(quote! {
                    let #binding: &[u8] = unsafe { ::hex_ffi::bytes_of(#name) };
                });
                raw_lets.push(quote! { let #raw = #name as usize; });
                blocking_binds.push(quote! {
                    let #name = #raw as #c_ty;
                    let #binding: &[u8] = unsafe { ::hex_ffi::bytes_of(#name) };
                });
                call.push(quote!(#binding));
            }
            Abi::Borrow => {
                let syn::Type::Reference(refer) = strip(&typed.ty) else {
                    unreachable!("a borrow is a reference");
                };
                let ty = &*refer.elem;
                binds.push(quote! {
                    let #binding: &#ty = unsafe { <#ty as ::hex_ffi::HexOpaque>::borrow(#name) };
                });
                raw_lets.push(quote! { let #raw = #name as usize; });
                blocking_binds.push(quote! {
                    let #name = #raw as #c_ty;
                    let #binding: &#ty = unsafe { <#ty as ::hex_ffi::HexOpaque>::borrow(#name) };
                });
                call.push(quote!(#binding));
            }
            Abi::Object => {
                let ty = &*typed.ty;
                // Hex keeps an opaque value; Rust only borrows it (D79).
                checks.push(quote::quote_spanned! {ty_span(ty)=>
                    const _: () = if <#ty as ::hex_ffi::HexValue>::HOLDS_OPAQUE {
                        panic!("this holds an `#[opaque]` value, which Hex keeps: take the opaque value itself as `&T`");
                    };
                });
                binds.push(quote! {
                    let #binding = unsafe { <#ty as ::hex_ffi::HexValue>::from_abi(#name) };
                });
                raw_lets.push(quote! { let #raw = #name as usize; });
                blocking_binds.push(quote! {
                    let #name = #raw as #c_ty;
                    let #binding = unsafe { <#ty as ::hex_ffi::HexValue>::from_abi(#name) };
                });
                call.push(quote!(#binding));
            }
            Abi::Callback => {
                // Kept before the call leaves this task's stack.
                let ty = &*typed.ty;
                let code = format_ident!("__hex_call{index}");
                c_args.push(quote!(#code: u64));
                let keep = quote! {
                    let #binding = unsafe { <#ty>::from_abi(#name, #code) };
                };
                binds.push(keep.clone());
                raw_lets.push(keep);
                call.push(quote!(#binding));
            }
            Abi::Unit => unreachable!("`()` is no parameter"),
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
        syn::ReturnType::Default => (quote!(()), None, Abi::Unit),
        syn::ReturnType::Type(_, ty) => {
            let abi = classify(ty, Place::Return)?;
            (c_type(ty, abi), Some(ty), abi)
        }
    };
    let run = match ret_abi {
        Abi::Unit => quote!(#fn_name(#(#call),*)),
        _ => quote! {{
            let __hex_result = #fn_name(#(#call),*);
            <#ret_ty as ::hex_ffi::HexValue>::into_abi(__hex_result)
        }},
    };
    let wide = ret_ty.is_some_and(|ty| is_wide(ty))
        || func
            .sig
            .inputs
            .iter()
            .any(|arg| matches!(arg, syn::FnArg::Typed(typed) if is_wide(&typed.ty)));
    let fallback = match ret_abi {
        Abi::Object | Abi::Str | Abi::Bytes | Abi::Borrow => {
            quote!(unsafe { ::hex_ffi::placeholder() })
        }
        Abi::Unit => quote!(()),
        Abi::Callback | Abi::Scalar => quote!(unsafe { std::mem::zeroed() }),
    };
    // Both hand the call to a worker, and wait for it.
    let guard = match runs {
        Runs::Here => None,
        Runs::Blocking => Some(quote!(guard_blocking)),
        Runs::Main => Some(quote!(guard_main)),
    };
    let body = if let Some(guard) = guard {
        quote! {
            #(#raw_lets)*
            let mut __hex_slot = std::mem::MaybeUninit::<#c_ret>::uninit();
            let __hex_slot_ptr = __hex_slot.as_mut_ptr() as usize;
            let __hex_panicked = ::hex_ffi::#guard(move || {
                #(#blocking_binds)*
                let __hex_abi = #run;
                unsafe { (__hex_slot_ptr as *mut #c_ret).write(__hex_abi) };
            });
            if __hex_panicked {
                #fallback
            } else {
                unsafe { __hex_slot.assume_init() }
            }
        }
    } else {
        quote! {
            match ::hex_ffi::guard(|| {
                #(#binds)*
                #run
            }) {
                Some(value) => value,
                None => #fallback,
            }
        }
    };
    let entry = quote! {
        /// # Safety
        ///
        /// Object arguments are live Hex values and stay owned by the caller.
        /// The caller owns the returned object.
        #[allow(non_snake_case)]
        #[no_mangle]
        pub unsafe extern "C" fn #export_name(#(#c_args),*) -> #c_ret {
            #(#checks)*
            #body
        }
    };
    // On Windows a call with 128-bit numbers has another convention (D398).
    let entry = if wide {
        quote!(::hex_ffi::wide_abi! { #entry })
    } else {
        entry
    };
    Ok(quote! {
        #func

        #entry
    })
}

/// Whether `ty` is a 128-bit number, passed as it is.
fn is_wide(ty: &syn::Type) -> bool {
    matches!(strip(ty), syn::Type::Path(path) if path
        .path
        .segments
        .last()
        .is_some_and(|seg| seg.ident == "i128" || seg.ident == "u128"))
}

/// Where the call of an exported function runs.
enum Runs {
    /// On the thread and the stack of the calling task.
    Here,
    /// On the stack of the worker thread, while the task waits.
    Blocking,
    /// On the main thread of the program, while the task waits.
    Main,
}

fn check_attr(attr: proc_macro2::TokenStream) -> syn::Result<Runs> {
    if attr.is_empty() {
        return Ok(Runs::Here);
    }
    if let Ok(ident) = syn::parse2::<syn::Ident>(attr.clone()) {
        if ident == "blocking" {
            return Ok(Runs::Blocking);
        }
        if ident == "main" {
            return Ok(Runs::Main);
        }
    }
    Err(syn::Error::new(
        Span::call_site(),
        "write `#[export]`, `#[export(blocking)]` or `#[export(main)]`",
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
    /// `Callback<T>`: a closure, and what calls it (WA9).
    Callback,
    /// `()`, only as a result.
    Unit,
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
        Abi::Callback => quote!(*mut ::hex_ffi::Header),
        Abi::Unit => quote!(()),
        Abi::Scalar => quote!(#ty),
    }
}

fn classify(ty: &syn::Type, place: Place) -> syn::Result<Abi> {
    match ty {
        syn::Type::Paren(inner) => classify(&inner.elem, place),
        syn::Type::Group(inner) => classify(&inner.elem, place),
        syn::Type::Reference(refer) => classify_ref(refer, place),
        syn::Type::Path(path) => classify_path(path, place),
        syn::Type::Tuple(tuple) if tuple.elems.is_empty() => match place {
            Place::Return => Ok(Abi::Unit),
            Place::Param | Place::Nested => Err(syn::Error::new_spanned(
                ty,
                "`()` is only a result, on its own",
            )),
        },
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

fn classify_path(path: &syn::TypePath, place: Place) -> syn::Result<Abi> {
    if path.qself.is_some() {
        return Err(unsupported(path));
    }
    let Some(seg) = path.path.segments.last() else {
        return Err(unsupported(path));
    };
    match seg.ident.to_string().as_str() {
        "i8" | "i16" | "i32" | "i64" | "i128" | "u8" | "u16" | "u32" | "u64" | "u128" | "f32"
        | "f64" | "bool" => {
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
        // A type of the crate's own may have this name, but no arguments.
        "Callback" if !seg.arguments.is_none() => {
            let [inner] = one(seg, "`Callback` takes one type, such as `Callback<String>`")?;
            if let syn::Type::Tuple(_) = strip(inner) {
                return Err(syn::Error::new_spanned(
                    inner,
                    "a `Callback` has one argument; put several in a `#[record]`",
                ));
            }
            classify(inner, Place::Nested)?;
            match place {
                Place::Param => Ok(Abi::Callback),
                Place::Return | Place::Nested => Err(syn::Error::new_spanned(
                    seg,
                    "a `Callback` is only a parameter, on its own",
                )),
            }
        }
        "char" | "isize" | "usize" => Err(unsupported(seg)),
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
         `Vec<T>`, `Option<T>`, `Result<T, E>`, `Callback<T>` (only as a parameter), `bool`, \
         or a number \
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
        match expand_in("native", attr, item) {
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
        let listen = "pub fn listen(on: bool, each: Callback<String>) {}";
        let wide = "pub fn double(n: i128) -> i128 { n * 2 }";
        let mut out = String::new();
        for (attr, item) in [
            ("", item),
            ("", image),
            ("", text),
            ("", nested),
            ("", ready),
            ("blocking", hold),
            ("", listen),
            ("blocking", listen),
            ("main", hold),
            ("", wide),
        ] {
            out.push_str(&expand(attr, item).unwrap());
            out.push('\n');
        }
        insta::assert_snapshot!(out);
    }

    #[test]
    fn start_is_where_an_app_begins() {
        let tokens = |text: &str| text.parse::<proc_macro2::TokenStream>().unwrap();
        let start = "fn start(argc: c_int, argv: *mut *mut c_char, program: Program) -> c_int \
                     { unsafe { program(argc, argv) } }";
        let expanded = expand_start(tokens(start)).unwrap();
        let file: syn::File = syn::parse2(expanded).unwrap();
        // All of it is for iOS alone.
        assert_eq!(file.items.len(), 2);
        let text = quote!(#file).to_string();
        assert_eq!(text.matches("target_os = \"ios\"").count(), 2);
        assert!(text.contains("fn hex_start_app"), "{text}");
        for wrong in [
            "fn start() -> c_int { 0 }",
            "fn start(a: i32, b: i32, c: i32) {}",
        ] {
            let error = expand_start(tokens(wrong)).unwrap_err().to_string();
            assert!(error.contains("program: hex_ffi::Program"), "{error}");
        }
    }

    #[test]
    fn export_rejects_what_cannot_cross() {
        let cases = [
            ("private", "", "fn f(n: i32) -> i32 { n }"),
            ("generic", "", "pub fn f<T>(value: T) -> T { value }"),
            ("unit argument", "", "pub fn f(n: ()) -> i32 { 1 }"),
            ("unit inside", "", "pub fn f() -> Option<()> { None }"),
            (
                "callback back",
                "",
                "pub fn f() -> Callback<i32> { todo!() }",
            ),
            (
                "callback inside",
                "",
                "pub fn f(all: Vec<Callback<i32>>) {}",
            ),
            (
                "callback of two",
                "",
                "pub fn f(done: Callback<(i32, i32)>) {}",
            ),
            ("reference", "", "pub fn f(title: &str) -> &str { title }"),
            (
                "nested reference",
                "",
                "pub fn f(parts: Vec<&str>) -> i32 { 0 }",
            ),
            ("char", "", "pub fn f(value: char) -> bool { true }"),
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
