//! `fel-spec.lock` records what each generated module was built from.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The spec file name.
    pub spec: String,
    pub spec_sha256: String,
    pub prompt_sha256: String,
    /// The version of the checks that the module passed. Empty in older lockfiles.
    #[serde(default)]
    pub verifier_sha256: String,
    pub target: String,
    /// The model name that was asked for, which may be an alias.
    pub requested_model: String,
    /// The full ID of the model that answered. Later builds ask for this one.
    pub model: String,
    pub code_sha256: String,
}

/// Entries by function name. A sorted map keeps the file stable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lock {
    version: u32,
    pub specs: BTreeMap<String, Entry>,
}

impl Lock {
    pub fn read(path: &Path) -> Result<Lock, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Lock {
                    version: VERSION,
                    specs: BTreeMap::new(),
                })
            }
            Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
        };
        let lock: Lock = serde_json::from_str(&text)
            .map_err(|e| format!("{} is not a valid lockfile: {e}", path.display()))?;
        if lock.version != VERSION {
            return Err(format!(
                "{} has version {}, but this `fel` supports version {VERSION}",
                path.display(),
                lock.version
            ));
        }
        Ok(lock)
    }

    pub fn text(&self) -> String {
        let json = serde_json::to_string_pretty(self).expect("a lock is always valid JSON");
        format!("{json}\n")
    }
}

/// Hashes text with `\n` line endings, so that a Windows checkout gives the same value.
pub(crate) fn sha256(text: &str) -> String {
    let digest = Sha256::digest(text.replace("\r\n", "\n"));
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
