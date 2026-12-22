#[path = "tools/bake_voice.rs"]
mod bake_voice;

fn release_version() -> (String, [u32; 3]) {
    println!("cargo:rerun-if-env-changed=MIGU_VERSION");
    let version =
        std::env::var("MIGU_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
    let numbers = version
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
        .unwrap_or_else(|_| {
            panic!("MIGU_VERSION must use the X.Y.Z release format, got {version:?}")
        });
    let [major, minor, patch] = numbers.as_slice() else {
        panic!("MIGU_VERSION must use the X.Y.Z release format, got {version:?}");
    };
    (version, [*major, *minor, *patch])
}

fn main() {
    let (version, [major, minor, patch]) = release_version();
    println!("cargo:rustc-env=MIGU_VERSION={version}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=tools/Migu.rc");
        println!("cargo:rerun-if-changed=assets/icons/icon.ico");
        embed_resource::compile(
            "tools/Migu.rc",
            embed_resource::ParamsMacrosAndIncludeDirs(
                [
                    format!("MIGU_VERSION_MAJOR={major}"),
                    format!("MIGU_VERSION_MINOR={minor}"),
                    format!("MIGU_VERSION_PATCH={patch}"),
                    format!(r#"MIGU_VERSION_STRING=\"{version}\""#),
                ],
                ["assets/icons"],
            ),
        )
        .manifest_required()
        .expect("Failed to embed the Windows app icon");
    }
    bake_voice::bake(std::path::Path::new("."));
}
