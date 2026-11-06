//! Writes the JSON document of the JSON benchmark: an array of `n` records
//! with ints, floats, bools, nulls, nested objects and arrays, and strings
//! with escapes and non-ASCII text. Always the same for the same `n`.

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(5000);
    let mut out = String::from("[");
    for i in 0..n {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"id\":{i},\"name\":\"user {i} \\\"quoted\\\" caf\u{e9}\",\"score\":{}.{:02},\
             \"active\":{},\"tags\":[\"a\",\"b{}\",\"line\\nbreak\"],\
             \"address\":{{\"city\":\"Jakarta\",\"zip\":\"{:05}\",\"geo\":[{}.5,-{}.25]}},\
             \"note\":null}}",
            i % 1000,
            i % 100,
            i % 2 == 0,
            i % 7,
            i % 99999,
            i % 90,
            i % 180,
        ));
    }
    out.push(']');
    print!("{out}");
}
