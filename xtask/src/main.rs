// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Builds tailzap. `cargo xtask web` makes the page in `dist`, `cargo xtask server` the handshake
//! server, and `cargo xtask build` both. `cargo xtask pack` also puts everything into `ready`, a
//! folder that can go online without Rust.

mod licences;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use wasm_bindgen_cli_support::Bindgen;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

const TARGET: &str = "wasm32-unknown-unknown";

/// What Rust programs use, and every browser that can encrypt frames understands.
const FEATURES: [&str; 6] = [
    "--enable-bulk-memory",
    "--enable-multivalue",
    "--enable-mutable-globals",
    "--enable-nontrapping-float-to-int",
    "--enable-reference-types",
    "--enable-sign-ext",
];

fn main() -> Result {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("no project folder")?;
    match env::args().nth(1).as_deref() {
        Some("web") => web(root),
        Some("server") => server(root),
        Some("build") => web(root).and_then(|()| server(root)),
        Some("pack") => web(root)
            .and_then(|()| server(root))
            .and_then(|()| pack(root)),
        _ => Err("use: cargo xtask web | server | build | pack".into()),
    }
}

/// The programs of the page: the page itself, the worker that holds the keys, the worker that looks at
/// the camera picture, and the voices.
const PROGRAMS: [&str; 4] = ["tz-web", "tz-cipher", "tz-face", "tz-voice"];

/// The handshake server. It isn't a part of the page, but goes online together with it.
const SERVER: &str = "tz-signal";

/// The page: everything in `web`, the programs, and the networks for the camera picture.
fn web(root: &Path) -> Result {
    let dist = root.join("dist");
    if dist.exists() {
        fs::remove_dir_all(&dist)?;
    }
    copy(&root.join("web"), &dist)?;
    copy(&root.join("crates/tz-face/models"), &dist.join("networks"))?;
    let all: Vec<&str> = PROGRAMS.into_iter().chain([SERVER]).collect();
    licences::write(root, &all, &dist.join("licences.txt"))?;
    run(Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["build", "--release", "--target", TARGET])
        .args(PROGRAMS.iter().flat_map(|name| ["-p", name])))?;
    for name in PROGRAMS.map(|name| name.replace('-', "_")) {
        Bindgen::new()
            .input_path(
                target(root)
                    .join(TARGET)
                    .join("release")
                    .join(&name)
                    .with_extension("wasm"),
            )
            .web(true)?
            .omit_default_module_path(false)
            .typescript(false)
            .remove_name_section(true)
            .remove_producers_section(true)
            .generate(&dist)?;
        let program = dist.join(format!("{name}_bg.wasm"));
        // Makes the program smaller. Everything works without it too.
        let done = Command::new("wasm-opt")
            .args(["-O3", "-o"])
            .args([&program, &program])
            .args(FEATURES)
            // Only this one works with vectors. Browsers without them can still make calls.
            .args((name == "tz_face").then_some("--enable-simd"))
            .status();
        let size = fs::metadata(&program)?.len() / 1024;
        let how = if done.is_ok_and(|status| status.success()) {
            ""
        } else {
            ", without wasm-opt"
        };
        println!("{}: {size} KB{how}", program.display());
    }
    Ok(())
}

/// The version of Cloudflare's build tool that belongs to the library `worker` in `Cargo.lock`. Newer ones
/// refuse to build with an older library.
const WORKER_BUILD: &str = "0.9.0";

/// The handshake server, with Cloudflare's own build tool. If it isn't on this computer in the right
/// version, it is installed into the folder `target`, where it doesn't get in the way of anything else.
fn server(root: &Path) -> Result {
    let fits = |tool: &Path| {
        let said = Command::new(tool).arg("--version").output();
        let said = said.map(|said| String::from_utf8_lossy(&said.stdout).into_owned());
        said.is_ok_and(|said| said.split_whitespace().last() == Some(WORKER_BUILD))
    };
    let mut tool = PathBuf::from("worker-build");
    if !fits(&tool) {
        let folder = target(root).join("tools");
        tool = folder
            .join("bin")
            .join(format!("worker-build{}", env::consts::EXE_SUFFIX));
        if !fits(&tool) {
            run(Command::new(env!("CARGO"))
                .args(["install", "--quiet", "--locked", "worker-build"])
                .args(["--version", WORKER_BUILD, "--root"])
                .arg(&folder))?;
        }
    }
    run(Command::new(tool)
        .arg("--release")
        .current_dir(root.join("crates").join(SERVER)))
}

/// Where cargo puts what it builds.
fn target(root: &Path) -> PathBuf {
    env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from)
}

/// Everything that Cloudflare needs, already built.
fn pack(root: &Path) -> Result {
    let ready = root.join("ready");
    if ready.exists() {
        fs::remove_dir_all(&ready)?;
    }
    copy(&root.join("dist"), &ready.join("page"))?;
    fs::create_dir_all(ready.join("server"))?;
    for name in ["index.js", "index_bg.wasm"] {
        fs::copy(
            root.join("crates/tz-signal/build").join(name),
            ready.join("server").join(name),
        )?;
    }
    let settings = fs::read_to_string(root.join("wrangler.toml"))?
        .replace("crates/tz-signal/build/", "server/")
        .replace("directory = \"dist\"", "directory = \"page\"")
        .replace("[build]\ncommand = \"cargo xtask build\"\n\n", "");
    fs::write(ready.join("wrangler.toml"), settings)?;
    fs::copy(root.join("xtask/START.txt"), ready.join("START.txt"))?;
    println!("{}", ready.display());
    Ok(())
}

fn run(command: &mut Command) -> Result {
    let status = command
        .status()
        .map_err(|error| format!("{command:?}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?} failed").into())
    }
}

fn copy(from: &Path, to: &Path) -> Result {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kinds of files that have a place for a few words. The others are named in the file NOTICE.
    const KINDS: [&str; 13] = [
        "css", "html", "java", "js", "md", "mjs", "py", "rs", "sh", "svg", "toml", "xml", "yml",
    ];

    #[test]
    fn the_build_tool_belongs_to_the_library() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let lock = fs::read_to_string(root.join("Cargo.lock")).unwrap();
        let (_, library) = lock.split_once("name = \"worker\"\nversion = \"").unwrap();
        assert!(
            library.starts_with(WORKER_BUILD),
            "please change WORKER_BUILD too"
        );
    }

    #[test]
    fn every_file_names_its_author_and_its_licence() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let listed = Command::new("git")
            .args(["ls-files", "--cached", "--others", "--exclude-standard"])
            .current_dir(root)
            .output();
        let Some(listed) = listed.ok().filter(|listed| listed.status.success()) else {
            return eprintln!("this copy of the project has no history, so nobody knows its files");
        };
        let listed = String::from_utf8(listed.stdout).unwrap();
        let mut count = 0;
        for name in listed.lines() {
            let kind = name.rsplit('.').next().unwrap_or_default();
            // The template is a form that other people fill in.
            let file = root.join(name);
            if !KINDS.contains(&kind)
                || name.ends_with("pull_request_template.md")
                || name.starts_with("web/play/")
                || !file.exists()
            {
                continue;
            }
            let text = fs::read_to_string(file).unwrap();
            let top: String = text.lines().take(5).collect::<Vec<_>>().join("\n");
            assert!(
                top.contains("Copyright (C) 2026 Manuel Herrador Muñoz"),
                "{name} names no author"
            );
            assert!(
                top.contains("SPDX-License-Identifier: AGPL-3.0-only"),
                "{name} names no licence"
            );
            count += 1;
        }
        assert!(count > 150, "only {count} files");
    }
}
