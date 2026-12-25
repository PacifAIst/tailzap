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
    let target = env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    for name in PROGRAMS.map(|name| name.replace('-', "_")) {
        Bindgen::new()
            .input_path(
                target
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

/// The handshake server, with Cloudflare's own build tool.
fn server(root: &Path) -> Result {
    let tool = "worker-build";
    if Command::new(tool).arg("--version").output().is_err() {
        run(Command::new(env!("CARGO")).args(["install", "--quiet", tool]))?;
    }
    run(Command::new(tool)
        .arg("--release")
        .current_dir(root.join("crates").join(SERVER)))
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
