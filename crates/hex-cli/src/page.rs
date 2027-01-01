//! The web page that `hex build` makes of a program for the browser, from
//! `[app]` in `hex.toml`: the folder `Hills.web`, with a page that loads the
//! files of the program and starts it, and what a phone wants to know before
//! it puts the page on its home screen (D495). Any web server can have it.

use std::path::Path;

use hex_types::manifest::{AppDecl, Orientation};
use serde_json::json;

use crate::app::{copy, escape, failed, App};
use crate::browser::url;

/// The page, with the name of each part between two `@`.
const PAGE: &str = include_str!("page.html");

/// How a page starts that `hex build` wrote.
pub(crate) const MARK: &str = "<!doctype html>\n<!-- Written by `hex build";

pub(crate) const INDEX: &str = "index.html";
const MANIFEST: &str = "app.webmanifest";
const ICON: &str = "icon.png";

/// Whether the folder `made` is one that an earlier build made.
pub(crate) fn is_page(made: &Path) -> bool {
    std::fs::read(made.join(INDEX)).is_ok_and(|page| page.starts_with(MARK.as_bytes()))
}

/// The file of the page that has the name `top`, if one has. Those of the
/// program `program` begin with its name.
pub(crate) fn taken(top: &str, program: &str) -> Option<String> {
    if let Some(name) = [INDEX, MANIFEST, ICON]
        .into_iter()
        .find(|n| n.eq_ignore_ascii_case(top))
    {
        return Some(name.to_string());
    }
    let lower = top.to_ascii_lowercase();
    let rest = lower.strip_prefix(&program.to_ascii_lowercase())?;
    let is_program = rest == ".wasm" || rest.starts_with('.') && rest.ends_with(".js");
    is_program.then(|| format!("{program}{rest}"))
}

/// Puts everything beside the program, which is there.
pub(crate) fn write(app: &App) -> Result<(), String> {
    let size = |path: &Path| {
        let data = std::fs::metadata(path).map_err(|e| failed("read", path, e))?;
        Ok::<_, String>(data.len())
    };
    let mut sizes = serde_json::Map::new();
    for (path, source) in &app.files {
        copy(source, &app.made.join(path))?;
        // As the program names it, also when it was built on Windows.
        let name: Vec<_> = (path.components())
            .map(|part| part.as_os_str().to_string_lossy())
            .collect();
        sizes.insert(name.join("/"), size(source)?.into());
    }
    if let Some(icon) = &app.icon {
        copy(icon, &app.made.join(ICON))?;
    }
    let wasm = app.binary();
    let page = page(app.decl, app.program, &sizes.into(), size(&wasm)?);
    for (name, text) in [(INDEX, page), (MANIFEST, manifest(app.decl))] {
        let path = app.made.join(name);
        std::fs::write(&path, text).map_err(|e| failed("write", &path, e))?;
    }
    Ok(())
}

/// The way the page is held, as browsers call it.
fn way(decl: &AppDecl) -> Option<&'static str> {
    decl.orientation.map(|way| match way {
        Orientation::Portrait => "portrait",
        Orientation::Landscape => "landscape",
    })
}

fn page(decl: &AppDecl, program: &str, sizes: &serde_json::Value, size: u64) -> String {
    let icon = match decl.icon {
        Some(_) => format!(
            "<link rel=\"icon\" href=\"{ICON}\">\n<link rel=\"apple-touch-icon\" href=\"{ICON}\">\n"
        ),
        // Else a browser asks the server for one.
        None => "<link rel=\"icon\" href=\"data:,\">\n".to_string(),
    };
    // On a phone that is held the other way: a sign to turn it.
    let held = match decl.orientation {
        Some(way) => format!(
            "@media (orientation: {}) and (hover: none) and (pointer: coarse) {{\n  \
             body::after {{ content: \"\\21BB\"; position: fixed; inset: 0; z-index: 1; display: \
             grid; place-content: center; background: #000; font-size: 6rem; }}\n}}\n",
            match way {
                Orientation::Portrait => "landscape",
                Orientation::Landscape => "portrait",
            }
        ),
        None => String::new(),
    };
    // A name with `</script>` in it must not end the script.
    let in_script = |value: &serde_json::Value| value.to_string().replace('<', "\\u003c");
    PAGE.replace("@TITLE@", &escape(&decl.name))
        .replace("@ICON@", &icon)
        .replace("@HELD@", &held)
        .replace("@SIZE@", &size.to_string())
        .replace("@WAY@", &in_script(&json!(way(decl))))
        .replace("@PROGRAM@", &url(&format!("{program}.js")))
        .replace("@FILES@", &in_script(sizes))
}

/// What a phone is told that puts the page on its home screen.
fn manifest(decl: &AppDecl) -> String {
    let mut manifest = json!({
        "name": decl.name,
        "short_name": decl.name,
        "start_url": ".",
        // One that is held one way has the screen to itself, as on iOS.
        "display": if decl.orientation.is_some() { "fullscreen" } else { "standalone" },
        "background_color": "#000000",
        "theme_color": "#000000",
    });
    if let Some(way) = way(decl) {
        manifest["orientation"] = way.into();
    }
    if decl.icon.is_some() {
        manifest["icons"] = json!([{ "src": ICON, "sizes": "1024x1024", "type": "image/png" }]);
    }
    format!("{manifest:#}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decl(name: &str) -> AppDecl {
        AppDecl {
            id: "sh.hex.hills".to_string(),
            name: name.to_string(),
            icon: None,
            orientation: None,
            files: Vec::new(),
            version: "0.1.0".to_string(),
        }
    }

    #[test]
    fn what_a_browser_is_told() {
        let plain = decl("Hills");
        let held = AppDecl {
            icon: Some("icon.png".to_string()),
            orientation: Some(Orientation::Portrait),
            ..decl("Rock & <Roll>")
        };
        let sizes = json!({ "a</script>.png": 12 });
        let pages = [(&plain, json!({})), (&held, sizes)].map(|(decl, sizes)| {
            let page = page(decl, "my hills", &sizes, 7);
            assert!(page.starts_with(MARK));
            let code = page.find("const loading").expect("the code");
            let (_, rest) = page.split_once("import(").expect("the program");
            let program = rest.split(')').next().unwrap_or_default();
            format!("{}\n{program}\n{}", &page[..code], manifest(decl))
        });
        insta::assert_snapshot!(pages.join("\n"));
    }

    #[test]
    fn the_names_of_its_own_files() {
        let taken = |top: &str| taken(top, "hills");
        assert_eq!(taken("Index.html").as_deref(), Some("index.html"));
        assert_eq!(taken("hills.wasm").as_deref(), Some("hills.wasm"));
        assert_eq!(taken("Hills.game.js").as_deref(), Some("hills.game.js"));
        assert_eq!(taken("hills"), None);
        assert_eq!(taken("hills.png"), None);
        assert_eq!(taken("images"), None);
    }
}
