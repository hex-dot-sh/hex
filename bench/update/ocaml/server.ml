(* One request reads a JSON record, updates it, and sends it back, as
   bench/update/hex (T194). The record update copies the block, which is
   OCaml's form of `{...item, count, name}`. cohttp-eio is the same server
   as bench/http/ocaml. Every answer has a Content-Length, which bench/load
   needs. *)

type item = {
  id : int;
  name : string;
  count : int;
  note : string;
  tags : string list;
}

let string_field fields name =
  match List.assoc name fields with
  | `String s -> s
  | _ -> failwith ("field " ^ name)

let int_field fields name =
  match List.assoc name fields with
  | `Int n -> n
  | _ -> failwith ("field " ^ name)

let of_json = function
  | `Assoc fields ->
      let tags =
        match List.assoc "tags" fields with
        | `List xs ->
            List.map (function `String s -> s | _ -> failwith "tag") xs
        | _ -> failwith "tags"
      in
      {
        id = int_field fields "id";
        name = string_field fields "name";
        count = int_field fields "count";
        note = string_field fields "note";
        tags;
      }
  | _ -> failwith "object"

let to_json item =
  `Assoc
    [
      ("id", `Int item.id);
      ("name", `String item.name);
      ("count", `Int item.count);
      ("note", `String item.note);
      ("tags", `List (List.map (fun s -> `String s) item.tags));
    ]

let updated item = { item with count = item.count + 1; name = item.name ^ "!" }

let json_headers = Http.Header.of_list [ ("content-type", "application/json") ]

let handler _socket request body =
  match (Http.Request.meth request, Http.Request.resource request) with
  | `POST, "/update" ->
      let raw = Eio.Flow.read_all body in
      let out = updated (of_json (Yojson.Safe.from_string raw)) |> to_json in
      let body = Yojson.Safe.to_string out in
      Cohttp_eio.Server.respond_string ~status:`OK ~headers:json_headers ~body
        ()
  | _ -> Cohttp_eio.Server.respond_string ~status:`Not_found ~body:"" ()

let () =
  let port = try int_of_string Sys.argv.(1) with _ -> 8080 in
  Eio_main.run @@ fun env ->
  Eio.Switch.run @@ fun sw ->
  let socket =
    Eio.Net.listen env#net ~sw ~backlog:128 ~reuse_addr:true
      (`Tcp (Eio.Net.Ipaddr.V4.loopback, port))
  in
  let server = Cohttp_eio.Server.make ~callback:handler () in
  Cohttp_eio.Server.run socket server ~on_error:(fun exn ->
      prerr_endline (Printexc.to_string exn))
