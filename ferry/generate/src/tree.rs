//! Reading the inputs and writing the generated tree.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ferry_rt::Json;

use crate::error::Error;

fn io(path: &Path, error: &std::io::Error) -> Error {
    Error::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    }
}

pub fn read_bytes(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(|error| io(path, &error))
}

/// A file as text. Bytes that are not UTF-8 become U+FFFD, as the first
/// implementation read them.
pub fn read_text(path: &Path) -> Result<String, Error> {
    Ok(String::from_utf8_lossy(&read_bytes(path)?).into_owned())
}

pub fn read_json(path: &Path) -> Result<Json, Error> {
    Json::parse(&read_bytes(path)?).map_err(|error| Error::Json {
        path: path.display().to_string(),
        message: error.to_string(),
    })
}

/// The runtime's source files by name, in name order.
pub fn read_runtime(dir: &Path) -> Result<Vec<(String, String)>, Error> {
    let src = dir.join("src");
    let mut names: Vec<String> = Vec::new();
    for entry in fs::read_dir(&src).map_err(|error| io(&src, &error))? {
        let entry = entry.map_err(|error| io(&src, &error))?;
        if let Some(name) = entry.file_name().to_str()
            && name.ends_with(".rs")
        {
            names.push(name.to_owned());
        }
    }
    names.sort();
    names
        .into_iter()
        .map(|name| Ok((name.clone(), read_text(&src.join(&name))?)))
        .collect()
}

pub fn write_file(path: &Path, text: &str) -> Result<(), Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| io(parent, &error))?;
    }
    fs::write(path, text).map_err(|error| io(path, &error))
}

/// Replace the generated tree at `out`, keeping only build products.
pub fn write_tree(out: &Path, files: &BTreeMap<String, String>) -> Result<(), Error> {
    if out.exists() {
        for entry in fs::read_dir(out).map_err(|error| io(out, &error))? {
            let entry = entry.map_err(|error| io(out, &error))?;
            let name = entry.file_name();
            if name == "target" || name == "Cargo.lock" {
                continue;
            }
            let path = entry.path();
            let kind = entry.file_type().map_err(|error| io(&path, &error))?;
            if kind.is_dir() {
                fs::remove_dir_all(&path).map_err(|error| io(&path, &error))?;
            } else {
                fs::remove_file(&path).map_err(|error| io(&path, &error))?;
            }
        }
    }
    for (path, text) in files {
        write_file(&out.join(path), text)?;
    }
    Ok(())
}
