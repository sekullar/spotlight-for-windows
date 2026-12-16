//! The index and the usage counts on disk. Index: compact binary (name, path, kind) and loaded in one read; the
//! search form is rebuilt while loading. The 1.x files (`index.json`, `usage.json`) can be imported once.

use crate::kind::Kind;
use crate::search::Item;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

#[derive(Serialize, Deserialize)]
struct Row {
    name: String,
    path: String,
    kind: Kind,
}

pub fn save_index(path: &Path, items: &[Item]) -> io::Result<()> {
    let rows: Vec<Row> = items.iter().map(|i| Row { name: i.name.clone(), path: i.path.clone(), kind: i.kind }).collect();
    let bytes = bincode::serialize(&rows).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)
}

pub fn load_index(path: &Path) -> io::Result<Vec<Item>> {
    let bytes = fs::read(path)?;
    let rows: Vec<Row> = bincode::deserialize(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(rows.into_iter().map(|r| Item::new(r.name, r.path, r.kind)).collect())
}

/// 1.x `index.json`: `[{"name":..,"path":..,"kind":"app"}, ...]`
pub fn import_index_json(path: &Path) -> io::Result<Vec<Item>> {
    #[derive(Deserialize)]
    struct J {
        name: String,
        path: String,
        kind: String,
    }
    let rows: Vec<J> = serde_json::from_slice(&fs::read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(rows.into_iter().map(|r| Item::new(r.name, r.path, Kind::parse(&r.kind))).collect())
}

/// 1.x `usage.json`: `{"C:\\path": 3, ...}`
pub fn import_usage_json(path: &Path) -> io::Result<HashMap<String, u32>> {
    serde_json::from_slice(&fs::read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn save_usage(path: &Path, usage: &HashMap<String, u32>) -> io::Result<()> {
    let bytes = bincode::serialize(usage).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    fs::write(path, bytes)
}

pub fn load_usage(path: &Path) -> io::Result<HashMap<String, u32>> {
    bincode::deserialize(&fs::read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}
