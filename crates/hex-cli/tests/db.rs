//! `hex db` (T183): migrations written from the schemas of a package, and
//! run on SQLite, and on PostgreSQL when `HEX_TEST_POSTGRES` is the URL of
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
  let db = try DB.connect(Env.get("TEST_DB")->Option.getOr(""))
  for u in try db->Query.all(Tables.PREFIXusers->Query.sortBy(u => u.id, Query.Asc)) {
    Console.log(`${u.id} ${u.fullName} ${u.teamId} ${u.score}`)
  }
  for t in try db->Query.all(Tables.PREFIXteams) {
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

#[cfg(unix)]
#[test]
fn a_migration_with_a_tab_in_its_name_is_refused() {
    // Attack round 26 (D482): the names go to the program that runs them,
    // and one with a tab in it passed for a migration of another folder.
    runtime();
    let dir = TempDir::new("tab");
    orders(dir.path(), "Sqlite", "note: string");
    ok(dir.path(), &["generate", "--name", "init"]);
    write(
        dir.path(),
        &[("migrations/main/0002_a\tb.sql", "select 1;\n")],
    );
    let url = format!("sqlite:{}", dir.path().join("dev.db").display());
    let refused = db(dir.path(), &["migrate", "--url", &url]);
    let said = stderr(&refused);
    assert!(!refused.status.success());
    let named = r#"the name of the migration "0002_a\tb.sql" in `migrations/main` has a tab"#;
    assert!(said.contains(named), "{said}");
}

/// The package `app` with one table, `orders`, whose fields beside `id` are
/// `fields`.
fn orders(dir: &Path, driver: &str, fields: &str) {
    let source = format!(
        "@deriving(Query.Table)\n@name(\"orders\")\n\
         pub type order = {{@primary @autoIncrement id: int, {fields}}}\n\n\
         pub let schema = {driver}.schema(\"main\", [orders])\n"
    );
    package(dir, "app", &[("src/tables.hex", &source)]);
}

/// What the program of `hex db` in `dir` says to the job `job` at `url`.
fn job(dir: &Path, dialect: &str, url: &str, job: &str) -> String {
    let path = dir.join("job.sql");
    std::fs::write(&path, format!("--next\n{job}")).unwrap();
    let ran = Command::new(dir.join("target/db").join(dialect).join("hexdb"))
        .env("HEX_DB_URL", url)
        .env("HEX_DB_JOB", &path)
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}{}", stdout(&ran), stderr(&ran));
    stdout(&ran)
}

/// Attack round 23 (D479): a push that waited for the answer to a question
/// wrote from the state it had read before, though another push came between,
/// and SQLite's table lost the columns that this one had added.
fn a_late_push_changes_nothing(dialect: &str, driver: &str, url: &str) {
    runtime();
    let dir = TempDir::new(&format!("latepush{dialect}"));
    let dir = dir.path();
    orders(dir, driver, "code: int");
    ok(dir, &["push", "--url", url]);
    let snapshot = || {
        let sql = "rows\nselect \"snapshot\" from \"hex_push\" where \"schema\" = 'app/main'";
        let said = job(dir, dialect, url, sql);
        let row = said.strip_prefix("row\t").expect(&said);
        row.strip_suffix("\ndone\n").expect(&said).to_string()
    };
    let before = snapshot();
    orders(dir, driver, "code: int, note?: string");
    ok(dir, &["push", "--url", url]);
    let sql = "insert into \"orders\" (\"code\", \"note\") values (7, 'kept')";
    assert_eq!(job(dir, dialect, url, &format!("run\n{sql}")), "done\n");
    // What the first push would send now, as it is made: from the snapshot
    // it read, or from one of a database without a push.
    let drop = "alter table \"orders\" drop column \"note\"";
    for old in [before.as_str(), ""] {
        let late = format!("push\tapp/main\t\t{old}\n{drop}");
        assert_eq!(job(dir, dialect, url, &late), "row\tchanged\ndone\n");
    }
    let migrated = format!("push\tapp/main\t0001_init\t{}\n{drop}", snapshot());
    assert_eq!(job(dir, dialect, url, &migrated), "row\tchanged\ndone\n");
    let rows = "rows\nselect \"note\" from \"orders\"";
    assert_eq!(job(dir, dialect, url, rows), "row\tkept\ndone\n");
    // One that knows the last state goes through.
    let now = format!("push\tapp/main\t\t{}\n{drop}", snapshot());
    assert_eq!(job(dir, dialect, url, &now), "done\n");
}

#[test]
fn a_late_push_to_sqlite_changes_nothing() {
    let dir = TempDir::new("latepushdb");
    let url = format!("sqlite:{}", dir.path().join("dev.db").display());
    a_late_push_changes_nothing("sqlite", "Sqlite", &url);
}

/// Attack round 24 (D480): `hex db migrate` read the history with one program
/// and ran the files with another, which looked only for the name of its own.
/// A push between the two lost the column it had just added, on SQLite.
fn a_late_migration_changes_nothing(dialect: &str, driver: &str, url: &str) {
    runtime();
    let dir = TempDir::new(&format!("latemigration{dialect}"));
    let dir = dir.path();
    orders(dir, driver, "code: int");
    ok(dir, &["generate"]);
    ok(dir, &["migrate", "--url", url]);
    let drop = "alter table \"orders\" drop column \"note\"";
    let files = "0001_init/0001_other/0002_add_orders_note/0003_drop";
    let late_of = |name: &str, files: &str| {
        let head = format!("migrate\tapp/main\t{name}\t{files}");
        job(dir, dialect, url, &format!("{head}\n{drop}"))
    };
    let late = |name: &str| late_of(name, files);
    let said = |why: &str| format!("error\t{why} (HEX_MIGRATION)\n");
    assert_eq!(late("0001_init"), "row\tskipped\ndone\n");
    // Another run has gone further by now.
    orders(dir, driver, "code: int, note?: string");
    ok(dir, &["generate"]);
    ok(dir, &["migrate", "--url", url]);
    let after = "the database ran 0002_add_orders_note meanwhile, which comes after it";
    assert_eq!(late("0001_other"), said(after));
    // Attack round 25 (D481): one of another branch, which comes before.
    let other = "the database ran 0002_add_orders_note meanwhile, which these files do not have";
    assert_eq!(late_of("0003_drop", "0001_init/0003_drop"), said(other));
    orders(dir, driver, "code: int, note?: string, more?: string");
    ok(dir, &["push", "--url", url]);
    let push = "`hex db push` changed this database meanwhile";
    assert_eq!(late("0003_drop"), said(push));
    let sql = "run\nupdate \"orders\" set \"note\" = 'kept', \"more\" = 'too'";
    assert_eq!(job(dir, dialect, url, sql), "done\n");
}

#[test]
fn a_late_migration_of_sqlite_changes_nothing() {
    let dir = TempDir::new("latemigrationdb");
    let url = format!("sqlite:{}", dir.path().join("dev.db").display());
    a_late_migration_changes_nothing("sqlite", "Sqlite", &url);
}

#[test]
fn a_late_migration_of_postgres_changes_nothing() {
    let Ok(server) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let dir = TempDir::new("latemigrationfresh");
    let url = fresh(dir.path(), &server, "hex_late_migration");
    a_late_migration_changes_nothing("postgres", "Postgres", &url);
}

/// Attack round 24 (D480): "nothing of it was kept" of a migration whose own
/// `commit` had kept a part. `hex db migrate` and `Query.migrate` say it.
fn a_migration_that_ends_its_transaction(driver: &str, url: &str) -> String {
    runtime();
    let dir = TempDir::new(&format!("owncommit{driver}"));
    let dir = dir.path();
    orders(dir, driver, "code: int");
    let main = format!(
        "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
           let db = try {driver}.connect(Env.get(\"TEST_DB\")->Option.getOr(\"\"))\n  \
           Console.log(Query.migrate(db, Tables.schema)->Result.mapError(Sql.message))\n  \
           Ok()\n}}\n"
    );
    std::fs::write(dir.join("src/main.hex"), main).unwrap();
    ok(dir, &["generate"]);
    let mut said = String::new();
    let mut files = vec![
        // What is kept is in the way of the next.
        "create table a (n integer); commit;",
        "create table b (n integer); commit; select nothing;",
        "create table c (n integer); rollback; create table d (n integer);",
        "create table e (n integer); select nothing;",
    ];
    if driver == "Postgres" {
        // Attack round 25 (D481): a conflict and a lost connection after it.
        files.push(
            "create table a (n integer); commit; \
             do $$ begin raise exception 'late' using errcode = '40001'; end $$;",
        );
        files.push(
            "create table b (n integer); commit; select pg_terminate_backend(pg_backend_pid());",
        );
    }
    for sql in files {
        let file = "0002_own.sql";
        std::fs::write(dir.join("migrations/main").join(file), sql).unwrap();
        let ran = db(dir, &["migrate", "--url", url]);
        assert!(!ran.status.success());
        said.push_str(&format!("{sql}\n{}", stderr(&ran)));
        let undo = "run\ndrop table if exists a; drop table if exists b; drop table if exists d";
        let dialect = driver.to_lowercase();
        assert_eq!(job(dir, &dialect, url, undo), "done\n");
        said.push_str(&run_app(dir, "app", url));
        assert_eq!(job(dir, &dialect, url, undo), "done\n");
        // Neither of them kept this one.
        let left = "run\ncreate table c (n integer); drop table c; \
                    create table e (n integer); drop table e";
        assert_eq!(job(dir, &dialect, url, left), "done\n");
    }
    said
}

#[test]
fn a_migration_of_sqlite_that_ends_its_transaction() {
    let dir = TempDir::new("owncommitdb");
    let url = format!("sqlite:{}", dir.path().join("dev.db").display());
    insta::assert_snapshot!(a_migration_that_ends_its_transaction("Sqlite", &url));
}

#[test]
fn a_migration_of_postgres_that_ends_its_transaction() {
    let Ok(server) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let dir = TempDir::new("owncommitfresh");
    let url = fresh(dir.path(), &server, "hex_own_commit");
    insta::assert_snapshot!(a_migration_that_ends_its_transaction("Postgres", &url));
}

/// The URL of the new, empty database `name` on the server of `server`.
fn fresh(dir: &Path, server: &str, name: &str) -> String {
    let main = r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let db = try Postgres.connect(Env.get("TEST_DB")->Option.getOr(""))
  try db->Sql.executeMultiple("drop database if exists NAME with (force)")
  try db->Sql.executeMultiple("create database NAME")
  Ok()
}
"#;
    let main = main.replace("NAME", name);
    package(dir, "fresh", &[("src/main.hex", &main)]);
    run_app(dir, "fresh", server);
    let (root, _) = server.rsplit_once('/').unwrap();
    format!("{root}/{name}")
}

#[test]
fn a_late_push_to_postgres_changes_nothing() {
    let Ok(server) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let dir = TempDir::new("latepushfresh");
    let url = fresh(dir.path(), &server, "hex_late_push");
    a_late_push_changes_nothing("postgres", "Postgres", &url);
}

/// Passes what clients say to the server at `to` and back, and gives the
/// port. Once the server has answered the `COMMIT` of the transaction that
/// said `mark`, that answer is lost and the line is closed.
fn cutting_proxy(to: String, mark: &'static str) -> u16 {
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpListener, TcpStream};
    let has = |data: &[u8], text: &[u8]| data.windows(text.len()).any(|w| w == text);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let mut client = client.unwrap();
            let mut server = TcpStream::connect(&to).unwrap();
            let last = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (mut from, mut back, cut) = (
                server.try_clone().unwrap(),
                client.try_clone().unwrap(),
                last.clone(),
            );
            std::thread::spawn(move || {
                let mut data = [0; 65536];
                while let Ok(n @ 1..) = from.read(&mut data) {
                    if cut.load(std::sync::atomic::Ordering::SeqCst) {
                        break;
                    }
                    let _ = back.write_all(&data[..n]);
                }
                let _ = back.shutdown(Shutdown::Both);
            });
            std::thread::spawn(move || {
                let mut data = [0; 65536];
                let mut said = false;
                while let Ok(n @ 1..) = client.read(&mut data) {
                    said |= has(&data[..n], mark.as_bytes());
                    if said && has(&data[..n], b"COMMIT\0") {
                        last.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                    let _ = server.write_all(&data[..n]);
                }
                let _ = server.shutdown(Shutdown::Both);
            });
        }
    });
    port
}

#[test]
fn a_migration_cut_while_it_commits_is_told_as_unknown() {
    // Attack round 23 (D479): "nothing of it was kept", of one that was.
    let Ok(server) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let dir = TempDir::new("cutcommit");
    let url = fresh(&dir.path().join("fresh"), &server, "hex_cut_commit");
    let at = url.rfind('@').map_or("postgres://".len(), |i| i + 1);
    let (address, _) = url[at..].split_once('/').unwrap();
    let port = cutting_proxy(address.to_string(), "create table \"orders\"");
    let through = url.replacen(address, &format!("127.0.0.1:{port}"), 1);
    let app = dir.path().join("app");
    orders(&app, "Postgres", "code: int");
    ok(&app, &["generate", "--name", "init"]);
    let through = format!("{through}?sslmode=disable");
    let cut = db(&app, &["migrate", "--url", &through]);
    assert!(!cut.status.success());
    assert_eq!(
        stderr(&cut),
        "hex db: `0001_init` was cut short, and may have been kept or not: the server closed \
         the connection; run `hex db migrate` again, which runs it unless it was kept\n"
    );
    let again = ok(&app, &["migrate", "--url", &through]);
    assert_eq!(again, "migrations/main: up to date\n");
}

#[test]
#[cfg(unix)]
fn a_generate_that_cannot_write_leaves_no_migration() {
    // The migration was there and its snapshot was cut, so the next run
    // wrote the same change again under another number.
    let dir = TempDir::new("cutgenerate");
    let dir = dir.path();
    orders(dir, "Sqlite", "code: int");
    ok(dir, &["generate", "--name", "init"]);
    let folder = dir.join("migrations/main");
    let held = std::fs::read_to_string(folder.join("snapshot.json")).unwrap();
    orders(dir, "Sqlite", "code: int, note?: string");
    // Where the new snapshot goes first.
    std::fs::create_dir(folder.join("snapshot.partial")).unwrap();
    let refused = db(dir, &["generate", "--name", "note"]);
    assert!(
        stderr(&refused).contains("cannot write"),
        "{}",
        stderr(&refused)
    );
    assert!(!refused.status.success());
    std::fs::remove_dir(folder.join("snapshot.partial")).unwrap();
    assert_eq!(files(dir, "main"), ["0001_init.sql", "snapshot.json"]);
    let now = std::fs::read_to_string(folder.join("snapshot.json")).unwrap();
    assert_eq!(now, held);
    ok(dir, &["generate", "--name", "note"]);
    let written = ["0001_init.sql", "0002_note.sql", "snapshot.json"];
    assert_eq!(files(dir, "main"), written);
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

/// A change of a schema on a database with rows: the tables before and
/// after, the rows, and what a statement gives after the migration. The
/// tables of each have a letter of their own, as all run on one database.
struct Change {
    schema: &'static str,
    before: &'static str,
    rows: &'static str,
    after: &'static str,
    read: &'static str,
    gives: &'static str,
}

/// Each was refused by a database, or lost rows, before (attack round 5).
const CHANGES: &[Change] = &[
    // The only column is replaced, by one SQLite cannot add in place.
    Change {
        schema: "only_column",
        before: r#"@deriving(Query.Table) @name("a_w") type w = {x: string}
let tables = DB.schema("only_column", [a_w])"#,
        rows: "insert into a_w values ('x'), ('y')",
        after: r#"@deriving(Query.Table) @name("a_w")
type w = {@unique y?: string, @default(7) z: int}
let tables = DB.schema("only_column", [a_w])"#,
        read: "select count(*), sum(z) from a_w",
        gives: "2 14",
    },
    // The counter goes on after the rows there are, also for a name that
    // is quoted twice.
    Change {
        schema: "counter",
        before: r#"@deriving(Query.Table) @name("b_T")
type t = {@primary @column("I'd \"q\"") id: int, n: int}
let tables = DB.schema("counter", [b_T])"#,
        rows: r#"insert into "b_T" values (1, 1), (2, 2)"#,
        after: r#"@deriving(Query.Table) @name("b_T")
type t = {@primary @autoIncrement @column("I'd \"q\"") id: int, n: int}
let tables = DB.schema("counter", [b_T])"#,
        read: r#"insert into "b_T" ("n") values (3) returning *"#,
        gives: "3 3",
    },
    // A counter takes no number below 1, and SQLite's goes on from there.
    Change {
        schema: "counter_below",
        before: r#"@deriving(Query.Table) @name("c_t") type t = {@primary id: int, n: int}
@deriving(Query.Table) @name("c_none") type none = {@primary id: int, n: int}
let tables = DB.schema("counter_below", [c_t, c_none])"#,
        rows: "insert into c_t values (-9, 1)",
        after: r#"@deriving(Query.Table) @name("c_t")
type t = {@primary @autoIncrement id: int, n: int}
@deriving(Query.Table) @name("c_none")
type none = {@primary @autoIncrement id: int, n: int}
let tables = DB.schema("counter_below", [c_t, c_none])"#,
        read: "insert into c_none (n) values (3) returning *",
        gives: "1 3",
    },
    // A type and its default; and types Postgres has no cast between.
    Change {
        schema: "types",
        before: r#"@deriving(Query.Table) @name("d_t")
type t = {@default("a") x: string, on: bool, n: int}
let tables = DB.schema("types", [d_t])"#,
        rows: "insert into d_t values ('5', true, 1)",
        after: r#"@deriving(Query.Table) @name("d_t")
type t = {@default(1) x: int, @default(0) on: int, n: bool}
let tables = DB.schema("types", [d_t])"#,
        read: r#"select x, "on", n from d_t"#,
        gives: "5 1 1",
    },
    // A key and the column that references it.
    Change {
        schema: "key_type",
        before: r#"@deriving(Query.Table) @name("e_u") type u = {@primary id: int}
@deriving(Query.Table) @name("e_o") type o = {@references(u) @index u: int}
let tables = DB.schema("key_type", [e_u, e_o])"#,
        rows: "insert into e_u values (1); insert into e_o values (1)",
        after: r#"@deriving(Query.Table) @name("e_u") type u = {@primary id: string}
@deriving(Query.Table) @name("e_o") type o = {@references(u) @index u: string}
let tables = DB.schema("key_type", [e_u, e_o])"#,
        read: "select e_o.u || '!' from e_o inner join e_u on e_u.id = e_o.u",
        gives: "1!",
    },
    // The key moves, and its reference with it.
    Change {
        schema: "key_moved",
        before: r#"@deriving(Query.Table) @name("f_u") type u = {@primary id: int, code: string}
@deriving(Query.Table) @name("f_o") type o = {n: int, @references(u) @index u: int}
let tables = DB.schema("key_moved", [f_u, f_o])"#,
        rows: "insert into f_u values (1, 'x'); insert into f_o values (4, 1)",
        after: r#"@deriving(Query.Table) @name("f_u") type u = {@primary code: string, id: int}
@deriving(Query.Table) @name("f_o") type o = {n: int, @references(u) @index c?: string}
@deriving(Query.Table) @name("f_new") type made = {@references(u) @index c: string}
let tables = DB.schema("key_moved", [f_u, f_o, f_new])"#,
        read: "select code, id, n from f_u, f_o",
        gives: "x 1 4",
    },
    // An index's name goes to another table, whose own takes a third.
    Change {
        schema: "index_moves",
        before: r#"@deriving(Query.Table) @name("g_a") type a = {@index("g_1") x: int}
@deriving(Query.Table) @name("g_b") type b = {@index("g_2") x: int}
@deriving(Query.Table) @name("g_c") type c = {x: int}
let tables = DB.schema("index_moves", [g_c, g_b, g_a])"#,
        rows: "insert into g_a values (3)",
        after: r#"@deriving(Query.Table) @name("g_a") type a = {@index("g_2") x: float}
@deriving(Query.Table) @name("g_b") type b = {@index("g_3") x: int}
@deriving(Query.Table) @name("g_c") type c = {@index("g_1") x: int}
let tables = DB.schema("index_moves", [g_c, g_b, g_a])"#,
        read: "select x / 2 from g_a",
        gives: "1.5",
    },
    // Two columns trade names, and a table takes the one another had.
    Change {
        schema: "names",
        before: r#"@deriving(Query.Table) @name("h_a") type a = {@unique p: int, q: int}
@deriving(Query.Table) @name("h_b") type b = {@primary id: int}
let tables = DB.schema("names", [h_a, h_b])"#,
        rows: "insert into h_a values (1, 2); insert into h_b values (5)",
        after: r#"@deriving(Query.Table) @name("h_b") type a = {p: int, @unique q: int}
@deriving(Query.Table) @name("h_c") type b = {@primary id: int}
let tables = DB.schema("names", [h_b, h_c])"#,
        read: "select p, q, id from h_b, h_c",
        gives: "2 1 5",
    },
    // One constraint of two attributes.
    Change {
        schema: "unique_key",
        before: r#"@deriving(Query.Table) @name("i_t") type t = {@primary @unique id: int, n: int}
let tables = DB.schema("unique_key", [i_t])"#,
        rows: "insert into i_t values (1, 2)",
        after: r#"@deriving(Query.Table) @name("i_t") type t = {id: int, @primary n: int}
let tables = DB.schema("unique_key", [i_t])"#,
        read: "select id, n from i_t",
        gives: "1 2",
    },
];

/// What the statement in `TEST_SQL` gives, a line for each row.
const READ: &str = r#"let shown = (v: Sql.value): string =>
  switch v {
  | Sql.Int(n) => `${n}`
  | Sql.Float(f) => `${f}`
  | Sql.Text(s) => s
  | Sql.Bool(b) => if b { "1" } else { "0" }
  | _ => "?"
  }

pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {
  let get = (name: string) => Env.get(name)->Option.getOr("")
  let db = try DB.connect(get("TEST_DB"))
  let found = try Sql.execute(db, get("TEST_SQL"), [])
  for row in found.rows {
    Console.log(row->Array.map(shown)->Array.join(" "))
  }
  Sql.close(db)
  Ok()
}
"#;

/// Each of [`CHANGES`] on the database at `url`, whose rows stay.
fn changes(dir: &Path, driver: &str, url: &str) {
    let module = |text: &str| text.replace("DB.", &format!("{driver}."));
    let write_all = |of: fn(&Change) -> &'static str| {
        for change in CHANGES {
            let file = format!("src/{}.hex", change.schema);
            write(dir, &[(&file, &module(of(change)))]);
        }
    };
    package(dir, "app", &[("src/main.hex", &module(READ))]);
    write_all(|c| c.before);
    ok(dir, &["generate"]);
    for change in CHANGES {
        append(
            dir,
            change.schema,
            "0001_init.sql",
            &format!("{};\n", change.rows),
        );
    }
    write_all(|c| c.after);
    let losses = [
        "a_w.x", "d_t.x", "d_t.on", "d_t.n", "e_u.id", "e_o.u", "f_o.u", "g_a.x",
    ];
    let renames = ["h_a=h_b", "h_b=h_c", "h_a.p=h_b.q", "h_a.q=h_b.p"];
    let mut args = vec!["generate"];
    for loss in losses {
        args.extend(["--allow-loss", loss]);
    }
    for rename in renames {
        args.extend(["--rename", rename]);
    }
    ok(dir, &args);
    ok(dir, &["generate", "--check"]);
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", stderr(&built));
    for change in CHANGES {
        let schema = change.schema;
        ok(dir, &["migrate", schema, "--url", url]);
        let ran = Command::new(dir.join("app"))
            .env("TEST_DB", url)
            .env("TEST_SQL", change.read)
            .output()
            .unwrap();
        let given = stdout(&ran) + &stderr(&ran);
        assert_eq!(given, format!("{}\n", change.gives), "{schema}");
    }
}

#[test]
fn changes_keep_the_rows_on_sqlite() {
    runtime();
    let dir = TempDir::new("changes");
    let url = format!("sqlite:{}", dir.path().join("dev.db").display());
    changes(dir.path(), "Sqlite", &url);
}

#[test]
fn changes_keep_the_rows_on_postgres() {
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let dir = TempDir::new("changes_postgres");
    changes(dir.path(), "Postgres", &url);
}

#[test]
fn a_rename_takes_a_name_that_is_free() {
    // A column that is there already, and stays, would be taken for the
    // renamed one; and one column cannot become two.
    let dir = TempDir::new("rename_onto");
    let table = |fields: &str| {
        format!(
            "@deriving(Query.Table) @name(\"t\") type t = {{{fields}}}\n\
             let tables = Sqlite.schema(\"main\", [t])\n"
        )
    };
    package(
        dir.path(),
        "app",
        &[("src/tables.hex", &table("a: int, b: int, c: int"))],
    );
    ok(dir.path(), &["generate"]);
    write(dir.path(), &[("src/tables.hex", &table("b: int, d: int"))]);
    let errors: Vec<String> = [
        vec!["generate", "--rename", "t.a=t.b"],
        vec!["generate", "--rename", "t.a=t.d", "--rename", "t.c=t.d"],
    ]
    .iter()
    .map(|args| {
        let out = db(dir.path(), args);
        assert_eq!(out.status.code(), Some(2));
        stderr(&out).lines().next().unwrap_or_default().to_string()
    })
    .collect();
    insta::assert_snapshot!(errors.join("\n"), @r#"
hex db: `--rename t.a=t.b`: the migrations have a column `t.b` already; drop it in a migration of its own first
hex db: `--rename t.c=t.d` and `--rename t.a=t.d` name one column twice
"#);
}

/// The schema `main` of SQLite tables, each a name and its fields.
fn tables(all: &[(&str, &str)]) -> String {
    let mut text = String::new();
    for (name, fields) in all {
        text.push_str(&format!(
            "@deriving(Query.Table) @name(\"{name}\") type {name} = {{{fields}}}\n"
        ));
    }
    let names: Vec<&str> = all.iter().map(|(name, _)| *name).collect();
    text.push_str(&format!(
        "let tables = Sqlite.schema(\"main\", [{}])\n",
        names.join(", ")
    ));
    text
}

#[test]
fn a_column_is_renamed_in_a_chain_of_tables() {
    // `b` is the old name of one table and the new name of another: a
    // column of either is found by the names on both sides, where the old
    // name was taken for the new one and the column was not found.
    let old = [
        ("a", "@primary id: int, x: int"),
        ("b", "@primary id: int, z: int"),
    ];
    let new = [
        ("b", "@primary id: int, x: int"),
        ("c", "@primary id: int, w: int"),
    ];
    let mut written = Vec::new();
    for column in ["b.z=c.w", "c.z=c.w"] {
        let dir = TempDir::new(&format!("rename_chain_{}", &column[..1]));
        package(dir.path(), "app", &[("src/tables.hex", &tables(&old))]);
        ok(dir.path(), &["generate", "--name", "one"]);
        write(dir.path(), &[("src/tables.hex", &tables(&new))]);
        let args = ["--rename", "a=b", "--rename", "b=c", "--rename", column];
        ok(
            dir.path(),
            &[&["generate", "--name", "two"], &args[..]].concat(),
        );
        let file = dir.path().join("migrations/main/0002_two.sql");
        written.push(std::fs::read_to_string(file).unwrap());
    }
    assert_eq!(written[0], written[1]);
    insta::assert_snapshot!(written[0], @r#"
-- Migration 0002_two of the schema "main" (SQLite), written by `hex db generate`.
-- It may be edited, for instance to fill a table.

alter table "b" rename to "c";
alter table "a" rename to "b";
alter table "c" rename column "z" to "w";
"#);
}

#[test]
fn a_migration_ends_as_a_person_left_it() {
    // The row that records it was glued to the text of the file: after an
    // open comment, which SQLite allows, it was never written, so the
    // migration ran again each time; without a last `;` it was refused.
    runtime();
    let one = ("t", "@primary id: int, x: int");
    for (at, end) in [
        "update t set x = x + 1",
        "update t set x = x + 1;\n/* from 1 now",
        // The line that parts the files on their way to the database.
        "\n--hex:next\nupdate t set x = x + 1;\n--hex:next+\n",
    ]
    .iter()
    .enumerate()
    {
        let dir = TempDir::new(&format!("migration_end_{at}"));
        let url = format!("sqlite:{}", dir.path().join("app.db").display());
        package(dir.path(), "app", &[("src/tables.hex", &tables(&[one]))]);
        ok(dir.path(), &["generate", "--name", "one"]);
        append(
            dir.path(),
            "main",
            "0001_one.sql",
            "\ninsert into t values (1, 100);\n",
        );
        let both = tables(&[one, ("u", "@primary id: int")]);
        write(dir.path(), &[("src/tables.hex", &both)]);
        ok(dir.path(), &["generate", "--name", "two"]);
        append(dir.path(), "main", "0002_two.sql", end);
        for _ in 0..3 {
            ok(dir.path(), &["migrate", "--url", &url]);
        }
        write(
            dir.path(),
            &[(
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {\n  \
                 let db = try Sqlite.connect(Env.get(\"TEST_DB\")->Option.getOr(\"\"))\n  \
                 let found = try db->Sql.execute(\"select x from t\", [])\n  \
                 let ran = try db->Sql.execute(\"select name from hex_migrations order by name\", [])\n  \
                 Console.log(`${found.rows} ${ran.rows}`)\n  Ok()\n}\n",
            )],
        );
        assert_eq!(
            run_app(dir.path(), "app", &url),
            "[[Int(101)]] [[Text(\"0001_one\")], [Text(\"0002_two\")]]\n",
            "{end}"
        );
    }
}

#[test]
fn several_at_once_in_a_new_checkout() {
    // Each builds the program that reaches the database, in the same
    // folder: one started what another was still writing.
    runtime();
    let dir = TempDir::new("at_once");
    let one = tables(&[("t", "@primary id: int")]);
    package(dir.path(), "app", &[("src/tables.hex", &one)]);
    ok(dir.path(), &["generate", "--name", "one"]);
    for round in 0..3 {
        let _ = std::fs::remove_dir_all(dir.path().join("target"));
        let started: Vec<_> = (0..3)
            .map(|n| {
                let file = dir.path().join(format!("{round}-{n}.db"));
                Command::new(env!("CARGO_BIN_EXE_hex"))
                    .args(["db", "migrate", "--url"])
                    .arg(format!("sqlite:{}", file.display()))
                    .current_dir(dir.path())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .expect("hex runs")
            })
            .collect();
        for one in started {
            let out = one.wait_with_output().unwrap();
            assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
        }
    }
}

#[test]
fn two_generates_at_once_write_one_migration() {
    // Each read the snapshot before the other had written its own: two
    // migrations with one number, of which a database then ran both.
    let dir = TempDir::new("generate_twice");
    let one = tables(&[("t", "@primary id: int")]);
    package(dir.path(), "app", &[("src/tables.hex", &one)]);
    let started: Vec<_> = (0..4)
        .map(|n| {
            Command::new(env!("CARGO_BIN_EXE_hex"))
                .args(["db", "generate", "--name", &format!("by_{n}")])
                .current_dir(dir.path())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("hex runs")
        })
        .collect();
    for one in started {
        let out = one.wait_with_output().unwrap();
        assert!(out.status.success(), "{}{}", stdout(&out), stderr(&out));
    }
    let written = std::fs::read_dir(dir.path().join("migrations/main")).unwrap();
    let names: Vec<_> = written
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".sql"))
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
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
  for p in try db->Query.all(projects) {
    Console.log(`project ${p.title}`)
  }
  let history = `select "schema", "name" from "hex_migrations" order by "name"`
  for row in (try Sql.execute(db, history, [])).rows {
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
  let db = try DB.connect(try created(base, name))
  try db->Query.migrate(Tenant.schema)
  try db->Query.migrate(Tenant.schema)
  let _ = try db->Query.run(Query.insert(Tenant.PREFIXprojects, {title: name}))
  report(db)
}

// Six tasks that migrate one new database at once.
let tasks = (base: string, name: string): result<unit, Sql.sqlError> => {
  let db = try DB.connect(try created(base, name))
  let done = Task.map([1, 2, 3, 4, 5, 6], _ => db->Query.migrate(Tenant.schema))
  Console.log(done->Array.map(shown)->Array.join(", "))
  report(db)
}

let migrate = (url: string): result<unit, Sql.sqlError> => {
  let db = try DB.connect(url)
  let done = db->Query.migrate(Tenant.schema)
  Console.log(shown(done))
  if done->Result.isOk {
    try report(db)
  }
  Ok()
}

// A migration recorded by a program newer than this one.
let record = (url: string, name: string): result<unit, Sql.sqlError> => {
  let db = try DB.connect(url)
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
  | "empty" => created(at(1), at(2))->Result.map(_ => ())
  | other => Error(Sql.Connection(`no mode ${other}`))
  }
}
"#;

/// A new Postgres database, `t228_<name>`, on the server of `base`,
/// through its control database, as a program with a database per client
/// does.
const CREATED_POSTGRES: &str = r#"let created = (base: string, name: string): result<string, Sql.sqlError> => {
  let control = try Postgres.connect(base)
  try Sql.executeMultiple(control, `drop database if exists t228_${name}`)
  try Sql.executeMultiple(control, `create database t228_${name}`)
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
    // Two programs at once on a new database.
    saas(dir, &["empty", base, "cy"]);
    let cy = url("cy");
    let twice: Vec<_> = (0..2)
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
                 let db = try Sqlite.connect(\"sqlite::memory:\")\n  \
                 try db->Query.migrate(Auth.Users.schema)\n  \
                 try db->Query.migrate(Orders.schema)\n  \
                 let _ = try db->Query.run(Query.insert(Auth.Users.accounts, {email: \"a@b.c\"}))\n  \
                 let _ = try db->Query.run(Query.insert(Orders.orders, {total: 3}))\n  \
                 let ran = try Sql.execute(db, \"select schema || ' ' || name from hex_migrations \
                 order by schema\", [])\n  \
                 Ok(ran.rows->Array.map(row => `${row}`))\n}\n\n\
                 pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {\n  \
                 for line in try migrated() {\n    Console.log(line)\n  }\n  Ok()\n}\n",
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
