//! What compiled code asks of the running task, in the browser, where the
//! whole program is one.

/// What compiled code reads where a native task has its header
/// (`TaskHeader`): all zero, so no arena.
#[export_name = "hex_task_header"]
pub static HEADER: [u64; 8] = [0; 8];
