use crate::dpapi::dpapi;
use crate::wire;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

#[derive(Serialize, Deserialize, Clone)]
pub struct Layout {
    pub cols: usize,
    pub rows: usize,
    pub slots: Vec<Option<String>>,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Profile {
    #[serde(default)]
    pub last_teacher: Option<std::net::Ipv4Addr>,
    #[serde(default)]
    pub layout: Option<Layout>,
    #[serde(default)]
    pub policies: BTreeMap<String, crate::rules::Policy>,
    #[serde(default)]
    pub sites: BTreeMap<String, std::collections::BTreeSet<String>>,
    #[serde(default)]
    pub enforced: BTreeMap<String, std::collections::BTreeSet<String>>,
    #[serde(default)]
    pub restrictions: BTreeMap<String, std::collections::BTreeSet<String>>,
    #[serde(default)]
    pub startup: Option<bool>,
    #[serde(default)]
    pub pin_verifier: Option<String>,
    pub public: [u8; 32],
    pub secret: [u8; 32],
    // Full public key (hex) -> display name at enrollment.
    pub trusted: BTreeMap<String, String>,
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

impl Profile {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let path = Self::path(dir);
        if path.try_exists()? {
            let bytes = fs::read(path)?;
            let profile: Self = serde_json::from_slice(
                &dpapi(&bytes, false)
                    .context("Не удалось открыть ключи Windows для этого пользователя")?,
            )?;
            ensure!(
                profile.trusted.keys().all(|key| wire::key(key).is_ok()),
                "Повреждён список подключений"
            );
            return Ok(profile);
        }
        let pair = wire::builder()?.generate_keypair()?;
        let profile = Self {
            last_teacher: None,
            layout: None,
            policies: Default::default(),
            sites: Default::default(),
            enforced: Default::default(),
            restrictions: Default::default(),
            startup: None,
            pin_verifier: None,
            public: pair.public.as_slice().try_into()?,
            secret: pair.private.as_slice().try_into()?,
            trusted: BTreeMap::new(),
        };
        profile.save(dir)?;
        Ok(profile)
    }
    fn path(dir: &Path) -> PathBuf {
        dir.join("profile-v1.dat")
    }
    pub fn save(&self, dir: &Path) -> Result<()> {
        let dest = Self::path(dir);
        let temp = dest.with_extension("tmp");
        let bytes = dpapi(&serde_json::to_vec(self)?, true)?;
        fs::write(&temp, bytes)?;
        // Both absolute paths are UTF-16, NUL-terminated and on one volume.
        let ok = unsafe {
            MoveFileExW(
                wide(&temp).as_ptr(),
                wide(&dest).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(())
    }
}
