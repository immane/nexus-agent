use std::fs;
use std::process::Command;

use super::*;

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -Protection"]
fn inventory_uses_actual_names_and_pins_existing_objects() -> io::Result<()> {
    let (checkout, profile) = roots("inventory-held")?;
    let secret = checkout.join(".ENV");
    fs::write(&secret, b"synthetic")?;
    fs::create_dir(profile.join(".ssh"))?;
    let rules = InternalProtection::bind(&checkout, &profile, &[".env", ".env.test"], &[".ssh"])?;
    let snapshot = rules.capture()?;
    let denied = snapshot.denied_paths()?;
    assert_eq!(denied.len(), 2, "missing known names are not emitted");
    assert!(denied.iter().any(|path| path.ends_with(r"\.ENV")));
    assert!(denied.iter().any(|path| path.ends_with(r"\.ssh")));
    assert!(fs::rename(&secret, checkout.join("renamed")).is_err());
    snapshot.verify()?;
    fs::write(checkout.join(".env.test"), b"new synthetic protected name")?;
    assert!(
        snapshot.verify().is_err(),
        "a new match during probe must refuse launch"
    );
    drop(snapshot);
    fs::rename(&secret, checkout.join("renamed"))?;
    eprintln!(
        "MXC protection inventory: actual spelling, held identity, and changed match refusal"
    );
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -Protection"]
fn inventory_refuses_stale_roots_and_grants_inside_protected_directories() -> io::Result<()> {
    let (checkout, profile) = roots("inventory-overlap")?;
    let protected = profile.join(".ssh");
    let nested = protected.join("nested");
    fs::create_dir_all(&nested)?;
    let rules = InternalProtection::bind(&checkout, &profile, &[".env"], &[".ssh"])?;
    let snapshot = rules.capture()?;
    assert!(snapshot.check_grant(&BoundRoot::open(&nested)?).is_err());
    drop(snapshot);
    let nested_rules = InternalProtection::bind(&nested, &profile, &[".env"], &[".ssh"])?;
    assert!(nested_rules.capture().is_err());

    // The original directory remains alive at another name, so its file ID
    // cannot be recycled for the replacement.
    fs::rename(&checkout, checkout.with_file_name("old-checkout"))?;
    fs::create_dir(checkout)?;
    assert!(rules.capture().is_err());
    eprintln!("MXC protection inventory: stale root and grants below protected directory refused");
    Ok(())
}

#[test]
#[ignore = "run through mxc-beta-probe.ps1 -Protection"]
fn inventory_refuses_reparse_at_a_known_name() -> io::Result<()> {
    let (checkout, profile) = roots("inventory-junction")?;
    let windows =
        PathBuf::from(std::env::var_os("NXA_MXC_PROBE_WINDOWS").expect("use native MXC batch"));
    let status = Command::new(windows.join(r"System32\cmd.exe"))
        .args(["/d", "/c", "mklink", "/j", ".config", r"..\checkout"])
        .current_dir(&profile)
        .status()?;
    assert!(status.success());
    let rules = InternalProtection::bind(&checkout, &profile, &[".env"], &[".config/gh"])?;
    let result = rules.capture();
    fs::remove_dir(profile.join(".config"))?;
    assert!(result.is_err(), "the protected ancestor was followed");
    assert!(fs::read_dir(checkout)?.next().is_none());
    eprintln!("MXC protection inventory: reparse ancestor rejected without following it");
    Ok(())
}

fn roots(name: &str) -> io::Result<(PathBuf, PathBuf)> {
    let root = PathBuf::from(std::env::var_os("NXA_MXC_PROBE_ROOT").expect("use native MXC batch"))
        .join(name);
    let checkout = root.join("checkout");
    let profile = root.join("profile");
    fs::create_dir(&root)?;
    fs::create_dir(&checkout)?;
    fs::create_dir(&profile)?;
    Ok((checkout, profile))
}
