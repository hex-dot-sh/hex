//! The generated file `native.hex` (T108).
//!
//! `hex build` writes it. The first line names the Cargo package, sanitized
//! the same way `#[export]` builds the C symbol: `hex-ffi` becomes
//! `hex_ffi`, and `resize_image` is called as `hex_export_hex_ffi_resizeImage`.

/// The first line of a generated `native.hex`.
pub const MARKER: &str = "// hex-native:";

/// Whether `path` is the generated bindings file, not a module whose name
/// merely ends with those letters.
pub fn is_bindings(path: &str) -> bool {
    path.rsplit(['/', '\\']).next() == Some("native.hex")
}

/// The sanitized Cargo package name on the marker line, if this text is a
/// generated bindings file.
pub fn package_of(text: &str) -> Option<&str> {
    let line = text.lines().find(|line| !line.trim().is_empty())?;
    let name = line.trim().strip_prefix(MARKER)?.trim();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// `hex-ffi` becomes `hex_ffi`, matching `#[export]`.
pub fn package_symbol(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// `resize_image` becomes `resizeImage`, matching `#[export]`.
pub fn camel(name: &str) -> String {
    let mut parts = name.split('_').filter(|part| !part.is_empty());
    let Some(first) = parts.next() else {
        return name.to_string();
    };
    let mut out = first.to_string();
    for part in parts {
        let mut chars = part.chars();
        if let Some(c) = chars.next() {
            out.extend(c.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_export_macro() {
        assert_eq!(camel("resize_image"), "resizeImage");
        assert_eq!(camel("slugify"), "slugify");
        assert_eq!(camel("decode_u8"), "decodeU8");
        assert_eq!(package_symbol("hex-ffi"), "hex_ffi");
        assert!(is_bindings("src/native.hex"));
        assert!(is_bindings("native.hex"));
        assert!(!is_bindings("src/notnative.hex"));
        assert_eq!(
            package_of("// hex-native: native\npub let slugify: string => string\n"),
            Some("native")
        );
        assert_eq!(package_of("pub let x = 1\n"), None);
    }
}
