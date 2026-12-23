//! A Trade Republic export that the owner hands to an agent.
use momoni_services::import;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportFile {
    /// Full path of the CSV file on this Mac, such as "/Users/ana/Downloads/export.csv".
    path: String,
}

/// Agents cannot read the shares at Trade Republic, so this only says that
/// there are new ones.
#[derive(Serialize, JsonSchema)]
pub struct Imported {
    /// Payments that Momoni did not have yet. 0 when the file has nothing new.
    new_payments: usize,
    /// It brought purchases or sales of shares that Momoni did not have yet.
    new_trades: bool,
    first_import: bool,
}

pub fn import(dir: &Path, file: &ExportFile) -> Result<Imported, String> {
    let path = Path::new(&file.path);
    if !path.is_absolute() {
        return Err("Pass the full path of the file, starting with “/”.".into());
    }
    let done = import::shared(dir, path)?;
    Ok(Imported {
        new_payments: done.new,
        new_trades: done.shares,
        first_import: done.first,
    })
}
