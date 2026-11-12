use hex_ffi::{export, opaque};

/// The titles a library holds. Hex keeps it; Rust only borrows it.
#[opaque]
pub struct Catalog {
    titles: Vec<String>,
}

#[export]
pub fn open_catalog(titles: Vec<String>) -> Catalog {
    Catalog { titles }
}

#[export]
pub fn catalog_has(catalog: &Catalog, title: &str) -> Option<i64> {
    catalog
        .titles
        .iter()
        .position(|t| t == title)
        .map(|i| i as i64)
}

/// A slow job, run off the scheduler while the task waits.
#[export(blocking)]
pub fn bind_copies(title: String, copies: u32) -> String {
    std::thread::sleep(std::time::Duration::from_millis(20));
    format!("{} x{copies}", title.to_uppercase())
}
