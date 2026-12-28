# Security

This guide shows what the library gives a program that faces the internet: escaping that is on by default, passwords and secrets with `Crypto`, cookies that cannot be forged, a guard against forged requests, and TLS. Each example on this page runs.

A library does not make a program safe. It makes the safe way the short way.

## Text that stays text

Three things turn a visitor's text into code, and each is closed where the text is written.

```hex
open Html

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let name = "<script>alert(1)</script>"
  Console.log(Html.toString(p([], [text(name)])))
  Console.log(Html.toString(a([href("javascript:alert(1)")], [text("my site")])))

  let found = Sqlite.connect("sqlite::memory:")->Result.flatMap(db => {
    try db->Sql.executeMultiple("create table users (name text)")
    let _ = try db->Sql.execute("insert into users values (?)", [Sql.Text("Ada")])
    let cheat = "x' or '1'='1"
    db->Sql.execute("select name from users where name = ?", [Sql.Text(cheat)])
  })
  Console.log(found->Result.map(rs => Array.length(rs.rows)))
  Ok()
}
```

```text
<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>
<a href="about:invalid">my site</a>
Ok(0)
```

- **HTML:** `text` escapes. A page is a value of `Html`, not a string put together, so there is no place to forget it. `Html.raw` is the one way around it, for HTML you wrote yourself.
- **Links:** a `javascript:` address becomes `about:invalid`.
- **SQL:** a value goes to the database beside the statement, as `?`, never inside it. The cheat found no row. `Query` does the same.

`Process.run` takes its arguments as an array, and no shell reads them.

## Passwords

Keep a salt and a slow hash, never the password. `Crypto.pbkdf2Sha256` is the slow hash. `Crypto.equal` compares in the same time wherever the two differ, so the time it takes says nothing about the secret.

```hex
type stored = {salt: bytes, hash: bytes}

let rounds = 100000

let hash = (password: string, salt: bytes): bytes =>
  Crypto.pbkdf2Sha256(Bytes.fromString(password), salt, ~iterations=rounds, ~length=32)

let store = (password: string): stored => {
  let salt = Crypto.randomBytes(16)
  {salt, hash: hash(password, salt)}
}

let check = (password: string, kept: stored): bool =>
  Crypto.equal(hash(password, kept.salt), kept.hash)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let kept = store("correct horse")
  Console.log(check("correct horse", kept))
  Console.log(check("battery staple", kept))
  Console.log(store("correct horse").hash == kept.hash)
  Ok()
}
```

```text
true
false
false
```

The last line is `false`: the same password stored twice gives two hashes, because each has its own salt.

The example uses 100,000 rounds so that it runs quickly on this page. A server uses more: the advice of OWASP for this hash is 600,000. More rounds make each guess of an attacker slower, and each sign-in too.

Random values come from `Crypto`: `Crypto.randomBytes`, `Crypto.randomInt` and `Crypto.uuid`. They come from the system and are fit for secrets. There is no `Math.random`.

## A cookie that cannot be forged

A session is a cookie that says who the visitor is. `Http.Cookie.setSigned` signs it with a key, and `Http.Cookie.getSigned` gives its value only when the signature is right and the cookie has not expired.

```hex
let secret = Bytes.fromString("0123456789abcdef0123456789abcdef")

let app = (k: Http.Cookie.key) =>
  Http.router()
  ->Http.post("/login", _ => {
    let res = Http.text("welcome")
    Ok(res->Http.Cookie.setSigned(k, "user", "ada", ~maxAge=Duration.seconds(3600)))
  })
  ->Http.get("/me", req =>
    switch req->Http.Cookie.getSigned(k, "user") {
    | Some(user) => Ok(Http.text(`you are ${user}`))
    | None => Ok(Http.text("sign in first", ~status=401))
    })

let ask = (site: Http.router<string>, cookie: string): string => {
  let res = Http.test(site, Http.Request.get("/me", ~headers=[("cookie", cookie)]))
  `${res.status} ${Http.Response.text(res)}`
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let k = try Http.Cookie.key(secret)->Result.mapError(Http.Cookie.message)
  let site = app(k)
  let login = Http.test(site, Http.Request.post("/login"))
  let header = Http.Headers.get(login.headers, "set-cookie")->Option.getOr("")
  let cookie = String.split(header, ";")[0]->Option.getOr("")
  Console.log(header->String.replace(cookie, ""))
  Console.log(ask(site, cookie))
  Console.log(ask(site, cookie->String.replace("ada", "root")))
  Console.log(ask(site, "user=root"))
  Ok()
}
```

```text
; Max-Age=3600; Path=/; HttpOnly; SameSite=Lax
200 you are ada
401 sign in first
401 sign in first
```

The cookie is `HttpOnly`, so a script on the page cannot read it, and `SameSite=Lax`. Changing `ada` to `root` breaks the signature, and the server treats the visitor as a stranger.

A real server reads its key with `Http.Cookie.keyFromEnv()`, from the variable `HEX_COOKIE_KEY`. A key is 32 bytes or more. To change it, put the new key first and the old one after a comma: cookies signed with the old key still open until they expire.

## Signing in

The two parts above make a sign-in: check the password, then set the signed cookie. Signing out deletes the cookie.

```hex
type account = {name: string, salt: bytes, hash: bytes}

let hash = (password: string, salt: bytes): bytes =>
  Crypto.pbkdf2Sha256(Bytes.fromString(password), salt, ~iterations=100000, ~length=32)

let account = (name: string, password: string): account => {
  let salt = Crypto.randomBytes(16)
  {name, salt, hash: hash(password, salt)}
}

@deriving(Http.Route)
type route =
  | @Http.Route.post("/login") Login
  | @Http.Route.post("/logout") Logout
  | @Http.Route.get("/me") Me

type failure = Form(Http.httpError) | Refused

let refuse = (e: failure): Http.response =>
  switch e {
  | Form(e) => Http.text(`${e}`, ~status=Http.errorStatus(e))
  | Refused => Http.text("wrong name or password", ~status=401)
  }

let goTo = (path: string): Http.response => {
  ...Http.text("", ~status=303),
  headers: Http.Headers.fromArray([("location", path)]),
}

let login = (accounts: array<account>, k: Http.Cookie.key, req: Http.request) => {
  let form = try req->Http.Request.formData->Result.mapError(e => Form(e))
  let name = form->Form.get("name")->Option.getOr("")
  let password = form->Form.get("password")->Option.getOr("")
  let found = try accounts->Array.find(a => a.name == name)->Option.okOr(Refused)
  if !Crypto.equal(hash(password, found.salt), found.hash) {
    return Error(Refused)
  }
  Ok(goTo("/me")->Http.Cookie.setSigned(k, "user", found.name, ~maxAge=Duration.seconds(8 * 3600)))
}

let app = (accounts: array<account>, k: Http.Cookie.key) => {
  let handle = (req: Http.request, r: route): result<Http.response, failure> =>
    switch r {
    | Login => login(accounts, k, req)
    | Logout => Ok(goTo("/")->Http.Cookie.delete("user"))
    | Me =>
      switch req->Http.Cookie.getSigned(k, "user") {
      | Some(user) => Ok(Http.text(`you are ${user}`))
      | None => Ok(Http.text("sign in first", ~status=401))
      }
    }
  Http.router(~onError=refuse)->Http.routes(handle)
}

let cookieOf = (res: Http.response): string => {
  let header = Http.Headers.get(res.headers, "set-cookie")->Option.getOr("")
  String.split(header, ";")[0]->Option.getOr("")
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let secret = Bytes.fromString("0123456789abcdef0123456789abcdef")
  let k = try Http.Cookie.key(secret)->Result.mapError(Http.Cookie.message)
  let site = app([account("ada", "correct horse")], k)
  let signIn = (name: string, password: string) => {
    let form = Form.fromEntries([("name", name), ("password", password)])
    Http.test(site, Http.Request.post("/login", ~form))
  }

  let wrong = signIn("ada", "battery staple")
  Console.log(`${wrong.status} ${Http.Response.text(wrong)}`)
  let nobody = signIn("bob", "correct horse")
  Console.log(`${nobody.status} ${Http.Response.text(nobody)}`)

  let good = signIn("ada", "correct horse")
  Console.log(`${good.status} ${Http.Headers.get(good.headers, "location")}`)
  let me = Http.test(site, Http.Request.get("/me", ~headers=[("cookie", cookieOf(good))]))
  Console.log(`${me.status} ${Http.Response.text(me)}`)

  let out = Http.test(site, Http.Request.post("/logout"))
  Console.log(Http.Headers.get(out.headers, "set-cookie"))
  Ok()
}
```

```text
401 wrong name or password
401 wrong name or password
303 Some("/me")
200 you are ada
Some("user=; Max-Age=0; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT; HttpOnly; SameSite=Lax")
```

- A wrong password and a name that is not there get the same answer, so the answer does not say which names exist. The time still can: this example does not hash for a name it does not know, so that answer comes sooner.
- A good sign-in answers with a redirect, status 303, and the cookie. The browser sends the cookie with each request after it, and `getSigned` says who it is.
- `Http.Cookie.delete` sends a cookie that is empty and already expired, so the browser drops it.
- The accounts are an array here. A real app keeps `name`, `salt` and `hash` in a table.

Signing in and out are `POST`s that change who the visitor is. Put them behind the token of the next section.

## Forged requests

A page on another site can make a visitor's browser send a `POST` to yours, with the visitor's cookies. `Http.Middleware.csrf` refuses it: a `POST` must carry a token that only your own pages were given.

```hex
let secret = Bytes.fromString("0123456789abcdef0123456789abcdef")

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let k = try Http.Cookie.key(secret)->Result.mapError(Http.Cookie.message)
  let app =
    Http.router()
    ->Http.use(Http.Middleware.csrf(k))
    ->Http.get("/form", req => Ok(Http.text(Http.Request.csrfToken(req))))
    ->Http.post("/save", _ => Ok(Http.text("saved")))

  let page = Http.test(app, Http.Request.get("/form"))
  let header = Http.Headers.get(page.headers, "set-cookie")->Option.getOr("")
  let cookie = String.split(header, ";")[0]->Option.getOr("")
  let token = Http.Response.text(page)

  let send = (fields: array<(string, string)>): int => {
    let form = Form.fromEntries(fields)
    let req = Http.Request.post("/save", ~form=form, ~headers=[("cookie", cookie)])
    let (res, _) = Log.collect(() => Http.test(app, req))
    res.status
  }
  Console.log(send([("_csrf", token), ("title", "Milk")]))
  Console.log(send([("title", "Milk")]))
  Console.log(send([("_csrf", "guess"), ("title", "Milk")]))
  Ok()
}
```

```text
200
403
403
```

A form carries the token in a hidden field named `_csrf`, with the value of `Http.Request.csrfToken(req)`. htmx sends it in the header `x-csrf-token`.

`Http.Middleware.rateLimit` limits how often one visitor may ask, which slows down the guessing of passwords.

## Secrets at rest, and signatures

`Crypto.seal` encrypts bytes with a key, and `Crypto.unseal` gives them back only if nothing was changed. `Crypto.sign` and `Crypto.verify` are for a message that anyone may read, and no one may change: only the private key signs, and the public key checks.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let key = Crypto.generateKey()
  let sealed = Crypto.seal(key, Bytes.fromString("card 4242"))
  Console.log(Crypto.unseal(key, sealed) == Ok(Bytes.fromString("card 4242")))
  Console.log(Crypto.unseal(Crypto.generateKey(), sealed)->Result.isError)

  let pair = Crypto.ed25519KeyPair()
  let message = Bytes.fromString("pay Ada 10")
  let signature = Crypto.sign(pair.privateKey, message)
  Console.log(Crypto.verify(pair.publicKey, message, signature))
  Console.log(Crypto.verify(pair.publicKey, Bytes.fromString("pay Ada 1000"), signature))
  Ok()
}
```

```text
true
true
true
false
```

The algorithms here are AES-256-GCM and Ed25519. `Crypto.P256` and `Crypto.Rsa` are for talking to others that ask for them, such as passkeys and sign-in providers.

## Signed tokens

`Jwt.sign` makes a JSON Web Token, and `Jwt.verify` checks one: the signature, who made it, who it is for, and whether it has expired. The key decides the algorithm, so a token cannot pick a weaker one.

```hex
@deriving(Json)
type session = {sub: string}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let pair = Crypto.P256.keyPair()
  let token = Jwt.sign(
    {sub: "user_1"},
    ~key=Jwt.SignEs256(pair.privateKey),
    ~kid="2026-12",
    ~issuer="https://example.com",
    ~audience="api",
    ~expiresAt=Date.fromTime(Date.now() + 900000),
  )

  let keys = Jwt.keySet([("2026-12", Jwt.VerifyEs256(pair.publicKey))])
  let read = (audience: string): result<session, Jwt.jwtError> =>
    Jwt.verify(token, ~keys, ~issuer="https://example.com", ~audience)
  Console.log(read("api")->Result.map(s => s.sub))
  Console.log(read("web")->Result.map(s => s.sub))
  Ok()
}
```

```text
Ok("user_1")
Error(the token is for another audience)
```

`Jwt.parseKeySet` reads the public keys a sign-in provider publishes, and `Jwt.keySetToJson` writes yours.

## TLS

`Http.fetch` checks the certificate of the server it calls against the authorities of the system. Nothing turns that off.

A server takes a certificate with `~tls`. Run builds this one and does not start it, because it needs a certificate.

```hex ignore
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let context = try Tls.fromFiles("cert.pem", "key.pem")
  try Http.serve(app, ~port=443, ~tls=context)
  Ok()
}
```

Many servers run behind a proxy that holds the certificate. Then the program serves plain HTTP on a local port, and the proxy does this part.

## What is left to you

- Who may do what. The library knows who a visitor is, from the cookie. Whether that visitor may delete this note is a check in your handler.
- What a value may be. `Validate` checks a form or a JSON body: the [web guide](/guides/web).
- Errors. A handler's error becomes a plain 500 and a line in the log. Do not put the text of such an error in a page: it can name a table or a file. An error about what the visitor sent, such as a form that is not valid, is for the visitor to read.
- Secrets. Read them with `Env.load`, and keep them out of the code and out of the log.
