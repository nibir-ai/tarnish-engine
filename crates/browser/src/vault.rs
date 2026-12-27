//! Browser-only credentials. The disk format is a standard passphrase-encrypted
//! age file. The vault has no IPC interface and no page-supplied commands.
use age::{scrypt, secrecy::SecretString};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use url::Url;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

const LIMIT: usize = 8 * 1024 * 1024;
const WORK: u8 = 17;

#[derive(Default, Serialize, Deserialize, Zeroize, ZeroizeOnDrop, Clone)]
pub struct Login {
    pub origin: String,
    pub username: String,
    pub password: String,
}
impl Login {
    pub fn normalize(&mut self) -> Result<()> {
        let url = Url::parse(self.origin.trim()).context("Use a full HTTPS address")?;
        ensure!(
            url.scheme() == "https" && url.username().is_empty() && url.password().is_none(),
            "Use an HTTPS site without embedded credentials"
        );
        ensure!(
            !self.username.is_empty() && !self.password.is_empty(),
            "Enter a username and password"
        );
        ensure!(
            self.username.len() <= 1024 && self.password.len() <= 4096,
            "Login too long"
        );
        self.origin = url.origin().ascii_serialization();
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
struct Payload {
    version: u32,
    entries: Vec<Login>,
}
pub struct OpenVault {
    content: Payload,
    master: SecretString,
    revision: Option<[u8; 32]>,
}
fn read_ciphertext(path: &Path) -> Result<Vec<u8>> {
    let mut out = vec![];
    File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut out)?;
    ensure!(out.len() <= LIMIT, "Vault exceeds the size limit");
    Ok(out)
}
impl OpenVault {
    pub fn entries(&self) -> &[Login] {
        &self.content.entries
    }
    pub fn delete(&mut self, index: usize) {
        self.content.entries.remove(index);
    }
    pub fn save_login(&mut self, mut login: Login, edit: Option<usize>) -> Result<()> {
        login.normalize()?;
        ensure!(
            !self
                .entries()
                .iter()
                .enumerate()
                .any(|(i, l)| Some(i) != edit
                    && l.origin == login.origin
                    && l.username == login.username),
            "This account exists. Edit the saved login instead."
        );
        if let Some(index) = edit {
            self.content.entries[index] = login;
        } else {
            self.content.entries.push(login);
        }
        Ok(())
    }
    pub fn create(path: &Path, master: SecretString) -> Result<Self> {
        let content = Payload {
            version: 1,
            entries: vec![],
        };
        Self {
            content,
            master,
            revision: None,
        }
        .persist(path)
    }
    pub fn unlock(path: &Path, master: SecretString) -> Result<Self> {
        let data = read_ciphertext(path)?;
        let mut id = scrypt::Identity::new(master.clone());
        id.set_max_work_factor(WORK);
        let decryptor = age::Decryptor::new_buffered(data.as_slice())?;
        let mut decrypted = decryptor.decrypt(std::iter::once(&id as &dyn age::Identity))?;
        // Read through the authenticated end of the stream before parsing.
        let mut plain = Zeroizing::new(Vec::with_capacity(data.len()));
        decrypted.read_to_end(&mut plain)?;
        let content: Payload = serde_json::from_slice(&plain)?;
        ensure!(content.version == 1, "Unsupported vault version");
        Ok(Self {
            content,
            master,
            revision: Some(Sha256::digest(&data).into()),
        })
    }
    pub fn change_master(
        mut self,
        path: &Path,
        current: SecretString,
        new: SecretString,
    ) -> Result<Self> {
        let loaded = Self::unlock(path, current)?;
        ensure!(loaded.revision == self.revision, "Vault changed");
        self.master = new;
        self.persist(path)
    }
    pub fn persist(mut self, path: &Path) -> Result<Self> {
        let dir = path.parent().context("Invalid vault path")?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        let mut recipient = scrypt::Recipient::new(self.master.clone());
        recipient.set_work_factor(WORK);
        let encryptor =
            age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))?;
        let mut stream = encryptor.wrap_output(tmp.as_file_mut())?;
        serde_json::to_writer(&mut stream, &self.content)?;
        stream.finish()?.sync_all()?;
        let hash = Sha256::digest(read_ciphertext(tmp.path())?).into();
        if let Some(expected) = self.revision {
            let actual: [u8; 32] = Sha256::digest(read_ciphertext(path)?).into();
            ensure!(
                actual == expected,
                "Vault changed on disk, refusing to replace it"
            );
            tmp.persist(path)?;
        } else {
            tmp.persist_noclobber(path)?;
        }
        #[cfg(unix)]
        File::open(dir)?.sync_all()?;
        self.revision = Some(hash);
        Ok(self)
    }
}
pub fn passphrase(input: &mut String, repeat: &mut String) -> Result<SecretString> {
    ensure!(
        input.trim().chars().count() >= 16,
        "Use at least 16 characters. Several random words work well."
    );
    ensure!(input == repeat, "The passphrases differ");
    repeat.zeroize();
    Ok(SecretString::from(std::mem::take(input)))
}
pub fn generate() -> Result<String> {
    const ALPHABET: &[u8] = b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!@#$%*-_=+?";
    let mut value = String::with_capacity(24);
    let threshold = 256 / ALPHABET.len() * ALPHABET.len();
    loop {
        value.zeroize();
        let mut bytes = Zeroizing::new([0u8; 64]);
        getrandom::fill(bytes.as_mut())
            .map_err(|_| anyhow::anyhow!("Random source unavailable"))?;
        for &b in bytes.iter() {
            if (b as usize) < threshold {
                value.push(ALPHABET[b as usize % ALPHABET.len()] as char);
            }
            if value.len() == 24 {
                break;
            }
        }
        if value.len() == 24
            && value.bytes().any(|b| b.is_ascii_digit())
            && value.bytes().any(|b| b.is_ascii_uppercase())
            && value.bytes().any(|b| b.is_ascii_lowercase())
            && value.bytes().any(|b| !b.is_ascii_alphanumeric())
        {
            return Ok(value);
        }
    }
}

/// Clipboard use is always explicit. Do not erase a newer unrelated copy.
pub struct Clip {
    clipboard: arboard::Clipboard,
    digest: [u8; 32],
    expires: Instant,
}
impl Clip {
    pub fn set(text: &str) -> Result<Self> {
        let mut clipboard = arboard::Clipboard::new()?;
        let set = clipboard.set();
        #[cfg(target_os = "linux")]
        let set = arboard::SetExtLinux::exclude_from_history(set);
        #[cfg(target_os = "windows")]
        let set = arboard::SetExtWindows::exclude_from_history(set);
        #[cfg(target_os = "macos")]
        let set = arboard::SetExtApple::exclude_from_history(set);
        set.text(text)?;
        Ok(Self {
            clipboard,
            digest: Sha256::digest(text).into(),
            expires: Instant::now() + Duration::from_secs(20),
        })
    }
    pub fn remaining(&self) -> Duration {
        self.expires.saturating_duration_since(Instant::now())
    }
}
impl Drop for Clip {
    fn drop(&mut self) {
        if let Ok(text) = self.clipboard.get_text() {
            let text = Zeroizing::new(text);
            if Sha256::digest(text.as_bytes())[..] == self.digest {
                let _ = self.clipboard.clear();
            }
        }
        self.digest.zeroize();
    }
}

pub fn backup(path: &Path) -> Result<PathBuf> {
    let destination = path.with_file_name(format!("vault-{}.age", crate::profile::now()));
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    file.write_all(&read_ciphertext(path)?)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(&destination)?;
    Ok(destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key() -> SecretString {
        SecretString::from("fixture only spare stars".to_owned())
    }
    #[test]
    fn protected_roundtrip_and_corruption() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("vault.age");
        let mut db = OpenVault::create(&path, key()).unwrap();
        db.save_login(
            Login {
                origin: "https://Example.org:9443/path".into(),
                username: "user-fixture".into(),
                password: "secret-fixture-42".into(),
            },
            None,
        )
        .unwrap();
        drop(db.persist(&path).unwrap());
        let mut data = read_ciphertext(&path).unwrap();
        for field in ["user-fixture", "secret-fixture-42", "example.org"] {
            assert!(!data.windows(field.len()).any(|w| w == field.as_bytes()));
        }
        assert!(
            OpenVault::unlock(&path, SecretString::from("wrong passphrase".to_owned())).is_err()
        );
        let db = OpenVault::unlock(&path, key()).unwrap();
        assert_eq!(db.entries()[0].origin, "https://example.org:9443");
        assert_eq!(db.entries()[0].password, "secret-fixture-42");
        let backup = backup(&path).unwrap();
        assert_eq!(read_ciphertext(&backup).unwrap(), data);
        *data.last_mut().unwrap() ^= 1;
        std::fs::write(&path, &data).unwrap();
        assert!(OpenVault::unlock(&path, key()).is_err());
        assert!(db.persist(&path).is_err());
        assert_eq!(read_ciphertext(&path).unwrap(), data);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o077,
                0
            );
        }
    }
    #[test]
    fn master_change_requires_current_passphrase_and_survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.age");
        let replacement = || SecretString::from("second fixture only master".to_string());
        let db = OpenVault::create(&path, key()).unwrap();
        let original = read_ciphertext(&path).unwrap();
        assert!(
            db.change_master(&path, replacement(), replacement())
                .is_err()
        );
        assert_eq!(read_ciphertext(&path).unwrap(), original);
        let db = OpenVault::unlock(&path, key()).unwrap();
        db.change_master(&path, key(), replacement()).unwrap();
        assert!(OpenVault::unlock(&path, key()).is_err());
        assert!(OpenVault::unlock(&path, replacement()).is_ok());
    }
    #[test]
    fn validates_logins_and_generation() {
        let mut l = Login {
            origin: "https://user@host.test".into(),
            username: "a".into(),
            password: generate().unwrap(),
        };
        assert!(l.normalize().is_err());
        l.origin = "http://host.test/".into();
        assert!(l.normalize().is_err());
        assert_eq!(l.password.len(), 24);
        assert_ne!(l.password, generate().unwrap());
        assert!(passphrase(&mut "short".into(), &mut "short".into()).is_err());
    }
}
