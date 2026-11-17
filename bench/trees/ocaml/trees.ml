(* Binary trees in OCaml, single-threaded, as bench/trees/hex/trees.hex.
   A constant [Leaf] is not allocated. With LEAVES=1 each leaf is a block,
   as in Hex and Rust. *)

type tree =
  | Leaf
  | Node of tree * tree
  | Box of unit

let leaves =
  match Sys.getenv_opt "LEAVES" with
  | Some "1" -> true
  | _ -> false

let leaf () = if leaves then Box () else Leaf

let rec make depth =
  if depth = 0 then Node (leaf (), leaf ())
  else Node (make (depth - 1), make (depth - 1))

let rec check = function
  | Leaf | Box () -> 0
  | Node (left, right) -> 1 + check left + check right

let () =
  let n = try int_of_string Sys.argv.(1) with _ -> 18 in
  let max_depth = max 6 n in
  let stretch = max_depth + 1 in
  Printf.printf "stretch tree of depth %d\t check: %d\n" stretch
    (check (make stretch));
  let long = make max_depth in
  let depth = ref 4 in
  while !depth <= max_depth do
    let iterations = 1 lsl (max_depth - !depth + 4) in
    let total = ref 0 in
    for _ = 1 to iterations do
      total := !total + check (make !depth)
    done;
    Printf.printf "%d\t trees of depth %d\t check: %d\n" iterations !depth !total;
    depth := !depth + 2
  done;
  Printf.printf "long lived tree of depth %d\t check: %d\n%!" max_depth
    (check long)
