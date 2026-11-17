(* TechEmpower-style plaintext and JSON in OCaml, as bench/http/hex and bench/http/go.
   The JSON is encoded on every request. cohttp-eio is the usual direct-style
   HTTP/1.1 server. DOMAINS=n runs the main domain plus n - 1 extra domains
   (one domain when unset). Every answer has a Content-Length, which
   bench/load needs. *)

let hello = "Hello, World!"

let text_headers =
  Http.Header.of_list [ ("content-type", "text/plain; charset=utf-8") ]

let json_headers = Http.Header.of_list [ ("content-type", "application/json") ]

let handler _socket request _body =
  match Http.Request.resource request with
  | "/plaintext" ->
      Cohttp_eio.Server.respond_string ~status:`OK ~headers:text_headers
        ~body:hello ()
  | "/json" ->
      let body =
        Yojson.Safe.to_string (`Assoc [ ("message", `String hello) ])
      in
      Cohttp_eio.Server.respond_string ~status:`OK ~headers:json_headers ~body
        ()
  | _ -> Cohttp_eio.Server.respond_string ~status:`Not_found ~body:"" ()

let () =
  let port = try int_of_string Sys.argv.(1) with _ -> 8080 in
  let domains =
    match Sys.getenv_opt "DOMAINS" with
    | Some n -> int_of_string n
    | None -> 1
  in
  Eio_main.run @@ fun env ->
  Eio.Switch.run @@ fun sw ->
  let socket =
    Eio.Net.listen env#net ~sw ~backlog:128 ~reuse_addr:true
      (`Tcp (Eio.Net.Ipaddr.V4.loopback, port))
  in
  let server = Cohttp_eio.Server.make ~callback:handler () in
  let additional_domains =
    if domains > 1 then Some (env#domain_mgr, domains - 1) else None
  in
  Cohttp_eio.Server.run socket server ?additional_domains
    ~on_error:(fun exn -> prerr_endline (Printexc.to_string exn))
