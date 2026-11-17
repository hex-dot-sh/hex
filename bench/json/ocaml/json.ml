(* JSON parse and print in OCaml, as bench/json/hex/parse_print.hex: the file
   is read once, then parsed and printed compactly the given number of
   times; prints the total length in bytes. Yojson is OCaml's usual JSON
   library, as serde_json is Rust's. Yojson spells some floats with the
   full binary expansion (96.96 as 96.95999999999999), so the length is a
   little higher than Hex and Rust, which print the short form. *)

let () =
  let path = if Array.length Sys.argv > 1 then Sys.argv.(1) else "data.json" in
  let rounds =
    if Array.length Sys.argv > 2 then int_of_string Sys.argv.(2) else 20
  in
  let ic = open_in_bin path in
  let text =
    Fun.protect
      ~finally:(fun () -> close_in ic)
      (fun () -> really_input_string ic (in_channel_length ic))
  in
  let printed = ref 0 in
  for _ = 1 to rounds do
    let json = Yojson.Safe.from_string text in
    printed := !printed + String.length (Yojson.Safe.to_string json)
  done;
  Printf.printf "%d\n%!" !printed
