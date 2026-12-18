use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const PRODUCT: &str = "dirizher/windows-x64/1";
pub const LIMIT: usize = 32 * 1024 * 1024;
pub const MANIFEST: &str = "dirizher-update-v1.json";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub size: usize,
    pub sha256: String,
}
impl Asset {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self {
            size: bytes.len(),
            sha256: hex::encode(Sha256::digest(bytes)),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub product: String,
    pub version: String,
    pub teacher: Asset,
    pub student: Asset,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Signed {
    pub release: Release,
    pub signature: String,
}
pub fn archive(role: &str, version: &str) -> String {
    format!("dirizher-{role}-{version}-win64.zip")
}
