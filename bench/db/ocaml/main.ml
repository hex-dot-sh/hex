(* Direct query benchmark for bench/db/run.sh. No HTTP. Each thread opens
   its own connection and keeps it: caqti's blocking backend is not safe to
   share across threads, and the eio pool stalled after the first query.
   Postgres is caqti-driver-pgx (pure OCaml, no SCRAM; the bench server
   uses trust). SQLite is caqti-driver-sqlite3 (libsqlite3). *)

let query =
  let open Caqti.Templater in
  static
    T.(int32 -->! t2 int32 int32)
    "SELECT id, randomnumber FROM world WHERE id = ?"

let next state = state * 48271 mod 2147483647

let fail err =
  prerr_endline (Caqti.Error.show err);
  exit 1

let one (module Db : Caqti_blocking.CONNECTION) state =
  let state = next state in
  let id = Int32.of_int (1 + state mod 10000) in
  match Db.find query id with Ok _ -> state | Error err -> fail err

let worker uri per seconds seed =
  let (module Db) =
    match Caqti_blocking.connect (Uri.of_string uri) with
    | Ok conn -> conn
    | Error err -> fail err
  in
  let rec warmup left state =
    if left = 0 then state else warmup (left - 1) (one (module Db) state)
  in
  let state = warmup (20 * per) seed in
  let deadline = Unix.gettimeofday () +. float seconds in
  let rec loop state n =
    if Unix.gettimeofday () >= deadline then n
    else
      let rec batch left state =
        if left = 0 then state else batch (left - 1) (one (module Db) state)
      in
      loop (batch per state) (n + per)
  in
  let n = loop state 0 in
  Db.disconnect ();
  n

let () =
  let engine, test, seconds, workers =
    try
      (Sys.argv.(1), Sys.argv.(2), int_of_string Sys.argv.(3), int_of_string Sys.argv.(4))
    with _ ->
      prerr_endline
        "usage: main <postgres|sqlite> <single|queries20> <seconds> <workers>";
      exit 2
  in
  if seconds < 1 || workers < 1 then (
    prerr_endline "seconds and workers must be positive";
    exit 2);
  let per = if test = "queries20" then 20 else 1 in
  let uri =
    match engine with
    | "postgres" ->
        let url =
          match Sys.getenv_opt "DATABASE_URL" with
          | Some url -> url
          | None ->
              prerr_endline "DATABASE_URL is not set";
              exit 1
        in
        let rest scheme =
          String.sub url (String.length scheme)
            (String.length url - String.length scheme)
        in
        if String.starts_with ~prefix:"postgres://" url then "pgx://" ^ rest "postgres://"
        else if String.starts_with ~prefix:"postgresql://" url then
          "pgx://" ^ rest "postgresql://"
        else (
          prerr_endline "DATABASE_URL must start with postgres://";
          exit 1)
    | "sqlite" ->
        let path =
          match Sys.getenv_opt "SQLITE_PATH" with
          | Some path -> path
          | None ->
              prerr_endline "SQLITE_PATH is not set";
              exit 1
        in
        "sqlite3://" ^ path ^ "?busy_timeout=5000"
    | _ ->
        prerr_endline ("unknown engine " ^ engine);
        exit 2
  in
  let total = Atomic.make 0 in
  let threads =
    List.init workers (fun w ->
        Thread.create
          (fun seed ->
            let n = worker uri per seconds seed in
            ignore (Atomic.fetch_and_add total n))
          ((w + 1) * 997 + 1))
  in
  List.iter Thread.join threads;
  Printf.printf "%d\n%!" (Atomic.get total)
