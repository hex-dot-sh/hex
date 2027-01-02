//! The migrations a build puts in the program (T228, D140 points 8 and
//! 10): for each schema, the files of `migrations/<name>/` in the package
//! that writes it, the program's own or a dependency's, which
//! `Query.migrate` runs. `hex db` reads the same files ([`files`]).
//!
//! They go in the schema's value as text constants, which every build
//! writes again, so a new or changed file is in the next binary without
//! touching the build cache (D69): a function's cached code names its
//! constants, not their text.

use std::path::{Path, PathBuf};

use hex_types::loader::Mounts;
use hex_types::Checked;

use crate::cli;

/// The migration files of `dir`, `0001_init.sql` and on, in order: their
/// names without `.sql`, and their paths. A folder that is not there has
/// none. A name with a control character is an error.
pub(crate) fn files(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(format!(
                "cannot read `{}`: {}",
                dir.display(),
                cli::io_text(&e)
            ))
        }
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".sql") else {
            continue;
        };
        if stem.len() > 5
            && stem.as_bytes()[..4].iter().all(u8::is_ascii_digit)
            && stem.as_bytes()[4] == b'_'
        {
            // `hex db` hands the names to the program that runs them, a line
            // for each.
            if stem.contains(char::is_control) {
                return Err(format!(
                    "the name of the migration {name:?} in `{}` has a tab, a line break or \
                     another control character in it; rename the file",
                    dir.display()
                ));
            }
            files.push((stem.to_string(), entry.path()));
        }
    }
    files.sort();
    Ok(files)
}

/// The migrations of `dir`, in order: their names and their SQL.
pub(crate) fn read(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let mut migrations = Vec::new();
    for (name, path) in files(dir)? {
        let sql = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read `{}`: {}", path.display(), cli::io_text(&e)))?;
        migrations.push((name, sql));
    }
    Ok(migrations)
}

/// The package of the file `path` given by name, when it is under the
/// `src/` of one: its directory and `[package].name`.
pub(crate) fn package_of(path: &Path) -> Option<(PathBuf, String)> {
    let whole = path.canonicalize().ok()?;
    let src = hex_types::loader::package_src(&whole)?;
    let dir = src.parent()?.to_path_buf();
    let name = package_name(&dir)?;
    Some((dir, name))
}

/// `[package].name` in `dir/hex.toml`.
pub(crate) fn package_name(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("hex.toml")).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    hex_types::manifest::parse_dependency(text)
        .ok()
        .map(|parsed| parsed.name)
}

/// Puts in each schema of `checked` its name in `hex_migrations`,
/// `<package>/<name>`, and its migrations: the program's own from
/// `own`, its package's directory and name, and a dependency's from the
/// package mounted under its module name. A program in no package has no
/// migrations of its own. Gives the folder of each schema it looked in,
/// there or not, and what was there.
#[allow(clippy::type_complexity)]
pub(crate) fn embed(
    checked: &mut Checked,
    own: Option<(&Path, &str)>,
    mounts: &Mounts,
) -> Result<Vec<(PathBuf, Vec<(String, String)>)>, String> {
    let mut read_from = Vec::new();
    let mut keys = Vec::new();
    for schema in &mut checked.schemas {
        let package = if schema.package.is_empty() {
            own.map(|(dir, name)| (dir.to_path_buf(), name.to_string()))
        } else {
            (mounts.deps.iter())
                .find(|dep| dep.module == schema.package)
                .and_then(|dep| {
                    let dir = dep.src.parent()?.to_path_buf();
                    let name = package_name(&dir).unwrap_or_else(|| dep.key.clone());
                    Some((dir, name))
                })
        };
        let Some((dir, name)) = package else {
            schema.key = schema.name.clone();
            continue;
        };
        schema.key = format!("{name}/{}", schema.name);
        let folder = dir.join("migrations").join(&schema.name);
        schema.migrations = read(&folder)?;
        read_from.push((folder, schema.migrations.clone()));
        keys.push(schema.key.clone());
    }
    let schemas: Vec<Recorded> = (keys.iter().zip(&read_from))
        .map(|(key, (folder, migrations))| (key.as_str(), folder.as_path(), migrations))
        .collect();
    if let Some(shared) = one_record_for_two(&schemas) {
        eprintln!("hex: warning: {shared}");
    }
    Ok(read_from)
}

/// A schema's name in `hex_migrations`, the folder of its migrations, and
/// these: their names and their SQL.
type Recorded<'a> = (&'a str, &'a Path, &'a Vec<(String, String)>);

/// What to say of two packages of one name that both have a schema of one
/// name: a database keeps one record for the two, `<package>/<name>`, so of
/// two migrations of one name it runs the first and takes the other for
/// done. Two copies of one package, with the same files, may share it.
fn one_record_for_two(schemas: &[Recorded]) -> Option<String> {
    for (i, (key, folder, migrations)) in schemas.iter().enumerate() {
        for (_, other, theirs) in schemas[..i]
            .iter()
            .filter(|(k, f, _)| k == key && f != folder)
        {
            let clash = (migrations.iter())
                .find(|(name, sql)| theirs.iter().any(|(n, text)| n == name && text != sql));
            if let Some((name, _)) = clash {
                return Some(format!(
                    "`{}` and `{}` both have a migration `{name}`, and a database records both \
                     as `{key}`, by the name of the package: once one has run, `Query.migrate` \
                     takes the other for done; give one of the packages another `name` in its \
                     `hex.toml`, or each a database of its own",
                    other.display(),
                    folder.display(),
                ));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_packages_of_one_name_do_not_share_a_record_in_silence() {
        // Attack round 21: the second `Query.migrate` gave `Ok()` and ran
        // nothing, so its tables were not there.
        let one = vec![("0001_init".to_string(), "create table a".to_string())];
        let two = vec![("0001_init".to_string(), "create table b".to_string())];
        let named = vec![("0001_logs".to_string(), "create table b".to_string())];
        let said = |key: &str, migrations: &Vec<(String, String)>| {
            one_record_for_two(&[
                ("lib/main", Path::new("one/migrations/main"), &one),
                (key, Path::new("two/migrations/main"), migrations),
            ])
        };
        let text = said("lib/main", &two).unwrap();
        assert!(
            text.starts_with(
                "`one/migrations/main` and `two/migrations/main` both have a migration \
                 `0001_init`, and a database records both as `lib/main`"
            ),
            "{text}"
        );
        // Another package, two copies of one, and names of their own, which
        // `Query.migrate` tells apart.
        assert_eq!(said("other/main", &two), None);
        assert_eq!(said("lib/main", &one), None);
        assert_eq!(said("lib/main", &named), None);
    }
}
