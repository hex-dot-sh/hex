//! Where a C function gets the arguments around a 128-bit integer.
//!
//! One that finds a single integer register left goes on the stack whole.
//! What the next argument gets is then not what the code generators do. The
//! platform says that on arm64 the last register stays empty, and Cranelift
//! uses it; and that on x86-64 the next integer gets it, and Cranelift and
//! LLVM 19 leave it empty. So the arguments go to them in another order.

use std::collections::HashSet;

/// What decides the place of a parameter.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Param {
    /// An integer or an address, of at most 64 bits.
    Int,
    /// An integer of 128 bits.
    Wide,
    Float,
}

/// The order to give the code generator `params` in, `None` for one that is
/// only there to fill a register; or `None` when it is their own. `even`
/// says that a 128-bit integer starts at an even register.
pub(crate) fn order(params: &[Param], arm64: bool, even: bool) -> Option<Vec<Option<usize>>> {
    if !params.contains(&Param::Wide) {
        return None;
    }
    let registers = if arm64 { 8 } else { 6 };
    let mut order = Vec::new();
    let mut taken = HashSet::new();
    let mut used = 0;
    for (at, param) in params.iter().enumerate() {
        if !taken.insert(at) {
            continue;
        }
        match param {
            Param::Wide if used + 1 == registers => {
                if arm64 {
                    order.push(None);
                } else {
                    let next = (at + 1..params.len()).find(|i| params[*i] == Param::Int);
                    order.extend(next.filter(|i| taken.insert(*i)).map(Some));
                }
                used = registers;
            }
            Param::Wide if used < registers => used += if even { used % 2 } else { 0 } + 2,
            Param::Int => used = registers.min(used + 1),
            Param::Wide | Param::Float => {}
        }
        order.push(Some(at));
    }
    let own = order.iter().copied().eq((0..params.len()).map(Some));
    (!own).then_some(order)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_register_goes_where_the_platform_says() {
        let of = |params: &str, arm64: bool, even: bool| -> String {
            let kinds: Vec<_> = (params.chars())
                .map(|c| match c {
                    'w' => Param::Wide,
                    'f' => Param::Float,
                    _ => Param::Int,
                })
                .collect();
            let shown = |at: Option<usize>| at.map_or("-".to_string(), |at| at.to_string());
            match order(&kinds, arm64, even) {
                Some(order) => order.into_iter().map(shown).collect::<Vec<_>>().join(" "),
                None => "own".to_string(),
            }
        };
        // x86-64: six registers, and the next integer takes the last one.
        assert_eq!(of("iiiiwi", false, false), "own");
        assert_eq!(of("iiiiiwfii", false, false), "0 1 2 3 4 7 5 6 8");
        assert_eq!(of("iiiiiwwi", false, false), "0 1 2 3 4 7 5 6");
        assert_eq!(of("iiiwwi", false, false), "0 1 2 3 5 4");
        assert_eq!(of("iiiiiwf", false, false), "own");
        assert_eq!(of("iiiiiiwi", false, false), "own");
        // arm64: eight, and the last one stays empty.
        assert_eq!(of("iiiiiiiwi", true, false), "0 1 2 3 4 5 6 - 7 8");
        assert_eq!(of("iiiiiwi", true, true), "own");
        assert_eq!(of("iwiiiwi", true, true), "0 1 2 3 4 - 5 6");
        assert_eq!(of("iwiiiwi", true, false), "own");
    }
}
