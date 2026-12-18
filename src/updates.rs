use crate::{
    Role,
    model::Shared,
    spec::{self, Asset, Signed},
};
use anyhow::{Context, Result, bail, ensure};
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use std::{fs, thread};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const RELEASES: &str = "https://api.github.com/repos/jackalopeweb/dirizher/releases?per_page=30";
const BASE: &str = "https://github.com/jackalopeweb/dirizher/releases/download";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const PUBLIC: &str = include_str!("release-public.hex");
const CACHE: &str = "class-update-v1.bin";
const MAX_MANIFEST: usize = 1600;

#[derive(Default, Serialize)]
pub struct Updates {
    pub info: String,
    pub busy: bool,
    #[serde(skip)]
    pub changing: bool,
    pub available: Option<String>,
    pub can_install: bool,
    pub scheduled: Option<String>,
    #[serde(skip)]
    pub latest: Option<Signed>,
    #[serde(skip)]
    pub class: Option<Arc<Package>>,
}
pub struct Package {
    pub signed: Signed,
    pub zip: Vec<u8>,
}
#[derive(Clone, Copy)]
pub enum Job {
    Startup,
    Check,
    Teacher,
    Class,
    Stop,
}

fn stable(text: &str) -> Result<Version> {
    let version = Version::parse(text)?;
    ensure!(
        version.pre.is_empty() && version.build.is_empty() && version.to_string() == text,
        "Неверная версия"
    );
    Ok(version)
}
fn verify_with(signed: &Signed, key: &VerifyingKey) -> Result<Version> {
    let release = &signed.release;
    ensure!(release.product == spec::PRODUCT, "Другой продукт");
    let sig = Signature::from_slice(&hex::decode(&signed.signature)?)?;
    key.verify_strict(&serde_json::to_vec(release)?, &sig)
        .context("Подпись выпуска не совпала")?;
    for asset in [&release.teacher, &release.student] {
        ensure!(
            (1..=spec::LIMIT).contains(&asset.size)
                && asset.sha256.len() == 64
                && hex::decode(&asset.sha256).is_ok(),
            "Неверный размер или хеш"
        );
    }
    stable(&release.version)
}
fn verify(signed: &Signed) -> Result<Version> {
    let bytes: [u8; 32] = hex::decode(PUBLIC.trim())?.as_slice().try_into()?;
    verify_with(signed, &VerifyingKey::from_bytes(&bytes)?)
}
pub fn require_upgrade(signed: &Signed) -> Result<()> {
    ensure!(
        verify(signed)? > stable(CURRENT)?,
        "Эта версия уже установлена или устарела"
    );
    Ok(())
}
pub fn older(v: &str, target: &str) -> bool {
    matches!((stable(v),stable(target)),(Ok(a),Ok(b)) if a<b)
}
fn asset_matches(bytes: &[u8], asset: &Asset) -> Result<()> {
    ensure!(
        bytes.len() == asset.size && Asset::from_bytes(bytes).sha256 == asset.sha256,
        "Содержимое архива не совпало с подписью"
    );
    Ok(())
}
fn role_text(role: Role) -> &'static str {
    if role == Role::Teacher {
        "teacher"
    } else {
        "student"
    }
}
impl Package {
    pub fn validate(&self, role: Role) -> Result<()> {
        verify(&self.signed)?;
        let r = &self.signed.release;
        asset_matches(
            &self.zip,
            match role {
                Role::Teacher => &r.teacher,
                Role::Student => &r.student,
            },
        )
    }
    fn executable(&self, role: Role) -> Result<Vec<u8>> {
        self.validate(role)?;
        let mut archive = zip::ZipArchive::new(Cursor::new(&self.zip))?;
        let name = format!("{}.exe", role_text(role));
        // Never extract arbitrary paths. Only this role's expected binary is read.
        let mut exe = vec![];
        archive
            .by_name(&name)?
            .take(spec::LIMIT as u64 + 1)
            .read_to_end(&mut exe)?;
        ensure!(
            exe.starts_with(b"MZ") && exe.len() <= spec::LIMIT,
            "Неверный файл программы"
        );
        Ok(exe)
    }
    fn save_class(&self, dir: &Path) -> Result<()> {
        self.validate(Role::Student)?;
        let manifest = serde_json::to_vec(&self.signed)?;
        ensure!(manifest.len() <= MAX_MANIFEST, "Слишком большой манифест");
        let temp = dir.join("class-update-v1.tmp");
        let mut file = fs::File::create(&temp)?;
        file.write_all(&(manifest.len() as u16).to_be_bytes())?;
        file.write_all(&manifest)?;
        file.write_all(&self.zip)?;
        file.sync_all()?;
        drop(file);
        fs::rename(temp, dir.join(CACHE))?;
        Ok(())
    }
    fn load_class(dir: &Path) -> Result<Self> {
        let mut file = fs::File::open(dir.join(CACHE))?;
        let mut size = [0; 2];
        file.read_exact(&mut size)?;
        let n = u16::from_be_bytes(size) as usize;
        ensure!(n <= MAX_MANIFEST, "Размер манифеста");
        let mut raw = vec![0; n];
        file.read_exact(&mut raw)?;
        let signed: Signed = serde_json::from_slice(&raw)?;
        verify(&signed)?;
        let mut zip = vec![];
        file.take(spec::LIMIT as u64 + 1).read_to_end(&mut zip)?;
        let package = Self { signed, zip };
        package.validate(Role::Student)?;
        Ok(package)
    }
}

fn download(url: &str, max: usize) -> Result<Vec<u8>> {
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(90)))
        .timeout_connect(Some(Duration::from_secs(12)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .new_agent();
    let mut res = agent
        .get(url)
        .header("User-Agent", "Dirizher-Classroom")
        .call()
        .context("Нет ответа от GitHub")?;
    let mut bytes = vec![];
    res.body_mut()
        .as_reader()
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= max, "Превышен размер файла");
    Ok(bytes)
}
#[derive(Deserialize)]
struct GitRelease {
    tag_name: String,
    draft: bool,
    assets: Vec<GitAsset>,
}
#[derive(Deserialize)]
struct GitAsset {
    name: String,
}

fn latest() -> Result<Option<Signed>> {
    let body = download(RELEASES, 2 * 1024 * 1024)?;
    let tags: Vec<GitRelease> = serde_json::from_slice(&body)?;
    let next = tags
        .iter()
        .filter(|r| !r.draft && r.assets.iter().any(|a| a.name == spec::MANIFEST))
        .filter_map(|r| stable(r.tag_name.strip_prefix('v')?).ok())
        .max();
    let Some(next) = next else { return Ok(None) };
    let bytes = download(&format!("{BASE}/v{next}/{}", spec::MANIFEST), MAX_MANIFEST)?;
    let signed: Signed = serde_json::from_slice(&bytes)?;
    ensure!(verify(&signed)? == next, "Версия выпуска не совпала");
    Ok(Some(signed))
}

fn fetch(signed: Signed, role: Role) -> Result<Package> {
    verify(&signed)?;
    let v = &signed.release.version;
    let filename = spec::archive(role_text(role), v);
    let zip = download(&format!("{BASE}/v{v}/{filename}"), spec::LIMIT)?;
    let p = Package { signed, zip };
    p.validate(role)?;
    Ok(p)
}

fn publish_class(shared: &Shared, p: Package) {
    let mut s = shared.lock().unwrap();
    s.updates.scheduled = Some(p.signed.release.version.clone());
    s.updates.class = Some(Arc::new(p));
}
pub fn request(shared: &Shared, job: Job) {
    {
        let mut s = shared.lock().unwrap();
        if s.role != Role::Teacher || s.updates.busy {
            return;
        }
        s.updates.busy = true;
        s.updates.changing = matches!(job, Job::Class | Job::Teacher | Job::Stop);
        s.updates.info = match job {
            Job::Check | Job::Startup => "Проверяю GitHub…",
            Job::Teacher => "Скачиваю обновление педагога…",
            Job::Class => "Готовлю обновление класса…",
            Job::Stop => "Останавливаю раздачу…",
        }
        .into();
    }
    let shared = shared.clone();
    thread::spawn(move || {
        let result = work(&shared, job);
        let mut s = shared.lock().unwrap();
        s.updates.busy = false;
        s.updates.changing = false;
        s.updates.info = match result {
            Ok(text) => text,
            Err(e) => format!("Не удалось обновить. {e}"),
        };
    });
}
fn work(shared: &Shared, job: Job) -> Result<String> {
    let dir = shared.lock().unwrap().dir.clone();
    if matches!(job, Job::Startup) && dir.join(CACHE).try_exists()? {
        match Package::load_class(&dir) {
            Ok(p) => publish_class(shared, p),
            Err(_) => {
                shared.lock().unwrap().notice =
                    "Пакет класса повреждён. Запусти обновление класса заново.".into()
            }
        }
    }
    match job {
        Job::Startup | Job::Check => {
            let signed = latest()?;
            let mut s = shared.lock().unwrap();
            let u = &mut s.updates;
            u.available = signed.as_ref().map(|m| m.release.version.clone());
            u.can_install = u.available.as_deref().is_some_and(|v| older(CURRENT, v));
            u.latest = signed;
            if u.can_install {
                Ok(format!(
                    "Доступна версия {}",
                    u.available.as_deref().unwrap()
                ))
            } else {
                Ok("Установлена последняя версия".into())
            }
        }
        Job::Stop => {
            if dir.join(CACHE).try_exists()? {
                fs::remove_file(dir.join(CACHE))?;
            }
            let mut s = shared.lock().unwrap();
            s.updates.class = None;
            s.updates.scheduled = None;
            Ok("Новые отправки остановлены".into())
        }
        Job::Class | Job::Teacher => {
            let signed = shared
                .lock()
                .unwrap()
                .updates
                .latest
                .clone()
                .context("Сначала проверь обновления")?;
            if matches!(job, Job::Class) {
                let package = fetch(signed, Role::Student)?;
                package.save_class(&dir)?;
                publish_class(shared, package);
                Ok("Раздача включена. Ожидаю подключения ПК.".into())
            } else {
                require_upgrade(&signed)?;
                let package = fetch(signed, Role::Teacher)?;
                install(&package, Role::Teacher)?;
                bail!("Установка прервалась")
            }
        }
    }
}

// Replace only the executable running in this user's directory. Keep its previous
// version until the next successful update. No service, shell or elevation.
pub fn install(package: &Package, role: Role) -> Result<()> {
    require_upgrade(&package.signed)?;
    let bytes = package.executable(role)?;
    let target = std::env::current_exe()?;
    let dir = target.parent().context("Нет папки приложения")?;
    let next = target.with_extension("exe.dirizher-new");
    let previous = target.with_extension("exe.dirizher-old");
    let mut file = fs::File::create(&next).context("Нет прав на запись в папку приложения")?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    ensure!(fs::read(&next)? == bytes, "Сбой записи программы");
    fs::rename(&target, &previous).context("Windows не разрешила заменить текущую программу")?;
    if let Err(e) = fs::rename(&next, &target) {
        fs::rename(&previous, &target).context("Верни предыдущий файл из .dirizher-old")?;
        return Err(e.into());
    }
    if let Err(e) = std::process::Command::new(&target)
        .current_dir(dir)
        .arg("--updated")
        .spawn()
    {
        fs::rename(&previous, &target).context("Не удалось вернуть предыдущую версию")?;
        return Err(e.into());
    }
    std::process::exit(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn checks_signature_role_hash_and_version() {
        let key = SigningKey::from_bytes(&[11; 32]);
        let release = spec::Release {
            product: spec::PRODUCT.into(),
            version: "0.3.0".into(),
            teacher: Asset::from_bytes(b"teacher"),
            student: Asset::from_bytes(b"student"),
        };
        let signature = hex::encode(key.sign(&serde_json::to_vec(&release).unwrap()).to_bytes());
        let mut signed = Signed { release, signature };
        assert!(verify_with(&signed, &key.verifying_key()).is_ok());
        assert!(verify(&signed).is_err());
        assert!(asset_matches(b"student", &signed.release.student).is_ok());
        assert!(asset_matches(b"teacher", &signed.release.student).is_err());
        assert!(asset_matches(b"studenX", &signed.release.student).is_err());
        signed.release.version = "0.4.0".into();
        assert!(verify_with(&signed, &key.verifying_key()).is_err());
        assert!(older("0.2.0", "0.10.0"));
        assert!(!older("0.3.0", "0.2.0"));
        assert!(!older(CURRENT, CURRENT));
        assert!(stable("../x").is_err());
    }
}
