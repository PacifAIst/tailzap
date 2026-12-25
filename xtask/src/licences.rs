// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The licences of the libraries inside our programs. Almost all of them ask for one thing: that they are
//! named wherever the program goes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::{env, fs};

use serde_json::Value;

use crate::{Result, TARGET};

const START: &str = "\
tailzap is Copyright (C) 2026 Manuel Herrador Muñoz, and free software under the AGPL-3.0. The source code is at
https://github.com/PacifAIst/tailzap

It contains parts by other people. The fonts have their licence in fonts/LICENSE.txt, and the networks for the
camera picture in networks/LICENSE, which is also the text of the Apache License 2.0. The programs contain the
standard library of Rust, by the Rust Project Contributors (MIT OR Apache-2.0), and the libraries below.
";

/// For the few libraries that only name this licence.
const MIT: &str = "\
Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the \"Software\"), to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
";

/// Files with one of these names say who may do what with a library.
const NAMES: [&str; 5] = ["LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE"];

/// Writes the names, the authors and the licences of all libraries that these packages contain.
pub fn write(root: &Path, programs: &[&str], file: &Path) -> Result {
    let told = Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["metadata", "--format-version", "1", "--filter-platform"])
        .arg(TARGET)
        .output()?;
    let all: Value = serde_json::from_slice(&told.stdout)?;
    fs::write(file, list(&all, programs)?)?;
    Ok(())
}

fn list(all: &Value, programs: &[&str]) -> Result<String> {
    // Libraries that share a text share a paragraph.
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for package in inside(all, programs) {
        let word = |name: &str| package[name].as_str().unwrap_or_default();
        let mut title = format!("{} {}, {}", word("name"), word("version"), word("license"));
        let authors: Vec<&str> = package["authors"]
            .as_array()
            .map(|names| names.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if !authors.is_empty() {
            write!(title, "\n    by {}", authors.join(", "))?;
        }
        if !word("repository").is_empty() {
            write!(title, "\n    {}", word("repository"))?;
        }
        let folder = Path::new(word("manifest_path")).parent();
        let mut text = folder.map(text).transpose()?.unwrap_or_default();
        if text.is_empty() && word("license") == "MIT" {
            text = format!("Copyright (c) the authors named above\n\n{MIT}");
        }
        texts.entry(text).or_default().push(title);
    }
    let line = "-".repeat(100);
    let mut out = START.to_owned();
    for (text, titles) in texts {
        write!(out, "\n{line}\n\n{}\n\n{text}", titles.join("\n"))?;
    }
    Ok(out)
}

/// The things in a list, if it is one.
fn each(list: &Value) -> impl Iterator<Item = &Value> {
    list.as_array().into_iter().flatten()
}

/// The packages by other people that end up in the programs. Tools that only help to build don't.
fn inside<'a>(all: &'a Value, programs: &[&str]) -> Vec<&'a Value> {
    let by_id = |list: &'a Value| -> BTreeMap<&'a str, &'a Value> {
        each(list)
            .filter_map(|one| Some((one["id"].as_str()?, one)))
            .collect()
    };
    let (packages, nodes) = (by_id(&all["packages"]), by_id(&all["resolve"]["nodes"]));
    let is_tool = |id: &str| {
        each(&packages[id]["targets"])
            .flat_map(|target| each(&target["kind"]))
            .any(|kind| kind == "proc-macro")
    };
    let is_ours = |id: &str| packages[id]["source"].is_null();

    let mut open: Vec<&str> = packages
        .iter()
        .filter(|(id, one)| is_ours(id) && programs.iter().any(|name| one["name"] == *name))
        .map(|(id, _)| *id)
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(id) = open.pop() {
        if is_tool(id) || !seen.insert(id) {
            continue;
        }
        for library in nodes
            .get(id)
            .into_iter()
            .flat_map(|node| each(&node["deps"]))
        {
            if each(&library["dep_kinds"]).any(|kind| kind["kind"].is_null()) {
                open.extend(library["pkg"].as_str());
            }
        }
    }
    seen.into_iter()
        .filter(|id| !is_ours(id))
        .map(|id| packages[id])
        .collect()
}

/// What the files of a library say about its licence. If it leaves the choice, we take the MIT licence.
fn text(folder: &Path) -> Result<String> {
    let mut files = Vec::new();
    for file in fs::read_dir(folder)? {
        let file = file?.path();
        let name = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_uppercase();
        if file.is_file() && NAMES.iter().any(|start| name.starts_with(start)) {
            files.push((name, file));
        }
    }
    if files.iter().any(|(name, _)| name.contains("MIT")) {
        files.retain(|(name, _)| !name.contains("APACHE") && !name.contains("ZLIB"));
    }
    files.sort();
    let mut text = String::new();
    for (_, file) in files {
        let content = String::from_utf8_lossy(&fs::read(file)?).replace('\r', "");
        writeln!(text, "{}", content.trim_end())?;
    }
    Ok(text)
}
