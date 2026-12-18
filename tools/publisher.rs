//! Local release tool. Never distribute the private key or this utility to the class.
#[path = "../src/dpapi.rs"]
mod dpapi;
#[path = "../src/spec.rs"]
mod spec;
use anyhow::{Context, Result, bail, ensure};
use ed25519_dalek::{Signer, SigningKey};
use spec::{Asset, Release, Signed};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn main() -> Result<()> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA")?)
        .join("DirizherPublisher");
    let key = dir.join("release-v1.dpapi");
    let public = PathBuf::from("src/release-public.hex");
    let cmd = std::env::args().nth(1).unwrap_or_default();
    if cmd == "init" {
        ensure!(
            !public.try_exists()? && !key.try_exists()?,
            "Release key already exists"
        );
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).map_err(|_| anyhow::anyhow!("No OS randomness"))?;
        let signing = SigningKey::from_bytes(&seed);
        let sealed = dpapi::dpapi(&seed, true)?;
        fs::create_dir_all(&dir)?;
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(key)?;
        f.write_all(&sealed)?;
        f.sync_all()?;
        fs::write(
            public,
            hex::encode(signing.verifying_key().to_bytes()) + "\n",
        )?;
        println!("Saved signing key in the Windows user profile");
        return Ok(());
    }
    if cmd != "sign" {
        bail!("Usage: publisher sign")
    }
    let secret: [u8; 32] = dpapi::dpapi(&fs::read(key).context("No local signing key")?, false)?
        .as_slice()
        .try_into()?;
    let signing = SigningKey::from_bytes(&secret);
    ensure!(
        hex::encode(signing.verifying_key().to_bytes()) == fs::read_to_string(public)?.trim(),
        "Release key mismatch"
    );
    let dist = PathBuf::from("dist");
    let version = env!("CARGO_PKG_VERSION");
    let asset = |role: &str| -> Result<Asset> {
        let data = fs::read(dist.join(spec::archive(role, version)))?;
        ensure!(
            (1..=spec::LIMIT).contains(&data.len()),
            "Unexpected ZIP size"
        );
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&data))?;
        let exe = fs::read(dist.join(role).join(format!("{role}.exe")))?;
        let mut actual = vec![];
        std::io::Read::read_to_end(&mut zip.by_name(&format!("{role}.exe"))?, &mut actual)?;
        ensure!(
            actual == exe && exe.starts_with(b"MZ"),
            "ZIP does not match local build"
        );
        Ok(Asset::from_bytes(&data))
    };
    let release = Release {
        product: spec::PRODUCT.into(),
        version: version.into(),
        teacher: asset("teacher")?,
        student: asset("student")?,
    };
    let signature = hex::encode(signing.sign(&serde_json::to_vec(&release)?).to_bytes());
    fs::write(
        dist.join(spec::MANIFEST),
        serde_json::to_vec_pretty(&Signed { release, signature })?,
    )?;
    println!("Signed Dirizher {version} for both roles");
    Ok(())
}
