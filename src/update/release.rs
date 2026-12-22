//! The small, deliberately strict part of update discovery that talks to
//! GitHub. The installer only receives a fully identified release asset.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{fs, path::Path};

const API: &str = "https://api.github.com/repos/mercen-lee/desktop-migu/releases/latest";
const DOWNLOAD_ROOT: &str = "https://github.com/mercen-lee/desktop-migu/releases/download";
const MAX_METADATA: usize = 256 * 1024;
const MAX_SIGNATURE: u64 = 4096;
const MAX_ASSET: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug)]
pub(super) struct Release {
    pub(super) version: [u32; 3],
    pub(super) package: Option<Package>,
}

#[derive(Clone, Debug)]
pub(super) struct Package {
    archive: Asset,
    signature: Asset,
    namespace: String,
}

#[derive(Clone, Debug)]
struct Asset {
    url: String,
    size: u64,
    digest: String,
}

impl Release {
    pub(super) fn download(&self, archive: &Path) -> Result<()> {
        let package = self
            .package
            .as_ref()
            .context("No signed update available")?;
        let signature = archive.with_file_name("release.sig");
        package.signature.download(&signature)?;
        package.archive.download(archive)?;
        super::signature::verify(archive, &signature, &package.namespace)
    }
}

impl Asset {
    fn download(&self, archive: &Path) -> Result<()> {
        let status = super::system("curl")
            .args([
                "-q",
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--connect-timeout",
                "10",
                "--max-time",
                "300",
                "--max-filesize",
                &self.size.to_string(),
                "--retry",
                "2",
                "--output",
            ])
            .arg(archive)
            .arg(&self.url)
            .status()
            .context("download update")?;
        ensure!(status.success(), "download update: {status}");
        let actual = fs::metadata(archive)
            .context("inspect downloaded update")?
            .len();
        ensure!(
            actual == self.size,
            "download size did not match release asset"
        );
        ensure!(
            sha256(archive)? == self.digest,
            "download digest did not match release asset"
        );
        Ok(())
    }
}

pub(super) fn check() -> Result<Option<Release>> {
    let output = super::system("curl")
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--connect-timeout",
            "5",
            "--max-time",
            "15",
            "--max-filesize",
            "262144",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "X-GitHub-Api-Version: 2026-03-10",
            "-A",
            "Desktop-Migu-updater",
        ])
        .arg(API)
        .output()
        .context("check GitHub Releases")?;
    ensure!(
        output.status.success(),
        "check GitHub Releases: {}",
        output.status
    );
    ensure!(
        output.stdout.len() <= MAX_METADATA,
        "release metadata was too large"
    );
    parse(&output.stdout, super::ASSET, super::VERSION)
}

fn parse(input: &[u8], asset_name: &str, current: &str) -> Result<Option<Release>> {
    let release: Value = serde_json::from_slice(input).context("parse GitHub release metadata")?;
    ensure!(
        release["draft"].as_bool() == Some(false),
        "release is a draft"
    );
    ensure!(
        release["prerelease"].as_bool() == Some(false),
        "release is a prerelease"
    );
    let current_version = version(current).context("current app version")?;
    let tag = release["tag_name"].as_str().context("release has no tag")?;
    ensure!(tag.starts_with('v'), "Expected a vX.Y.Z release tag");
    let next_version = version(tag).context("release tag")?;
    if next_version <= current_version {
        return Ok(None);
    }

    let assets = release["assets"]
        .as_array()
        .context("release has no assets")?;
    let archive = find(assets, tag, asset_name, MAX_ASSET)?;
    let signature = find(assets, tag, &format!("{asset_name}.sig"), MAX_SIGNATURE)?;
    let package = archive.zip(signature).map(|(archive, signature)| Package {
        archive,
        signature,
        namespace: format!("desktop-migu/{tag}/{asset_name}"),
    });
    Ok(Some(Release {
        version: next_version,
        package,
    }))
}

fn find(assets: &[Value], tag: &str, asset_name: &str, max_size: u64) -> Result<Option<Asset>> {
    let Some(asset) = assets
        .iter()
        .find(|asset| asset["name"].as_str() == Some(asset_name))
    else {
        return Ok(None);
    };
    let expected_url = format!("{DOWNLOAD_ROOT}/{tag}/{asset_name}");
    ensure!(
        asset["state"].as_str() == Some("uploaded"),
        "release asset is not uploaded"
    );
    let url = asset["browser_download_url"]
        .as_str()
        .filter(|url| *url == expected_url)
        .context("release asset URL was unexpected")?;
    let size = asset["size"]
        .as_u64()
        .context("release asset has no size")?;
    ensure!(
        size > 0 && size <= max_size,
        "release asset size was unsafe"
    );
    let digest = asset["digest"]
        .as_str()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .context("release asset has no valid SHA-256 digest")?
        .to_ascii_lowercase();
    Ok(Some(Asset {
        url: url.to_owned(),
        size,
        digest,
    }))
}

fn version(text: &str) -> Result<[u32; 3]> {
    let text = text.strip_prefix('v').unwrap_or(text);
    let fields: Vec<_> = text.split('.').collect();
    ensure!(
        fields.len() == 3 && fields.iter().all(|field| !field.is_empty()),
        "must be X.Y.Z"
    );
    let mut numbers = [0; 3];
    for (number, field) in numbers.iter_mut().zip(fields) {
        ensure!(
            field.bytes().all(|byte| byte.is_ascii_digit()),
            "must be X.Y.Z"
        );
        *number = field.parse().context("version number")?;
    }
    Ok(numbers)
}

fn sha256(path: &Path) -> Result<String> {
    #[cfg(windows)]
    let output = super::system("certutil")
        .args(["-hashfile"])
        .arg(path)
        .arg("SHA256")
        .output()
        .context("hash downloaded update")?;
    #[cfg(not(windows))]
    let output = {
        let mut command = super::system(if cfg!(target_os = "macos") {
            "shasum"
        } else {
            "sha256sum"
        });
        if cfg!(target_os = "macos") {
            command.args(["-a", "256"]);
        }
        command
            .arg(path)
            .output()
            .context("hash downloaded update")?
    };
    ensure!(
        output.status.success(),
        "hash downloaded update: {}",
        output.status
    );
    let text = String::from_utf8_lossy(&output.stdout);
    let hash = text
        .split_whitespace()
        .find(|word| word.len() == 64 && word.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .context("hash output had no SHA-256 digest")?;
    Ok(hash.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata(tag: &str, asset: Value) -> Vec<u8> {
        serde_json::json!({
            "draft": false,
            "prerelease": false,
            "tag_name": tag,
            "assets": [asset],
        })
        .to_string()
        .into_bytes()
    }

    fn asset(tag: &str, name: &str, digest: &str) -> Value {
        serde_json::json!({
            "name": name,
            "state": "uploaded",
            "size": 37,
            "digest": digest,
            "browser_download_url": format!("{DOWNLOAD_ROOT}/{tag}/{name}"),
        })
    }

    #[test]
    fn missing_or_untrusted_signature_cannot_enable_an_install() {
        let tag = "v1.0.0";
        let name = "Desktop-Migu-test.zip";
        let digest = format!("sha256:{}", "1".repeat(64));
        let file = asset(tag, name, &digest);
        let bytes = metadata(tag, file.clone());
        assert!(
            parse(&bytes, name, "0.9.0")
                .unwrap()
                .unwrap()
                .package
                .is_none()
        );
        let mut data: Value = serde_json::from_slice(&bytes).unwrap();
        data["assets"]
            .as_array_mut()
            .unwrap()
            .push(asset(tag, &format!("{name}.sig"), &digest));
        let parse_release = |data: &Value| parse(&serde_json::to_vec(data).unwrap(), name, "0.9.0");
        let found = parse_release(&data).unwrap().unwrap();
        assert_eq!(found.version, [1, 0, 0]);
        assert_eq!(found.package.unwrap().archive.digest, "1".repeat(64));
        data["assets"][1]["size"] = Value::from(1_000_000);
        assert!(parse_release(&data).is_err());
        data["assets"][1]["size"] = Value::from(37);
        data["assets"][1]["browser_download_url"] = Value::from("https://example.com/update.sig");
        assert!(parse_release(&data).is_err());
    }

    #[test]
    fn older_versions_need_no_asset_and_missing_new_asset_is_manual() {
        let old = br#"{"draft":false,"prerelease":false,"tag_name":"v1.2.3","assets":[]}"#;
        assert!(
            parse(old, "Desktop-Migu-test.zip", "1.2.3")
                .unwrap()
                .is_none()
        );
        let new = br#"{"draft":false,"prerelease":false,"tag_name":"v1.2.4","assets":[]}"#;
        assert!(
            parse(new, "Desktop-Migu-test.zip", "1.2.3")
                .unwrap()
                .unwrap()
                .package
                .is_none()
        );
    }

    #[test]
    fn only_a_newer_published_build_from_this_repository_qualifies() {
        let name = "Desktop-Migu-test.zip";
        let tag = "v1.10.0";
        let valid = asset(tag, name, &format!("sha256:{}", "1".repeat(64)));
        let bytes = metadata(tag, valid.clone());
        assert!(parse(&bytes, name, "1.9.9").unwrap().is_some());
        assert!(parse(&bytes, name, "2.0.0").unwrap().is_none());
        for field in ["draft", "prerelease"] {
            let mut data: Value = serde_json::from_slice(&bytes).unwrap();
            data[field] = Value::Bool(true);
            assert!(parse(&serde_json::to_vec(&data).unwrap(), name, "1.0.0").is_err());
        }
        for (field, value) in [
            ("state", Value::from("starter")),
            (
                "browser_download_url",
                Value::from("https://example.com/update.zip"),
            ),
            ("size", Value::from(0)),
            ("size", Value::from(MAX_ASSET + 1)),
            ("digest", Value::Null),
        ] {
            let mut invalid = valid.clone();
            invalid[field] = value;
            assert!(parse(&metadata(tag, invalid), name, "1.0.0").is_err());
        }
    }

    #[test]
    fn tags_are_numeric_semver_triplets() {
        assert_eq!(version("v12.3.4").unwrap(), [12, 3, 4]);
        for bad in ["1.2", "v1.2.3.4", "v1.2.x", "v1.-2.3", "v1.2.3-rc1"] {
            assert!(version(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn known_sha256_rejects_tampered_bytes() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("migu-update-digest-{nonce}"));
        fs::write(&path, b"abc").unwrap();
        let known = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256(&path).unwrap(), known);
        fs::write(&path, b"abd").unwrap();
        assert_ne!(sha256(&path).unwrap(), known);
        fs::remove_file(path).unwrap();
    }
}
