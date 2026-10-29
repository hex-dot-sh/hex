//! Arrays: the elements stored inline after a small header.
//!
//! Layout: the [`Header`], the length and the capacity as `u64`s, then
//! `capacity` elements of the element type's size. The compiler gives each
//! element type its own drop function; this module has the one for arrays
//! of objects, such as the `array<string>` passed to `main` (D8).

use crate::object::{hex_alloc, hex_dec, Header, HEADER_SIZE};

/// Where the elements of an array start.
pub const ARRAY_DATA: usize = HEADER_SIZE + 16;

/// The length of the array `object`.
///
/// # Safety
///
/// `object` must be a live array.
pub unsafe fn len(object: *const Header) -> u64 {
    ((object as *const u8).add(HEADER_SIZE) as *const u64).read()
}

/// A new array of objects that takes over the references in `items`.
pub fn of_objects(items: &[*mut Header]) -> *mut Header {
    let size = ARRAY_DATA + std::mem::size_of_val(items);
    unsafe {
        let object = hex_alloc(size as u64, Some(hex_drop_object_array));
        let base = object as *mut u8;
        let count = items.len() as u64;
        (base.add(HEADER_SIZE) as *mut u64).write(count);
        (base.add(HEADER_SIZE + 8) as *mut u64).write(count);
        let data = base.add(ARRAY_DATA) as *mut *mut Header;
        std::ptr::copy_nonoverlapping(items.as_ptr(), data, items.len());
        object
    }
}

/// The element at `index` of an array of objects, borrowed.
///
/// # Safety
///
/// `object` must be a live array of objects, and `index` less than its
/// length.
pub unsafe fn object_at(object: *const Header, index: u64) -> *mut Header {
    let data = (object as *const u8).add(ARRAY_DATA) as *const *mut Header;
    data.add(index as usize).read()
}

/// The drop function of an array whose elements are objects: releases
/// each element.
///
/// # Safety
///
/// `object` must be an array of objects that is being freed.
#[no_mangle]
pub unsafe extern "C" fn hex_drop_object_array(object: *mut Header) {
    for index in 0..len(object) {
        hex_dec(object_at(object, index));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{live_objects, test_lock};
    use crate::string::{bytes, hex_string_new};

    #[test]
    fn releases_its_elements() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let items: Vec<*mut Header> = ["a", "bc"]
                .iter()
                .map(|s| hex_string_new(s.as_ptr(), s.len() as u64))
                .collect();
            let array = of_objects(&items);
            assert_eq!(len(array), 2);
            assert_eq!(bytes(object_at(array, 1)), b"bc");
            assert_eq!(live_objects(), live + 3);
            hex_dec(array);
        }
        assert_eq!(live_objects(), live);
    }
}
