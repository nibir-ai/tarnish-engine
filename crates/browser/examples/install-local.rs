//! Install an existing release build for the current Linux desktop user.
#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    use std::{fs, io::Write, os::unix::fs::PermissionsExt, path::Path};
    fn publish(dest: &Path, contents: &[u8], mode: u32) -> anyhow::Result<()> {
        let dir = dest.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(contents)?;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(mode))?;
        file.as_file().sync_all()?;
        file.persist(dest)?;
        Ok(())
    }
    let bin = dirs::home_dir()
        .context("Missing home directory")?
        .join(".local/bin/tarnish");
    let data = dirs::data_local_dir().context("Missing XDG data directory")?;
    let icon = data.join("icons/hicolor/scalable/apps/tarnish.svg");
    let entry = data.join("applications/tarnish.desktop");
    let exe = bin.to_str().context("Expected UTF-8 path")?;
    ensure!(
        !exe.contains(['"', '\n', '\r', '%', '\\', '`', '$'])
            && !icon.to_string_lossy().contains(['\n', '\r']),
        "Unsupported launcher path"
    );
    let desktop = format!(
        r#"[Desktop Entry]
Type=Application
Name=Tarnish
GenericName=Experimental Web Browser
Comment=Explore Tarnish’s independent Rust engine
Exec="{exe}" %u
Icon={}
Terminal=false
Categories=Network;WebBrowser;
StartupWMClass=tarnish
Actions=Private;

[Desktop Action Private]
Name=New private window
Exec="{exe}" --private
"#,
        icon.display()
    );
    let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release/tarnish");
    publish(
        &bin,
        &fs::read(release).context("Run cargo build --release --locked first")?,
        0o755,
    )?;
    publish(&icon, include_bytes!("../../../assets/tarnish.svg"), 0o644)?;
    publish(&entry, desktop.as_bytes(), 0o644)?;
    println!("Installed {} and {}", bin.display(), entry.display());
    Ok(())
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This installer supports Linux desktops.");
}
