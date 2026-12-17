//! Embeds the icon and the version information in the Windows executable.

fn main() {
    #[cfg(windows)]
    embed();
}

#[cfg(windows)]
fn embed() {
    println!("cargo:rerun-if-changed=../../assets/displaywise.ico");
    println!("cargo:rerun-if-changed=build.rs");
    // Numeric form 0.1.0.2 for release candidate 2: major, minor, patch, candidate.
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let (core, pre) = version.split_once('-').unwrap_or((version.as_str(), ""));
    let mut parts = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    let (major, minor, patch) = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    );
    let candidate = pre
        .rsplit('.')
        .next()
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0);
    let packed = (major << 48) | (minor << 32) | (patch << 16) | candidate;

    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/displaywise.ico")
        .set("ProductName", "DisplayWise")
        .set("FileDescription", "DisplayWise multi-display companion")
        .set("ProductVersion", &version)
        .set(
            "FileVersion",
            &format!("{major}.{minor}.{patch}.{candidate}"),
        )
        .set("LegalCopyright", "AGPL-3.0-only")
        .set("OriginalFilename", "displaywise.exe")
        .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed);
    if let Err(e) = res.compile() {
        panic!("could not embed the Windows resources: {e}");
    }
}
