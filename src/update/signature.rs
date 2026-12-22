//! Authenticate the archive independently of the GitHub account serving it.
//! The key is fixed at build time. A release can never provide its own key.
use super::system;
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path, process::Command};

fn verifier() -> Command {
    #[cfg(windows)]
    return system(r"OpenSSH\ssh-keygen");
    #[cfg(not(windows))]
    system("ssh-keygen")
}

fn pinned_key() -> Option<&'static str> {
    option_env!("MIGU_UPDATE_PUBLIC_KEY")
        .map(str::trim)
        .filter(|key| key.starts_with("ssh-ed25519 ") && key.lines().count() == 1)
}

pub(super) fn supported() -> bool {
    // Older OpenSSH versions and some Windows installations lack -Y verify.
    pinned_key().is_some()
        && verifier()
            .arg("-?")
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stderr).contains("-Y verify"))
}

pub(super) fn verify(archive: &Path, signature: &Path, namespace: &str) -> Result<()> {
    let key = pinned_key().context("No update signing key configured")?;
    verify_with_key(archive, signature, namespace, key)
}

fn verify_with_key(archive: &Path, signature: &Path, namespace: &str, key: &str) -> Result<()> {
    let allowed = archive.with_file_name("allowed_signers");
    fs::write(&allowed, format!("desktop-migu {key}\n"))?;
    let status = verifier()
        .args([
            "-q",
            "-Y",
            "verify",
            "-I",
            "desktop-migu",
            "-n",
            namespace,
            "-f",
        ])
        .arg(&allowed)
        .arg("-s")
        .arg(signature)
        .stdin(fs::File::open(archive)?)
        .output()
        .context("Run update signature verifier")?
        .status;
    ensure!(status.success(), "Untrusted update signature");
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn signed_bytes_are_bound_to_the_pinned_key_version_and_platform() {
        let dir = super::super::install::Staging::new(&std::env::temp_dir()).unwrap();
        let archive = dir.0.join("test.zip");
        let sig = dir.0.join("test.zip.sig");
        let namespace = "desktop-migu/v1.2.3/test.zip";
        let generate = |name: &str| {
            let key = dir.0.join(name);
            assert!(
                verifier()
                    .args(["-q", "-t", "ed25519", "-N", "", "-f"])
                    .arg(&key)
                    .status()
                    .unwrap()
                    .success()
            );
            fs::read_to_string(key.with_extension("pub")).unwrap()
        };
        let publisher = generate("publisher");
        let other = generate("other");
        fs::write(&archive, b"release").unwrap();
        assert!(
            verifier()
                .args(["-q", "-Y", "sign", "-n", namespace, "-f"])
                .arg(dir.0.join("publisher"))
                .arg(&archive)
                .status()
                .unwrap()
                .success()
        );
        let check = |scope, key| verify_with_key(&archive, &sig, scope, key);
        check(namespace, publisher.trim()).unwrap();
        assert!(check(namespace, other.trim()).is_err());
        assert!(check("desktop-migu/v1.2.4/test.zip", publisher.trim()).is_err());
        assert!(check("desktop-migu/v1.2.3/other.zip", publisher.trim()).is_err());
        fs::write(&archive, b"changed").unwrap();
        assert!(check(namespace, publisher.trim()).is_err());
    }
}
