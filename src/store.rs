use crate::wire;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
    Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW},
};

#[derive(Serialize, Deserialize, Clone)]
pub struct Profile {
    pub public: [u8; 32],
    pub secret: [u8; 32],
    // Full public key (hex) -> display name at enrollment.
    pub trusted: BTreeMap<String, String>,
}

fn dpapi(input: &[u8], protect: bool) -> Result<Vec<u8>> {
    let source = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into()?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut result = CRYPT_INTEGER_BLOB::default();
    // DPAPI reads the input only during this call. The output is owned by
    // Windows until LocalFree. No machine scope: profiles follow the user.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &source,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        } else {
            CryptUnprotectData(
                &source,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let data = std::slice::from_raw_parts(result.pbData, result.cbData as usize).to_vec();
        LocalFree(result.pbData.cast::<c_void>());
        Ok(data)
    }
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
