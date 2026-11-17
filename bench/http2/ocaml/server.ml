(* HTTP/2 over TLS, as bench/http2/hex. h2-lwt-unix is OCaml's usual HTTP/2
   server. ALPN offers h2 then http/1.1, the same order as Hex. A connection
   that negotiates anything else is closed. The JSON body is encoded on
   every request and carries Content-Length. *)

open Lwt.Infix

let hello = "Hello, World!"
let json = {|{"message":"Hello, World!"}|}

let request_handler _addr reqd =
  let request = H2.Reqd.request reqd in
  let status, ctype, body =
    match request.H2.Request.target with
    | "/plaintext" -> (`OK, "text/plain; charset=utf-8", hello)
    | "/json" -> (`OK, "application/json", json)
    | _ -> (`Not_found, "text/plain; charset=utf-8", "")
  in
  let headers =
    H2.Headers.of_list
      [
        ("content-type", ctype);
        ("content-length", string_of_int (String.length body));
      ]
  in
  H2.Reqd.respond_with_string reqd (H2.Response.create ~headers status) body

let error_handler _addr ?request:_ _error start_response =
  let response_body = start_response H2.Headers.empty in
  H2.Body.Writer.close response_body

let () =
  Sys.(set_signal sigpipe Signal_ignore);
  let port = try int_of_string Sys.argv.(1) with _ -> 8443 in
  let cert = try Sys.argv.(2) with _ -> "cert.pem" in
  let key = try Sys.argv.(3) with _ -> "key.pem" in
  let listen = Unix.(ADDR_INET (inet_addr_any, port)) in
  Lwt_main.run
    ( X509_lwt.private_of_pems ~cert ~priv_key:key >>= fun certificate ->
      let config =
        Tls.Config.server
          ~version:(`TLS_1_3, `TLS_1_3)
          ~alpn_protocols:[ "h2"; "http/1.1" ]
          ~certificates:(`Single certificate) ()
        |> Result.get_ok
      in
      let handler client_addr fd =
        Tls_lwt.Unix.server_of_fd config fd >>= fun tls ->
        match Tls_lwt.Unix.epoch tls with
        | Ok { alpn_protocol = Some "h2"; _ } ->
            H2_lwt_unix.Server.TLS.create_connection_handler ~request_handler
              ~error_handler client_addr tls
        | _ -> Lwt.return_unit
      in
      Lwt_io.establish_server_with_client_socket listen handler >>= fun _server ->
      fst (Lwt.wait ()) )
