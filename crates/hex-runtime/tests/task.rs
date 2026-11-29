//! Task stacks and switching (T62): tasks take turns on one thread, keep
//! their registers and stack across a switch, and a stack overflow hits the
//! guard.

use std::cell::{Cell, RefCell};
use std::hint::black_box;
use std::process::Command;
use std::rc::Rc;

use hex_runtime::task::{
    header_field, header_of, hex_preempt, spawn, yield_now, Local, Stack, BUDGET, BUDGET_AT,
    HEADER_SIZE, STACK_ALIGN, STACK_FLOOR, STACK_SIZE,
};

#[test]
fn stack_has_a_guard_below_one_megabyte() {
    let stack = Stack::new().unwrap();
    assert_eq!(stack.size(), STACK_SIZE - HEADER_SIZE);
    assert_eq!(stack.top() as usize - stack.limit() as usize, stack.size());
    // SAFETY: the lowest and highest usable bytes.
    unsafe {
        stack.limit().write(1);
        stack.top().sub(1).write(2);
        assert_eq!(stack.limit().read() + stack.top().sub(1).read(), 3);
    }
}

#[test]
fn the_region_is_aligned_so_code_finds_its_header() {
    // Compiled code finds the header and the stack's floor from its stack
    // pointer alone (D30, D46, T63).
    let stack = Stack::new().unwrap();
    assert_eq!(stack.limit() as usize % STACK_ALIGN, STACK_FLOOR);
    assert_eq!(header_of(stack.top() as usize - 1), stack.header());
    assert_eq!(header_of(stack.limit() as usize), stack.header());
    // SAFETY: the header of a live stack.
    assert_eq!(unsafe { (*stack.header()).budget }, BUDGET);
    // What compiled code reads: the region's last byte, then back.
    let last = (stack.limit() as usize) | (STACK_ALIGN - 1);
    let budget = (last as isize + header_field(BUDGET_AT) as isize) as usize;
    assert_eq!(budget, stack.header() as usize + BUDGET_AT);
}

#[test]
fn the_header_shares_a_page_with_the_top_of_the_stack() {
    // A task that never goes deep holds one page: a server keeps a few
    // tasks for each connection that waits.
    let stack = Stack::new().unwrap();
    let page = 4096;
    assert_eq!(stack.top(), stack.header().cast());
    assert_eq!(
        (stack.top() as usize - 1) / page,
        (stack.header() as usize + HEADER_SIZE - 1) / page
    );
}

#[test]
fn preempt_refills_the_budget_and_lets_others_run() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut local = Local::new();
    let busy = log.clone();
    local
        .spawn(move || {
            let marker = 0u8;
            let header = header_of(&marker as *const u8 as usize);
            for round in 0..3 {
                // What compiled code does when the budget runs out.
                // SAFETY: the header of this task's own region.
                unsafe { (*header).budget = -1 };
                hex_preempt();
                // SAFETY: as above.
                let budget = unsafe { (*header).budget };
                busy.borrow_mut()
                    .push(format!("busy{round}:{}", budget == BUDGET));
            }
        })
        .unwrap();
    let other = log.clone();
    local
        .spawn(move || {
            for round in 0..3 {
                other.borrow_mut().push(format!("other{round}"));
                yield_now();
            }
        })
        .unwrap();
    local.run();
    assert_eq!(
        log.borrow().join(" "),
        "other0 busy0:true other1 busy1:true other2 busy2:true"
    );
}

#[test]
fn tasks_take_turns() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut local = Local::new();
    for name in ["a", "b", "c"] {
        let log = log.clone();
        local
            .spawn(move || {
                for round in 0..3 {
                    log.borrow_mut().push(format!("{name}{round}"));
                    yield_now();
                }
            })
            .unwrap();
    }
    local.run();
    assert_eq!(log.borrow().join(" "), "a0 b0 c0 a1 b1 c1 a2 b2 c2");
}

#[test]
fn a_task_can_spawn_another() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut local = Local::new();
    let outer = log.clone();
    local
        .spawn(move || {
            outer.borrow_mut().push("parent starts");
            let inner = outer.clone();
            spawn(move || inner.borrow_mut().push("child runs")).unwrap();
            yield_now();
            outer.borrow_mut().push("parent ends");
        })
        .unwrap();
    local.run();
    assert_eq!(
        *log.borrow(),
        ["parent starts", "child runs", "parent ends"]
    );
}

#[test]
fn thousands_of_idle_tasks() {
    // Each stack reserves a megabyte, but only its top pages are touched.
    let count = Rc::new(Cell::new(0u64));
    let mut local = Local::new();
    for i in 0..5000u64 {
        let count = count.clone();
        local
            .spawn(move || {
                for _ in 0..3 {
                    yield_now();
                }
                count.set(count.get() + i);
            })
            .unwrap();
    }
    local.run();
    assert_eq!(count.get(), 5000 * 4999 / 2);
}

#[test]
fn registers_and_locals_survive_a_switch() {
    let results = Rc::new(RefCell::new(Vec::new()));
    let mut local = Local::new();
    for seed in 1..=4u64 {
        let results = results.clone();
        local
            .spawn(move || {
                let mut int = black_box(seed);
                let mut float = black_box(seed as f64) * 0.5;
                for _ in 0..10 {
                    int = int.wrapping_mul(31).wrapping_add(7);
                    float = float * 1.5 + 0.25;
                    yield_now();
                }
                results.borrow_mut().push((seed, int, float));
            })
            .unwrap();
    }
    local.run();
    let mut want = Vec::new();
    for seed in 1..=4u64 {
        let (mut int, mut float) = (seed, seed as f64 * 0.5);
        for _ in 0..10 {
            int = int.wrapping_mul(31).wrapping_add(7);
            float = float * 1.5 + 0.25;
        }
        want.push((seed, int, float));
    }
    assert_eq!(*results.borrow(), want);
}

fn deep(n: u32) -> u64 {
    let frame = black_box([n as u8; 256]);
    if n == 0 {
        return u64::from(frame[0]);
    }
    deep(n - 1) + u64::from(frame[1])
}

#[test]
fn deep_recursion_fits_in_the_stack() {
    // Roughly half the stack in a debug build, where a frame of `deep`
    // takes about 600 bytes; 2000 levels would hit the guard page.
    let result = Rc::new(Cell::new(0));
    let mut local = Local::new();
    let out = result.clone();
    local.spawn(move || out.set(deep(800))).unwrap();
    local.run();
    assert!(result.get() > 0);
}

#[test]
fn a_panic_in_a_task_reaches_run() {
    let mut local = Local::new();
    local.spawn(|| panic!("boom")).unwrap();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| local.run()));
    assert!(caught.is_err());
}

#[allow(unconditional_recursion)]
fn endless(n: u64) -> u64 {
    let frame = black_box([n; 64]);
    endless(n + 1) + frame[0]
}

/// Run by [`overflow_hits_the_guard_page`] in a child process.
#[test]
#[ignore]
fn overflow_child() {
    if std::env::var_os("HEX_OVERFLOW_CHILD").is_none() {
        return;
    }
    let mut local = Local::new();
    local
        .spawn(|| {
            black_box(endless(0));
        })
        .unwrap();
    local.run();
}

#[test]
fn overflow_hits_the_guard_page() {
    use std::os::unix::process::ExitStatusExt;
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "overflow_child", "--ignored", "--nocapture"])
        .env("HEX_OVERFLOW_CHILD", "1")
        .output()
        .unwrap();
    let signal = output.status.signal();
    assert!(
        signal == Some(libc::SIGSEGV) || signal == Some(libc::SIGBUS),
        "the child should die on the guard page, got {:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}
