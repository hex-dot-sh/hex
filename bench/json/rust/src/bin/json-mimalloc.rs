//! The same JSON parse and print as `json`, allocated with mimalloc (T194).

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[path = "../program.rs"]
mod program;

fn main() {
    program::run();
}
