//! `#[abi]`: the C entry of a function of the runtime (D422).
//!
//! For the runtime alone: a `[native]` crate uses `#[export]`. The function
//! stays as it is written, safe, with safe types; next to it comes an
//! `extern "C"` function whose symbol is the function's name, which
//! compiled code calls. It turns each argument into the type the function
//! takes (`crate::value::Arg`) and gives back what it returns
//! (`crate::value::Ret`). Nothing is copied or counted on the way, and no
//! panic is caught.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{GenericArgument, PathArguments, Type};

pub fn expand(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    if !attr.is_empty() {
        return Err(syn::Error::new_spanned(attr, "`#[abi]` takes no arguments"));
    }
    let func: syn::ItemFn = syn::parse2(item)?;
    crate::check_fn(&func)?;
    let name = &func.sig.ident;
    let symbol = name.to_string();
    let mut params = Vec::new();
    let mut args = Vec::new();
    let mut wide = false;
    for (index, input) in func.sig.inputs.iter().enumerate() {
        let syn::FnArg::Typed(typed) = input else {
            return Err(syn::Error::new_spanned(input, "`#[abi]` is for functions"));
        };
        wide |= crate::is_wide(&typed.ty);
        let mut ty = (*typed.ty).clone();
        name_lifetimes(&mut ty);
        let arg = format_ident!("arg{index}");
        params.push(quote!(#arg: <#ty as crate::value::Arg<'h>>::Abi));
        args.push(quote!(crate::value::Arg::from_abi(&#arg)));
    }
    let call = quote!(#name(#(#args),*));
    let (ret, call) = match &func.sig.output {
        syn::ReturnType::Default => (quote!(), call),
        syn::ReturnType::Type(_, ty) => {
            wide |= crate::is_wide(ty);
            (
                quote!(-> <#ty as crate::value::Ret>::Abi),
                quote!(crate::value::Ret::into_abi(#call)),
            )
        }
    };
    let entry = |convention: &str| {
        quote! {
            #[export_name = #symbol]
            unsafe extern #convention fn entry<'h>(#(#params),*) #ret {
                // SAFETY: compiled code gives each argument as the type
                // says, and keeps what is borrowed until this returns.
                unsafe { #call }
            }
        }
    };
    // On Windows a call with 128-bit numbers has another convention (D398).
    let entries = if wide {
        let (elsewhere, windows) = (entry("C"), entry("sysv64"));
        quote! {
            #[cfg(not(windows))]
            #elsewhere
            #[cfg(windows)]
            #windows
        }
    } else {
        entry("C")
    };
    let conditions = func.attrs.iter().filter(|a| a.path().is_ident("cfg"));
    Ok(quote! {
        #[inline]
        #func

        #(#conditions)*
        #[allow(unsafe_code, clippy::extra_unused_lifetimes)]
        const _: () = {
            #entries
        };
    })
}

/// Names the lifetimes a type leaves out: a function's own are all the
/// time of the call.
fn name_lifetimes(ty: &mut Type) {
    let call = || syn::Lifetime::new("'h", Span::call_site());
    match ty {
        Type::Group(inner) => name_lifetimes(&mut inner.elem),
        Type::Paren(inner) => name_lifetimes(&mut inner.elem),
        Type::Slice(inner) => name_lifetimes(&mut inner.elem),
        Type::Reference(refer) => {
            refer.lifetime = Some(call());
            name_lifetimes(&mut refer.elem);
        }
        Type::Path(path) => {
            for segment in &mut path.path.segments {
                let PathArguments::AngleBracketed(args) = &mut segment.arguments else {
                    continue;
                };
                for arg in &mut args.args {
                    match arg {
                        GenericArgument::Lifetime(lifetime) => *lifetime = call(),
                        GenericArgument::Type(ty) => name_lifetimes(ty),
                        _ => {}
                    }
                }
            }
        }
        _ => {}
    }
}
