//! The interface catalogs (`i18n/<locale>/diagcraft.tsv`, plus a craft-i18n checkout when
//! `CRAFT_I18N_DIR` names one) and, on Windows, the app icon and the version resource (Explorer's
//! Details tab, the installer).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    craft_i18n_build::Catalogs::new("diagcraft").app_dir("i18n").write("craft_i18n.rs")?;
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/icons/diagcraft.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
    let copy = out.join("diagcraft.ico");
    std::fs::copy(icon, &copy)?;
    let rc = out.join("diagcraft.rc");
    let icon_line = format!("1 ICON \"{}\"\n", copy.display().to_string().replace('\\', "/"));
    std::fs::write(&rc, format!("{icon_line}{}", version_resource(&std::env::var("CARGO_PKG_VERSION")?)))?;
    embed_resource::compile_for(&rc, ["diagcraft"], embed_resource::NONE).manifest_required()?;
    Ok(())
}

/// `FileVersion` and `ProductVersion` are the package version verbatim (`0.1.0`, `0.2.0-rc.1`);
/// the binary `FILEVERSION` fields take its leading `major.minor.patch`.
fn version_resource(version: &str) -> String {
    let mut numbers = version.split(['-', '+']).next().unwrap_or("").split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    let mut next = || numbers.next().unwrap_or(0);
    let (major, minor, patch) = (next(), next(), next());
    format!(
        "1 VERSIONINFO\nFILEVERSION {major},{minor},{patch},0\nPRODUCTVERSION {major},{minor},{patch},0\nFILEOS 0x40004\nFILETYPE 0x1\n{{\nBLOCK \"StringFileInfo\"\n{{\nBLOCK \"040904B0\"\n{{\nVALUE \"CompanyName\", \"DiagCraft contributors\"\nVALUE \"FileDescription\", \"DiagCraft, diagram editor\"\nVALUE \"FileVersion\", \"{version}\"\nVALUE \"InternalName\", \"diagcraft\"\nVALUE \"OriginalFilename\", \"diagcraft.exe\"\nVALUE \"ProductName\", \"DiagCraft\"\nVALUE \"ProductVersion\", \"{version}\"\n}}\n}}\nBLOCK \"VarFileInfo\"\n{{\nVALUE \"Translation\", 0x0409, 1200\n}}\n}}\n"
    )
}
