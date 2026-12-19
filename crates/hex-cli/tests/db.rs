//! `hex db` (T183): migrations written from the schemas of a package, and
//! run on SQLite, on Turso (T247), and on PostgreSQL when `HEX_TEST_POSTGRES` is the URL of
//! a fresh server, as `scripts/postgres.sh` sets it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Once;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("hex-db-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn runtime() {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let status = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "hex-runtime"])
            .status()
            .expect("cargo runs");
        assert!(status.success(), "building the runtime failed");
    });
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (file, text) in files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn package(dir: &Path, name: &str, files: &[(&str, &str)]) {
    let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n");
    write(dir, &[("hex.toml", &manifest)]);
    write(dir, files);
}

/// `hex db <args>` in `dir`, without `DATABASE_URL`.
fn db(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("db")
        .args(args)
        .current_dir(dir)
        .env_remove("DATABASE_URL")
        .output()
        .expect("hex runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// `hex db <args>` that works; gives its output.
fn ok(dir: &Path, args: &[&str]) -> String {
    let out = db(dir, args);
    assert!(
        out.status.success(),
        "hex db {}:\n{}{}",
        args.join(" "),
        stdout(&out),
        stderr(&out)
    );
    stdout(&out)
}

/// Builds the package in `dir` and runs it with `url` in `TEST_DB`.
fn run_app(dir: &Path, name: &str, url: &str) -> String {
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", stderr(&built));
    let ran = Command::new(dir.join(name))
        .env("TEST_DB", url)
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}{}", stdout(&ran), stderr(&ran));
    stdout(&ran)
}

/// The files of `migrations/<schema>/`.
fn files(dir: &Path, schema: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join("migrations").join(schema))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Appends `sql` to the migration `file` of `schema`, as a person fills a
/// table by hand.
fn append(dir: &Path, schema: &str, file: &str, sql: &str) {
    let path = dir.join("migrations").join(schema).join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(path, format!("{text}{sql}")).unwrap();
}

/// The tables of the first version: two that reference each other (D186),
/// an index, and a unique key over two columns (D187).
const V1: &str = r#"@deriving(Query.Table)
@name("PREFIXusers")
@unique(["tenant", "name"])
pub type user = {
  @primary @autoIncrement id: int,
  tenant: int,
  name: string,
  @references(team) @onDelete(SetNull) @index teamId?: int,
}

@deriving(Query.Table)
@name("PREFIXteams")
pub type team = {
  @primary @autoIncrement id: int,
  @references(user) @index ownerId: int,
  title: string,
}

pub let schema = DB.schema("main", [PREFIXusers, PREFIXteams])
"#;

/// The second: `name` renamed and limited (which SQLite rebuilds the table
/// for), `score` added with an index, `title` dropped.
const V2: &str = r#"@deriving(Query.Table)
@name("PREFIXusers")
@unique(["tenant", "fullName"])
pub type user = {
  @primary @autoIncrement id: int,
  tenant: int,
  @maxLength(40) fullName: string,
  @references(team) @onDelete(SetNull) @index teamId?: int,
  @default(0) @index score: int,
}

@deriving(Query.Table)
@name("PREFIXteams")
pub type team = {
  @primary @autoIncrement id: int,
  @references(user) @index ownerId: int,
}

pub let schema = DB.schema("main", [PREFIXusers, PREFIXteams])
"#;

/// The third: the cycle is gone, both tables with it.
const V3: &str = r#"@deriving(Query.Table)
@name("PREFIXnotes")
type note = {@primary @autoIncrement id: int, text: string}

pub let schema = DB.schema("main", [PREFIXnotes])
"#;

const APP: &str = r#"pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {
  let db = DB.connect(Env.get("TEST_DB")->Option.getOr(""))?
  for u in db->Query.all(Tables.PREFIXusers->Query.sortBy(u => u.id, Query.Asc))? {
    Console.log(`${u.id} ${u.fullName} ${u.teamId} ${u.score}`)
  }
  for t in db->Query.all(Tables.PREFIXteams)? {
    Console.log(`team ${t.id} of ${t.ownerId}`)
  }
  Sql.close(db)
  Ok()
}
"#;

fn version(text: &str, driver: &str, prefix: &str) -> String {
    text.replace("DB.", &format!("{driver}."))
        .replace("PREFIX", prefix)
}

/// The three versions in `dir` on the database at `url`: written, run
/// twice, changed with a rename and a loss, and read by the program.
fn three_versions(dir: &Path, driver: &str, prefix: &str, url: &str) {
    let tables = |v: &str| version(v, driver, prefix);
    let app = version(APP, driver, prefix);
    package(dir, "app", &[("src/tables.hex", &tables(V1))]);
    let wrote = ok(dir, &["generate"]);
    assert_eq!(wrote, "wrote migrations/main/0001_init.sql\n");
    assert_eq!(files(dir, "main"), ["0001_init.sql", "snapshot.json"]);
    assert_eq!(ok(dir, &["generate"]), "migrations/main: no changes\n");
    // Rows filled by hand in the first migration: a cycle with rows.
    append(
        dir,
        "main",
        "0001_init.sql",
        &format!(
            "insert into \"{prefix}users\" (\"tenant\", \"name\") values (1, 'ana'), (1, 'bo');\n\
             insert into \"{prefix}teams\" (\"owner_id\", \"title\") values (1, 'core');\n\
             update \"{prefix}users\" set \"team_id\" = 1 where \"id\" = 1;\n"
        ),
    );
    assert_eq!(
        ok(dir, &["migrate", "--url", url]),
        "applied migrations/main/0001_init.sql\n"
    );
    assert_eq!(
        ok(dir, &["migrate", "main", "--url", url]),
        "migrations/main: up to date\n"
    );

    // The second version: `--check` fails until a migration says so, and
    // without a terminal a rename or a loss is never assumed.
    write(
        dir,
        &[("src/tables.hex", &tables(V2)), ("src/main.hex", &app)],
    );
    let check = db(dir, &["generate", "--check"]);
    assert!(!check.status.success());
    assert!(
        stderr(&check).contains("the schema `main` changed, and no migration says so"),
        "{}",
        stderr(&check)
    );
    let refused = db(dir, &["generate"]);
    assert!(!refused.status.success());
    let message = stderr(&refused);
    assert!(
        message.contains(&format!(
            "accept it with `--allow-loss {prefix}users.name --allow-loss {prefix}teams.title`"
        )),
        "{message}"
    );
    assert!(message.contains("--rename old=new"), "{message}");
    assert_eq!(files(dir, "main"), ["0001_init.sql", "snapshot.json"]);
    let rename = format!("{prefix}users.name={prefix}users.full_name");
    let loss = format!("{prefix}teams.title");
    // Postgres narrows `text` to `varchar(40)`, which may refuse values;
    // SQLite keeps `text` with a check.
    let narrowed = format!("{prefix}users.full_name");
    let wrote = ok(
        dir,
        &[
            "generate",
            "--rename",
            &rename,
            "--allow-loss",
            &loss,
            "--allow-loss",
            &narrowed,
        ],
    );
    assert!(wrote.starts_with("wrote migrations/main/0002_"), "{wrote}");
    ok(dir, &["generate", "--check"]);
    let applied = ok(dir, &["migrate", "--url", url]);
    assert!(
        applied.starts_with("applied migrations/main/0002_"),
        "{applied}"
    );
    assert_eq!(
        run_app(dir, "app", url),
        "1 ana Some(1) 0\n2 bo None 0\nteam 1 of 1\n"
    );

    // The third: both tables of the cycle dropped.
    std::fs::remove_file(dir.join("src/main.hex")).unwrap();
    write(dir, &[("src/tables.hex", &tables(V3))]);
    let users = format!("{prefix}users");
    let teams = format!("{prefix}teams");
    let wrote = ok(
        dir,
        &["generate", "--allow-loss", &users, "--allow-loss", &teams],
    );
    assert!(wrote.starts_with("wrote migrations/main/0003_"), "{wrote}");
    let applied = ok(dir, &["migrate", "--url", url]);
    assert!(
        applied.starts_with("applied migrations/main/0003_"),
        "{applied}"
    );
    assert_eq!(
        ok(dir, &["migrate", "--url", url]),
        "migrations/main: up to date\n"
    );
}

#[test]
fn migrations_run_on_sqlite() {
    runtime();
    let dir = TempDir::new("sqlite");
    let url = format!("sqlite:{}", dir.path().join("dev.db").display());
    three_versions(dir.path(), "Sqlite", "", &url);
    // `push` makes another database match without files, from what it
    // pushed last; `migrate` refuses that database.
    let pushed = format!("sqlite:{}", dir.path().join("pushed.db").display());
    assert_eq!(
        ok(dir.path(), &["push", "--url", &pushed]),
        "pushed `main`\n"
    );
    assert_eq!(
        ok(dir.path(), &["push", "--url", &pushed]),
        "`main` is up to date\n"
    );
    let refused = db(dir.path(), &["migrate", "--url", &pushed]);
    assert!(stderr(&refused).contains("made by `hex db push`"));
}

/// Byte 18 of a database file's header: 255 in Turso's MVCC mode, 2 in
/// WAL mode.
fn mode_byte(path: &Path) -> u8 {
    std::fs::read(path).unwrap()[18]
}

#[test]
fn migrations_run_on_turso() {
    // T247 (D198 P7, D201): `Turso.schema` has SQLite's SQL and URLs, and
    // its snapshot names SQLite's dialect. `hex db` opens a file in the
    // mode it has: a new one in MVCC mode, as `Turso.connect` does, and
    // one in WAL mode (of a program with `~mvcc=false`) stays so.
    runtime();
    let dir = TempDir::new("turso");
    let file = dir.path().join("dev.db");
    let url = format!("sqlite:{}", file.display());
    three_versions(dir.path(), "Turso", "", &url);
    assert_eq!(mode_byte(&file), 255);
    let snapshot =
        std::fs::read_to_string(dir.path().join("migrations/main/snapshot.json")).unwrap();
    assert!(snapshot.contains("\"dialect\": \"sqlite\""), "{snapshot}");
    // A file in WAL mode, made by a program.
    let wal = dir.path().join("wal.db");
    let wal_url = format!("file:{}", wal.display());
    let open = "pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {\n  \
                let db = Turso.connect(Env.get(\"TEST_DB\")->Option.getOr(\"\"), ~mvcc=false)?\n  \
                Sql.executeMultiple(db, \"create table first (id integer)\")?\n  \
                Sql.close(db)\n  Ok()\n}\n";
    write(dir.path(), &[("src/main.hex", open)]);
    run_app(dir.path(), "app", &wal_url);
    assert_eq!(mode_byte(&wal), 2);
    let applied = ok(dir.path(), &["migrate", "--url", &wal_url]);
    assert!(applied.contains("0003_"), "{applied}");
    assert_eq!(mode_byte(&wal), 2);
    // The URL of another dialect names Turso.
    let refused = db(
        dir.path(),
        &["migrate", "--url", "postgres://localhost/app"],
    );
    assert!(
        stderr(&refused).contains(
            "the schema `main` is for Turso, and the URL (`postgres:...`) is a Postgres one; \
             give the URL of a Turso database, as `sqlite:app.db` or `file:app.db`"
        ),
        "{}",
        stderr(&refused)
    );
}

#[test]
fn a_program_migrates_turso_databases() {
    // T228 on Turso (T247): six tasks that migrate one database at once
    // run each migration once, as `beginMigration` is `BEGIN IMMEDIATE` in
    // MVCC mode too; a second program is refused the file (D202).
    runtime();
    let dir = TempDir::new("clients-turso");
    let base = dir.path().join("data");
    std::fs::create_dir_all(&base).unwrap();
    let url = |name: &str| format!("sqlite:{}", base.join(format!("{name}.db")).display());
    clients(
        dir.path(),
        "Turso",
        "",
        &base.display().to_string(),
        "memory",
        &url,
    );
}

/// A writer and a replica of one Turso database in one program (T433,
/// D334 (j)): the replica's `Query.migrate` waits for the writer's.
const REPLICATED: &str = r#"// The first port from 7391 at which the writer listens.
let writerAt = (url: string): result<(Turso.t, int), Sql.sqlError> => {
  for port in 7391 to 7490 {
    let role = Turso.Writer({listen: `127.0.0.1:${port}`, token: "secret"})
    switch Turso.connect(url, ~replication=role) {
    | Ok(db) => return Ok((db, port))
    | Error(e) if `${e}`->String.includes("in use") => ()
    | Error(e) => return Error(e)
    }
  }
  Error(Sql.Connection("no port free from 7391 to 7490"))
}

let titles = (db: Turso.t): result<array<string>, Sql.sqlError> => {
  let all = Tenant.projects->Query.sortBy(p => p.id, Query.Asc)
  Ok(db->Query.all(all)?->Array.map(p => p.title))
}

pub let main = (args: array<string>): result<unit, Sql.sqlError> => {
  let dir = args->Array.unsafeGet(0)
  let (writer, port) = writerAt(`file:${dir}/app.db`)?
  let role = Turso.Replica({writer: `127.0.0.1:${port}`, token: "secret"})
  let replica = Turso.connect(`file:${dir}/replica.db`, ~replication=role)?
  // The replica waits for the migration, which the writer runs.
  let (waited, ran) = Task.both(
    () => replica->Query.migrate(Tenant.schema),
    () => {
      Task.sleep(~ms=200)
      writer->Query.migrate(Tenant.schema)
    },
  )
  Console.log(`writer: ${ran->Result.isOk}, replica: ${waited->Result.isOk}`)
  let _ = writer->Query.run(Query.insert(Tenant.projects, {title: "ana"}))?
  // Read after write: the position the writer gives, through text as a
  // cookie carries it, is waited for on the replica (T434).
  let cookie = Turso.Position.toString(Turso.position(writer))
  let Some(at) = Turso.Position.fromString(cookie) else {
    return Error(Sql.Connection(`${cookie} is not a position`))
  }
  replica->Turso.waitFor(at)?
  Console.log(`replica reads: ${titles(replica)?->Array.join(", ")}`)
  let same = Turso.Position.toString(Turso.position(replica)) == cookie
  Console.log(`replica at the writer's position: ${same}`)
  switch (Turso.replication(writer), Turso.replication(replica)) {
  | (Some(w), Some(r)) => {
    let roles = `${w.role == Turso.Writing}, ${r.role == Turso.Following}`
    let connected = Array.length(w.replicas)
    Console.log(`roles: ${roles}, replicas: ${connected}, connected: ${r.connected}, ready: ${w.ready}, ${r.ready}`)
    Console.log(`writer named: ${r.writer == `127.0.0.1:${port}`}`)
  }
  | _ => Console.log("no replication")
  }
  let ahead = Turso.Position.fromString(`${cookie->String.split(".")->Array.at(0)->Option.getOr("")}.99.0`)
  switch ahead {
  | Some(p) =>
    Console.log(`ahead: ${replica->Turso.waitFor(p, ~timeout=Duration.milliseconds(50))->Result.isError}`)
  | None => Console.log("ahead: no position")
  }
  switch replica->Query.run(Query.insert(Tenant.projects, {title: "bo"})) {
  | Ok(_) => Console.log("replica wrote")
  | Error(Sql.Database({code, message})) => {
    let named = message->String.includes(`127.0.0.1:${port}`)
    Console.log(`replica refused: ${code}, names the writer: ${named}`)
  }
  | Error(e) => Console.log(`replica: ${Sql.message(e)}`)
  }
  let mvcc = Turso.connect(`file:${dir}/wal.db`, ~mvcc=false, ~replication=role)
  Console.log(mvcc->Result.isOk)
  Sql.close(replica)
  Sql.close(writer)
  Ok()
}
"#;

#[test]
fn a_replica_waits_for_the_writers_migrations() {
    runtime();
    let dir = TempDir::new("replicated");
    package(
        dir.path(),
        "saas",
        &[
            ("src/tenant.hex", &version(CLIENT_V1, "Turso", "")),
            ("src/main.hex", REPLICATED),
        ],
    );
    ok(dir.path(), &["generate"]);
    append(
        dir.path(),
        "tenant",
        "0001_init.sql",
        "insert into \"projects\" (\"title\") values ('template');\n",
    );
    build(dir.path());
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    assert_eq!(
        saas(dir.path(), &[&data.display().to_string()]),
        "writer: true, replica: true\n\
         replica reads: template, ana\n\
         replica at the writer's position: true\n\
         roles: true, true, replicas: 1, connected: true, ready: true, true\n\
         writer named: true\n\
         ahead: true\n\
         replica refused: SQLITE_READONLY, names the writer: true\n\
         false\n"
    );
}

#[test]
fn urls_of_another_dialect_and_names() {
    // The URL's scheme is checked against the schema's dialect, and never
    // shown whole; a package with two schemas names one to migrate.
    let dir = TempDir::new("urls");
    package(
        dir.path(),
        "app",
        &[(
            "src/tables.hex",
            r#"@deriving(Query.Table)
@name("users")
pub type user = {@primary id: int}

pub let lite = Sqlite.schema("lite", [users])
pub let pg = Postgres.schema("pg", [users])
"#,
        )],
    );
    let errors: Vec<String> = [
        vec!["migrate", "lite", "--url", "postgres://app@db/app"],
        vec!["migrate", "pg", "--url", "sqlite:dev.db"],
        vec!["push", "pg", "--url", "mysql://app@db/app"],
        vec!["migrate", "--url", "sqlite:dev.db"],
        vec!["migrate", "lite"],
        vec!["migrate", "other", "--url", "sqlite:dev.db"],
        vec!["generate", "--url", "sqlite:dev.db"],
        vec!["generate", "lite", "--rename", "users"],
    ]
    .iter()
    .map(|args| {
        let out = db(dir.path(), args);
        assert!(!stderr(&out).contains("secret"), "{}", stderr(&out));
        format!(
            "$ hex db {} ({})\n{}",
            args.join(" "),
            out.status.code().unwrap_or(-1),
            stderr(&out)
        )
    })
    .collect();
    let errors = errors.join("\n");
    insta::assert_snapshot!(errors);
}

#[test]
fn schema_errors_stop_hex_db() {
    // The checker's errors for schemas (T183), as `hex db` prints them: a
    // schema that is not a module's `let`, a name used twice, and a cycle
    // of references without an optional field (D186).
    let dir = TempDir::new("errors");
    package(
        dir.path(),
        "app",
        &[
            (
                "src/a.hex",
                r#"@deriving(Query.Table)
@name("users")
pub type user = {@primary id: int, @references(team) teamId: int}

@deriving(Query.Table)
@name("teams")
pub type team = {@primary id: int, @references(user) ownerId: int}

pub let main = Postgres.schema("main", [users])
let make = () => Postgres.schema("made", [teams])
"#,
            ),
            (
                "src/b.hex",
                r#"pub let again = Postgres.schema("main", [A.teams])
"#,
            ),
        ],
    );
    let out = db(dir.path(), &["generate"]);
    assert_eq!(out.status.code(), Some(1));
    insta::assert_snapshot!(stderr(&out));
}

/// Two schemas of one package, for `--name` (T242).
const NAMED: &str = r#"@deriving(Query.Table)
@name("accounts")
type account = {@primary @autoIncrement id: int, name: string}

@deriving(Query.Table)
@name("projects")
type project = {@primary @autoIncrement id: int, title: string}

pub let control = Sqlite.schema("control", [accounts])
pub let tenant = Sqlite.schema("tenant", [projects])
"#;

#[test]
fn name_labels_the_migration_file() {
    // T242 (D189 (d)): `--name` is the label of the file, `0003_<label>`,
    // instead of the one made from the first change (`init`, `add_...`);
    // with two schemas changed in one run each file takes it, in its own
    // folder, numbered apart.
    let dir = TempDir::new("named");
    package(dir.path(), "named", &[("src/schemas.hex", NAMED)]);
    let mut seen = String::new();
    let step = |seen: &mut String, title: &str, out: String| {
        seen.push_str(&format!("$ hex db {title}\n{out}"));
        for schema in ["control", "tenant"] {
            if dir.path().join("migrations").join(schema).exists() {
                let names = files(dir.path(), schema);
                seen.push_str(&format!("  {schema}: {}\n", names.join(" ")));
            }
        }
    };
    // Without it, the label is made.
    let out = ok(dir.path(), &["generate", "control"]);
    step(&mut seen, "generate control", out);
    // With it, in each schema that has a migration to write.
    let out = ok(dir.path(), &["generate", "--name", "first_tenant"]);
    step(&mut seen, "generate --name first_tenant", out);
    let more = NAMED
        .replace("name: string}", "name: string, bio?: string}")
        .replace("title: string}", "title: string, done: bool}");
    write(dir.path(), &[("src/schemas.hex", &more)]);
    let out = ok(dir.path(), &["generate", "--name=add-extras_2"]);
    step(&mut seen, "generate --name=add-extras_2", out);
    let again = NAMED
        .replace("name: string}", "name: string, bio?: string, age?: int}")
        .replace("title: string}", "title: string, done: bool}");
    write(dir.path(), &[("src/schemas.hex", &again)]);
    let out = ok(dir.path(), &["generate", "control"]);
    step(&mut seen, "generate control", out);
    insta::assert_snapshot!(seen);
}

#[test]
fn a_label_that_is_not_one_is_an_error() {
    // The letters a label may have are those of a schema's name; and it
    // labels a file only `generate` writes.
    let dir = TempDir::new("badlabel");
    package(dir.path(), "named", &[("src/schemas.hex", NAMED)]);
    let errors: Vec<String> = [
        vec!["generate", "--name", "Add Bio"],
        vec!["generate", "control", "--name=add.bio"],
        vec!["generate", "--name="],
        vec!["generate", "--name"],
        vec!["generate", "--check", "--name", "add_bio"],
        vec!["migrate", "control", "--name", "add_bio"],
    ]
    .iter()
    .map(|args| {
        let out = db(dir.path(), args);
        format!(
            "$ hex db {} ({})\n{}",
            args.join(" "),
            out.status.code().unwrap_or(-1),
            stderr(&out)
        )
    })
    .collect();
    assert!(!dir.path().join("migrations").exists());
    insta::assert_snapshot!(errors.join("\n"));
}

/// Two Postgres schemas of one package: a folder each.
const TWO: &str = r#"@deriving(Query.Table)
@name("t183_accounts")
type account = {@primary @autoIncrement id: int, name: string}

@deriving(Query.Table)
@name("t183_projects")
type project = {@primary @autoIncrement id: int, @index title: string}

pub let control = Postgres.schema("control", [t183_accounts])
pub let tenant = Postgres.schema("tenant", [t183_projects])
"#;

#[test]
fn two_postgres_schemas_have_two_folders() {
    let dir = TempDir::new("two");
    package(dir.path(), "saas", &[("src/schemas.hex", TWO)]);
    let wrote = ok(dir.path(), &["generate"]);
    assert_eq!(
        wrote,
        "wrote migrations/control/0001_init.sql\nwrote migrations/tenant/0001_init.sql\n"
    );
    assert_eq!(
        files(dir.path(), "control"),
        ["0001_init.sql", "snapshot.json"]
    );
    assert_eq!(
        files(dir.path(), "tenant"),
        ["0001_init.sql", "snapshot.json"]
    );
    let tenant =
        std::fs::read_to_string(dir.path().join("migrations/tenant/0001_init.sql")).unwrap();
    assert!(
        tenant.contains("create index \"t183_projects_title_idx\""),
        "{tenant}"
    );
    assert!(!tenant.contains("t183_accounts"), "{tenant}");
    let snapshot =
        std::fs::read_to_string(dir.path().join("migrations/control/snapshot.json")).unwrap();
    insta::assert_snapshot!(snapshot);
    // Both on one database, recorded apart, when there is a server.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped running them: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    for schema in ["control", "tenant"] {
        assert_eq!(
            ok(dir.path(), &["migrate", schema, "--url", &url]),
            format!("applied migrations/{schema}/0001_init.sql\n")
        );
    }
    let again = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["db", "migrate", "tenant"])
        .current_dir(dir.path())
        .env("DATABASE_URL", &url)
        .output()
        .unwrap();
    assert_eq!(stdout(&again), "migrations/tenant: up to date\n");
}

#[test]
fn postgres_migrations_run() {
    // The three versions of `migrations_run_on_sqlite` on PostgreSQL 17:
    // the cycle's reference added after both tables, the rename keeping
    // its rows and its constraints' names, and the cycle dropped with
    // its references first.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let dir = TempDir::new("postgres");
    three_versions(dir.path(), "Postgres", "t183_", &url);
}

/// The tables of a client's database in T228: the first version, and the
/// second with a column added.
const CLIENT_V1: &str = r#"@deriving(Query.Table)
@name("PREFIXprojects")
pub type project = {@primary @autoIncrement id: int, title: string}

pub let schema = DB.schema("tenant", [PREFIXprojects])
"#;

const CLIENT_V2: &str = r#"@deriving(Query.Table)
@name("PREFIXprojects")
pub type project = {@primary @autoIncrement id: int, title: string, @default(0) score: int}

pub let schema = DB.schema("tenant", [PREFIXprojects])
"#;

/// A program that makes a database per client (D140 point 8): it creates
/// one, migrates it from code and seeds it. `created` is the driver's way
/// to make a new database, which `CREATED_*` give.
const CLIENTS: &str = r#"CREATED

let report = (db: DB.t): result<unit, Sql.sqlError> => {
  let projects = Tenant.PREFIXprojects->Query.sortBy(p => p.id, Query.Asc)
  for p in db->Query.all(projects)? {
    Console.log(`project ${p.title}`)
  }
  let history = `select "schema", "name" from "hex_migrations" order by "name"`
  for row in Sql.execute(db, history, [])?.rows {
    let texts = row->Array.map(v =>
      switch v {
      | Sql.Text(t) => t
      | _ => "?"
      }
    )
    Console.log(`ran ${texts->Array.join(" ")}`)
  }
  Ok()
}

let shown = (done: result<unit, Sql.sqlError>): string =>
  switch done {
  | Ok() => "migrated"
  | Error(e) => `error: ${Sql.message(e)}`
  }

// A new client: its database, migrated twice from code, and its seed.
let client = (base: string, name: string): result<unit, Sql.sqlError> => {
  let db = DB.connect(created(base, name)?)?
  db->Query.migrate(Tenant.schema)?
  db->Query.migrate(Tenant.schema)?
  let _ = db->Query.run(Query.insert(Tenant.PREFIXprojects, {title: name}))?
  report(db)
}

// Six tasks that migrate one new database at once.
let tasks = (base: string, name: string): result<unit, Sql.sqlError> => {
  let db = DB.connect(created(base, name)?)?
  let done = Task.map([1, 2, 3, 4, 5, 6], _ => db->Query.migrate(Tenant.schema))
  Console.log(done->Array.map(shown)->Array.join(", "))
  report(db)
}

let migrate = (url: string): result<unit, Sql.sqlError> => {
  let db = DB.connect(url)?
  let done = db->Query.migrate(Tenant.schema)
  Console.log(shown(done))
  if done->Result.isOk {
    report(db)?
  }
  Ok()
}

// A program that keeps the database open until it is stopped, and says
// so in the file `ready`.
let hold = (url: string, ready: string): result<unit, Sql.sqlError> => {
  let db = DB.connect(url)?
  let _ = Fs.writeText(ready, "held")
  Task.sleep(~ms=60000)
  Sql.close(db)
  Ok()
}

// A migration recorded by a program newer than this one.
let record = (url: string, name: string): result<unit, Sql.sqlError> => {
  let db = DB.connect(url)?
  let insert = `insert into "hex_migrations" ("schema", "name") values ('saas/tenant', '${name}')`
  Sql.executeMultiple(db, insert)
}

pub let main = (args: array<string>): result<unit, Sql.sqlError> => {
  let at = (i: int) => args->Array.at(i)->Option.getOr("")
  switch at(0) {
  | "client" => client(at(1), at(2))
  | "tasks" => tasks(at(1), at(2))
  | "migrate" => migrate(at(1))
  | "record" => record(at(1), at(2))
  | "hold" => hold(at(1), at(2))
  | "empty" => created(at(1), at(2))->Result.map(_ => ())
  | other => Error(Sql.Connection(`no mode ${other}`))
  }
}
"#;

/// A new Postgres database, `t228_<name>`, on the server of `base`,
/// through its control database, as a program with a database per client
/// does.
const CREATED_POSTGRES: &str = r#"let created = (base: string, name: string): result<string, Sql.sqlError> => {
  let control = Postgres.connect(base)?
  Sql.executeMultiple(control, `drop database if exists t228_${name}`)?
  Sql.executeMultiple(control, `create database t228_${name}`)?
  Sql.close(control)
  let parts = base->String.split("/")
  let server = parts->Array.slice(0, Array.length(parts) - 1)
  Ok(server->Array.concat([`t228_${name}`])->Array.join("/"))
}"#;

/// A new SQLite database: in memory, or a file in the folder `base`.
const CREATED_SQLITE: &str = r#"let created = (base: string, name: string): result<string, Sql.sqlError> =>
  if base == "memory" {
    Ok("sqlite::memory:")
  } else {
    Ok(`sqlite:${base}/${name}.db`)
  }"#;

/// Runs the built `saas` in `dir` with `args`; gives its output.
fn saas(dir: &Path, args: &[&str]) -> String {
    let ran = Command::new(dir.join("saas"))
        .args(args)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "saas {}:\n{}{}",
        args.join(" "),
        stdout(&ran),
        stderr(&ran)
    );
    stdout(&ran)
}

fn build(dir: &Path) {
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", stderr(&built));
}

/// T228 on one driver: `base` is where `created` makes databases, `memory`
/// a base whose databases live in the program only (or the same as
/// `base`), and `url` the URL of the database named so.
fn clients(
    dir: &Path,
    driver: &str,
    prefix: &str,
    base: &str,
    memory: &str,
    url: &dyn Fn(&str) -> String,
) {
    let created = match driver {
        "Postgres" => CREATED_POSTGRES,
        _ => CREATED_SQLITE,
    };
    let tables = |v: &str| version(v, driver, prefix);
    let program = version(&CLIENTS.replace("CREATED", created), driver, prefix);
    package(
        dir,
        "saas",
        &[
            ("src/tenant.hex", &tables(CLIENT_V1)),
            ("src/main.hex", &program),
        ],
    );
    ok(dir, &["generate"]);
    // Rows every database needs go in a migration (D140 point 9).
    append(
        dir,
        "tenant",
        "0001_init.sql",
        &format!("insert into \"{prefix}projects\" (\"title\") values ('template');\n"),
    );
    build(dir);
    let first = "project template\nran saas/tenant 0001_init\n";

    // A new client's database, migrated twice and seeded, in memory and
    // in a database of its own.
    let ana = "project template\nproject ana\nran saas/tenant 0001_init\n";
    assert_eq!(saas(dir, &["client", memory, "ana"]), ana);
    assert_eq!(saas(dir, &["client", base, "ana"]), ana);
    let ana_url = url("ana");
    assert_eq!(
        saas(dir, &["migrate", &ana_url]),
        format!("migrated\n{ana}")
    );
    // Six tasks at once, and two programs at once: each migration once.
    let six = ["migrated"; 6].join(", ");
    for at in [memory, base] {
        assert_eq!(saas(dir, &["tasks", at, "bo"]), format!("{six}\n{first}"));
    }
    // Two programs at once on a new database; Turso lets one program
    // open a file at a time (D202), and the second is told so.
    saas(dir, &["empty", base, "cy"]);
    let cy = url("cy");
    if driver == "Turso" {
        let ready = dir.join("held");
        let mut held = Command::new(dir.join("saas"))
            .args(["hold", &cy, &ready.display().to_string()])
            .spawn()
            .unwrap();
        while !ready.exists() {
            assert!(held.try_wait().unwrap().is_none(), "`saas hold` stopped");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let refused = Command::new(dir.join("saas"))
            .args(["migrate", &cy])
            .output()
            .unwrap();
        assert!(
            !refused.status.success(),
            "{}{}",
            stdout(&refused),
            stderr(&refused)
        );
        assert!(
            stderr(&refused).contains(
                "another program has it open; Turso lets one program open a file at a time"
            ),
            "{}",
            stderr(&refused)
        );
        held.kill().unwrap();
        held.wait().unwrap();
    }
    let twice: Vec<_> = (0..if driver == "Turso" { 0 } else { 2 })
        .map(|_| {
            Command::new(dir.join("saas"))
                .args(["migrate", &cy])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in twice {
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        assert_eq!(stdout(&out), format!("migrated\n{first}"));
    }
    assert_eq!(saas(dir, &["migrate", &cy]), format!("migrated\n{first}"));
    // The CLI and the program see one history, and either runs first.
    saas(dir, &["empty", base, "dee"]);
    let dee = url("dee");
    assert_eq!(
        ok(dir, &["migrate", "--url", &dee]),
        "applied migrations/tenant/0001_init.sql\n"
    );
    assert_eq!(saas(dir, &["migrate", &dee]), format!("migrated\n{first}"));
    assert_eq!(
        ok(dir, &["migrate", "--url", &ana_url]),
        "migrations/tenant: up to date\n"
    );

    // A rebuilt binary runs a new migration.
    write(dir, &[("src/tenant.hex", &tables(CLIENT_V2))]);
    let wrote = ok(dir, &["generate"]);
    assert!(
        wrote.starts_with("wrote migrations/tenant/0002_add_"),
        "{wrote}"
    );
    build(dir);
    let second = files(dir, "tenant")[1].trim_end_matches(".sql").to_string();
    assert_eq!(
        saas(dir, &["migrate", &ana_url]),
        format!(
            "migrated\nproject template\nproject ana\nran saas/tenant 0001_init\nran saas/tenant {second}\n"
        )
    );
    assert_eq!(
        ok(dir, &["migrate", "--url", &ana_url]),
        "migrations/tenant: up to date\n"
    );
    // A database newer than the program: an error that names what it ran.
    saas(dir, &["record", &ana_url, "0009_later"]);
    assert_eq!(
        saas(dir, &["migrate", &ana_url]),
        "error: the database ran `0009_later` of `saas/tenant`, which this program does not \
         have; it is newer than this program (HEX_MIGRATION)\n"
    );
}

#[test]
fn a_program_migrates_sqlite_databases() {
    // T228 on SQLite: databases in memory and in files.
    runtime();
    let dir = TempDir::new("clients-sqlite");
    let base = dir.path().join("data");
    std::fs::create_dir_all(&base).unwrap();
    let url = |name: &str| format!("sqlite:{}", base.join(format!("{name}.db")).display());
    clients(
        dir.path(),
        "Sqlite",
        "",
        &base.display().to_string(),
        "memory",
        &url,
    );
}

#[test]
fn a_program_migrates_postgres_databases() {
    // T228 on PostgreSQL 17: a database per client, made through the
    // server's control database.
    let Ok(server) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let dir = TempDir::new("clients-postgres");
    let (root, _) = server.rsplit_once('/').unwrap();
    let url = |name: &str| format!("{root}/t228_{name}");
    clients(dir.path(), "Postgres", "t228_", &server, &server, &url);
}

#[test]
fn a_dependency_brings_its_migrations() {
    // T228 (D140 point 10): a schema of a dependency package runs the
    // migrations of that package's folder, recorded under its name, beside
    // a schema of the same name of the program's own; in `hex test` too.
    runtime();
    let dir = TempDir::new("dependency");
    let auth = dir.path().join("auth");
    let shop = dir.path().join("shop");
    package(
        &auth,
        "auth",
        &[(
            "src/users.hex",
            "@deriving(Query.Table)\n@name(\"accounts\")\n\
             pub type account = {@primary @autoIncrement id: int, email: string}\n\n\
             pub let schema = Sqlite.schema(\"main\", [accounts])\n",
        )],
    );
    ok(&auth, &["generate"]);
    package(
        &shop,
        "shop",
        &[
            (
                "src/orders.hex",
                "@deriving(Query.Table)\n@name(\"orders\")\n\
                 pub type order = {@primary @autoIncrement id: int, total: int}\n\n\
                 pub let schema = Sqlite.schema(\"main\", [orders])\n",
            ),
            (
                "src/main.hex",
                "pub let migrated = (): result<array<string>, Sql.sqlError> => {\n  \
                 let db = Sqlite.connect(\"sqlite::memory:\")?\n  \
                 db->Query.migrate(Auth.Users.schema)?\n  \
                 db->Query.migrate(Orders.schema)?\n  \
                 let _ = db->Query.run(Query.insert(Auth.Users.accounts, {email: \"a@b.c\"}))?\n  \
                 let _ = db->Query.run(Query.insert(Orders.orders, {total: 3}))?\n  \
                 let ran = Sql.execute(db, \"select schema || ' ' || name from hex_migrations \
                 order by schema\", [])?\n  \
                 Ok(ran.rows->Array.map(row => `${row}`))\n}\n\n\
                 pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {\n  \
                 for line in migrated()? {\n    Console.log(line)\n  }\n  Ok()\n}\n",
            ),
            (
                "src/main.test.hex",
                "let testMigrated = (): result<unit, Error.t> => {\n  \
                 let ran = Main.migrated()->Result.map(rows => Array.length(rows))\n  \
                 Test.equal(ran, Ok(2))\n  \
                 Ok()\n}\n",
            ),
        ],
    );
    let manifest = std::fs::read_to_string(shop.join("hex.toml")).unwrap();
    std::fs::write(
        shop.join("hex.toml"),
        format!("{manifest}\n[dependencies]\nauth = {{ path = \"../auth\" }}\n"),
    )
    .unwrap();
    ok(&shop, &["generate"]);
    build(&shop);
    let ran = Command::new(shop.join("shop"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}", stderr(&ran));
    assert_eq!(
        stdout(&ran),
        "[Text(\"auth/main 0001_init\")]\n[Text(\"shop/main 0001_init\")]\n"
    );
    let tested = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .current_dir(&shop)
        .output()
        .unwrap();
    assert!(
        tested.status.success(),
        "{}{}",
        stdout(&tested),
        stderr(&tested)
    );
}
