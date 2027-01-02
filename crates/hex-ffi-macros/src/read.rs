//! What `hex build` read of the crate, held against what Rust has.
//!
//! `hex build` tells Hex the types of an export from the text of the files
//! in `src`, and Rust knows them by what the names mean. A type that
//! `hex build` passed over, by an attribute written otherwise or in a file
//! outside `src`, may have the name of one that it read, and then Hex would
//! give Rust one for the other. So it says which ones it read, and any other
//! does not build.
//!
//! A crate that this one depends on may have native types and functions too,
//! and even the package name of this one, or of the native crate of another
//! package of the program. Hex reads nothing of it, so its functions get no
//! symbol that the linker could take for the one of a crate Hex does read,
//! and its types are not taken for that crate's own ([`builds`]).

use proc_macro2::TokenStream;
use quote::quote;

/// Names the folder of the crate that `hex build` builds, and what it read
/// there: the [`digest`] of each type and function, as in `1f,2e=/a/native`.
const READ: &str = "HEX_NATIVE_READ";

/// What `hex build` read of the crate that Rust is at, when that is the one
/// it builds, and not one that it depends on.
fn read_here() -> Option<String> {
    let read = std::env::var(READ).ok()?;
    let here = std::env::var("CARGO_MANIFEST_DIR").ok()?;
    let (read, folder) = read.split_once('=')?;
    let whole = std::fs::canonicalize(&here).unwrap_or_else(|_| here.into());
    (whole == std::path::Path::new(folder)).then(|| read.to_string())
}

/// Whether `hex build` builds a `[native]` crate, be it this one or not.
pub fn is_native() -> bool {
    std::env::var_os(READ).is_some()
}

/// Whether the crate that Rust is at is the one that `hex build` builds.
pub fn builds() -> bool {
    read_here().is_some()
}

/// The start of a name that says which crate `hex build` builds here, and what
/// it read of it: two builds at once may put their libraries in one place,
/// and then only what is in a library tells whose it is. `hex build` has the
/// same (`hex-cli/src/native.rs`).
pub fn mark() -> Option<String> {
    let read = std::env::var(READ).ok()?;
    builds().then(|| format!("hex_read_{:016x}", digest(&read)))
}

/// Checks that `hex build` read the item as the attribute `kind` has it, when
/// it is what builds the crate.
pub fn check(item: &TokenStream, kind: &str) -> syn::Result<TokenStream> {
    // The attribute may be that of a crate that this one depends on, whose
    // types are no part of an export.
    if let Some(read) = read_here() {
        check_in(&read, item, kind)?;
    }
    // Cargo expands the item again when the variable is another one.
    Ok(quote! {
        const _: ::core::option::Option<&'static str> = ::core::option_env!(#READ);
    })
}

fn check_in(read: &str, item: &TokenStream, kind: &str) -> syn::Result<()> {
    // What is wrong with the item itself is said where it is expanded.
    let Ok(item) = syn::parse2::<syn::Item>(item.clone()) else {
        return Ok(());
    };
    let Some((name, text)) = described(&item) else {
        return Ok(());
    };
    let digest = format!("{:x}", digest(&format!("{kind} {text}")));
    if read.split(',').any(|one| one == digest) {
        return Ok(());
    }
    Err(syn::Error::new_spanned(
        name,
        "`hex build` did not read this, so Hex would take it for something else of its name: it \
         reads the text of the files in `src`, and the attribute has to be written as \
         `#[export]`, `#[record]`, `#[variant]` or `#[opaque]` there. If this was changed just \
         now, build again",
    ))
}

/// The name of `item`, and the item as `hex build` writes it too.
fn described(item: &syn::Item) -> Option<(&syn::Ident, String)> {
    let plain = |ty: &syn::Type| quote!(#ty).to_string();
    let named = |fields: &syn::FieldsNamed| -> String {
        (fields.named.iter())
            .filter_map(|f| Some(format!("{}:{};", f.ident.as_ref()?, plain(&f.ty))))
            .collect()
    };
    let (name, text) = match item {
        syn::Item::Struct(item) => {
            let fields = match &item.fields {
                syn::Fields::Named(fields) => named(fields),
                // `hex build` reads no struct like it, but there may be one of
                // its name that it did read.
                syn::Fields::Unnamed(_) | syn::Fields::Unit => "unnamed".to_string(),
            };
            (&item.ident, format!("struct {}{{{fields}}}", item.ident))
        }
        syn::Item::Enum(item) => {
            let cases = item.variants.iter().map(|case| match &case.fields {
                syn::Fields::Unit => format!("{};", case.ident),
                syn::Fields::Unnamed(fields) => {
                    let types = fields.unnamed.iter().map(|f| plain(&f.ty) + ";");
                    format!("{}({});", case.ident, types.collect::<String>())
                }
                syn::Fields::Named(fields) => format!("{}{{{}}};", case.ident, named(fields)),
            });
            let cases: String = cases.collect();
            (&item.ident, format!("enum {}{{{cases}}}", item.ident))
        }
        syn::Item::Fn(item) => {
            let params = item.sig.inputs.iter().map(|input| match input {
                syn::FnArg::Typed(typed) => plain(&typed.ty) + ";",
                syn::FnArg::Receiver(_) => "self;".to_string(),
            });
            let params: String = params.collect();
            let ret = match &item.sig.output {
                syn::ReturnType::Default => String::new(),
                syn::ReturnType::Type(_, ty) => plain(ty),
            };
            (
                &item.sig.ident,
                format!("fn {}({params})->{ret}", item.sig.ident),
            )
        }
        _ => return None,
    };
    Some((name, text))
}

/// A number for `text`, without its spaces and the `r#` of its names:
/// FNV-1a. `hex build` has the same (`hex-cli/src/native.rs`).
fn digest(text: &str) -> u64 {
    let text = text.replace("r#", "");
    (text.bytes().filter(|b| !b.is_ascii_whitespace())).fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_hex_build_did_not_read_is_an_error() {
        let point = quote!(
            pub struct Point {
                pub x: i64,
                pub names: Vec<Option<String>>,
            }
        );
        let read = format!(
            "1,{:x},2",
            digest("record struct Point{x:i64;names:Vec<Option<String>>;}")
        );
        assert!(check_in(&read, &point, "record").is_ok());
        for (read, kind) in [("1,2", "record"), (&read, "opaque")] {
            let error = check_in(read, &point, kind).unwrap_err();
            assert!(error
                .to_string()
                .starts_with("`hex build` did not read this"));
        }
        // Nor does it read a struct without named fields (D478).
        for handle in [
            quote!(
                pub struct Point(Vec<String>);
            ),
            quote!(
                pub struct Point;
            ),
        ] {
            for kind in ["opaque", "record"] {
                assert!(check_in(&read, &handle, kind).is_err());
            }
        }
        let shape = quote!(
            pub enum Shape {
                Dot,
                Line(i64, String),
                Box { w: f64 },
            }
        );
        let text = "variant enum Shape{Dot;Line(i64;String;);Box{w:f64;};}";
        assert!(check_in(&format!("{:x}", digest(text)), &shape, "variant").is_ok());
        let area = quote!(
            pub fn area(shape: &Shape, by: i64) -> Result<f64, String> {
                todo!()
            }
        );
        let text = "export fn area(&Shape;i64;)->Result<f64,String>";
        assert!(check_in(&format!("{:x}", digest(text)), &area, "export").is_ok());
    }
}
