//! The interface catalogs (`i18n/<locale>/diagcraft.tsv`, plus a craft-i18n checkout when
//! `CRAFT_I18N_DIR` names one) and, on Windows, the app icon and the version resource (Explorer's
//! Details tab, the installer).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    craft_i18n_build::Catalogs::new("diagcraft").app_dir("i18n").write("craft_i18n.rs")?;
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/icons/diagcraft.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed=build.rs");
    build_info();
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

/// The commit (`DIAGCRAFT_COMMIT`, from git when the source is a checkout) and the day of the build
/// (`DIAGCRAFT_BUILD_DATE`, UTC, or `SOURCE_DATE_EPOCH`'s day) for Help › About.
fn build_info() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for watched in [".git/HEAD", ".git/index"] {
        println!("cargo:rerun-if-changed={}", root.join(watched).display());
    }
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(&root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|c| !c.is_empty());
    if let Some(commit) = commit {
        println!("cargo:rustc-env=DIAGCRAFT_COMMIT={commit}");
    }
    let seconds = std::env::var("SOURCE_DATE_EPOCH").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or_else(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
    });
    let (y, m, d) = civil_date(seconds / 86_400);
    println!("cargo:rustc-env=DIAGCRAFT_BUILD_DATE={y:04}-{m:02}-{d:02}");
}

/// The proleptic Gregorian date of day `days` after 1970-01-01 (H. Hinnant's `civil_from_days`).
fn civil_date(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(m <= 2), m, d)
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
