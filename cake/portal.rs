// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

pub fn external(b: Backend) -> bool {
    matches!(b, Steam | Lutris)
}

pub fn uri(b: Backend, selection: Option<&str>) -> Result<String> {
    let id = selection.ok_or("select an existing entry under a new profile ID")?;
    if id.len() > 20 || !id.bytes().all(|c| c.is_ascii_digit()) {
        return Err("expected positive decimal entry ID".into());
    }
    let number = id.parse::<u64>()?;
    if number == 0 {
        return Err("zero entry ID".into());
    }
    match b {
        Steam => Ok(format!("steam://rungameid/{number}")),
        Lutris if number <= u32::MAX as u64 => Ok(format!("lutris:rungameid/{number}")),
        _ => Err("unsupported entry or ID out of range".into()),
    }
}

pub fn available() -> Result<()> {
    if !Path::new("/.flatpak-info").is_file() || !Path::new("/usr/bin/xdg-open").is_file() {
        return Err("Requires the Flatpak runtime with xdg-open. Open the entry manually in the registered launcher.".into());
    }
    let status = Command::new("/usr/bin/gdbus")
        .args([
            "call",
            "--session",
            "--timeout",
            "3",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.DBus.Properties.Get",
            "org.freedesktop.portal.OpenURI",
            "version",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if !status.is_ok_and(|s| s.success()) {
        return Err("Cannot verify OpenURI. Check runtime gdbus and install or enable xdg-desktop-portal and your desktop backend, then sign in again.".into());
    }
    Ok(())
}

fn request(
    b: Backend,
    id: Option<&str>,
    open: impl FnOnce(&str) -> io::Result<bool>,
) -> Result<Value> {
    let url = uri(b, id)?;
    if !open(&url)? {
        return Err("Handoff declined or failed. Check the desktop portal and default URI handler in desktop settings, or open the entry manually.".into());
    }
    Ok(json!({"handoff":"accepted","uri":url,"running":null,"can_stop":false}))
}

pub fn send(p: &Profile) -> Result<Value> {
    request(p.recipe.backend, p.target.as_deref(), |url| {
        Command::new("/usr/bin/xdg-open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mock_receipts() {
        for (b, url) in [
            (Steam, "steam://rungameid/42"),
            (Lutris, "lutris:rungameid/42"),
        ] {
            let receipt = request(b, Some("42"), |arg| {
                assert_eq!(arg, url);
                Ok(true)
            })
            .unwrap();
            assert_eq!(receipt["handoff"], "accepted");
            assert!(receipt["running"].is_null());
            assert!(request(b, Some("42"), |_| Ok(false)).is_err());
            for bad in [
                "",
                "+1",
                "0",
                "1/2",
                "42\n",
                "steam://run/1",
                "18446744073709551616",
            ] {
                assert!(request(b, Some(bad), |_| panic!()).is_err());
            }
        }
        assert!(uri(Native, Some("1")).is_err());
    }
}
