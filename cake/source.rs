// Offline review of an owner-supplied single-file Rust source snapshot.
use super::*;
pub fn handle(cmd: &str, args: &[String]) -> Result<Value> {
    let [url, tail @ ..] = args else {
        return Err(
            "expected pinned GitHub blob URL, local .rs snapshot and trusted SHA-256".into(),
        );
    };
    let parts: Vec<_> = url
        .strip_prefix("https://github.com/")
        .ok_or("expected github.com blob")?
        .split('/')
        .collect();
    if parts.len() < 5
        || parts[2] != "blob"
        || parts[3].len() != 40
        || !parts[3].bytes().all(|b| b.is_ascii_hexdigit())
        || !url.ends_with(".rs")
        || parts.iter().any(|s| {
            s.is_empty()
                || *s == "."
                || *s == ".."
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
    {
        return Err("require immutable commit URL".into());
    }
    if cmd == "source-info" || cmd == "source-fetch" {
        let raw = format!(
            "https://raw.githubusercontent.com/{}/{}/{}/{}",
            parts[0],
            parts[1],
            parts[3],
            parts[4..].join("/")
        );
        if cmd == "source-info" && !tail.is_empty() {
            return Err("expected one URL".into());
        }
        if cmd == "source-fetch"
            && (tail.len() != 2
                || tail[1] != "--approve"
                || tail[0].len() != 64
                || !tail[0].bytes().all(|c| c.is_ascii_hexdigit()))
        {
            return Err("expected trusted SHA-256 and --approve".into());
        }
        if Path::new("/.flatpak-info").exists() || binary("curl").is_none() {
            return Err("network lookup disabled here. Use a reviewed local snapshot and source-preview, or a development machine with curl".into());
        }
        let mut request = Command::new("/usr/bin/curl");
        request.env_clear().args([
            "-q",
            "--silent",
            "--show-error",
            "--fail",
            "--proto",
            "=https",
            "--max-time",
            "30",
            "--max-filesize",
            "1048576",
        ]);
        if cmd == "source-info" {
            request.arg("--head");
        }
        let response = request.arg(&raw).output()?;
        if !response.status.success() {
            return Err("source request failed; check revision, size and connectivity".into());
        }
        if cmd == "source-info" {
            let headers = String::from_utf8(response.stdout)?;
            if !headers.lines().any(|line| {
                line.starts_with("HTTP/") && line.split_whitespace().nth(1) == Some("200")
            }) {
                return Err("source unavailable or redirected".into());
            }
            let metadata: Vec<_> = headers
                .lines()
                .filter(|line| {
                    matches!(
                        line.to_ascii_lowercase().split(':').next(),
                        Some("content-length" | "etag" | "last-modified")
                    )
                })
                .collect();
            return Ok(json!({"url":raw,"revision":parts[3],"metadata":metadata}));
        }
        let pin = &tail[0];
        if format!("{:x}", Sha256::digest(&response.stdout)) != *pin {
            return Err("download digest mismatch".into());
        }
        let folder = root()?.join(".downloads");
        fs::create_dir_all(&folder)?;
        let path = folder.join(format!("{pin}.rs"));
        File::create_new(&path)?.write_all(&response.stdout)?;
        return Ok(json!({"snapshot":path,"sha256":pin,"revision":parts[3]}));
    }
    let [file, pin, rest @ ..] = tail else {
        return Err("expected local snapshot and trusted digest".into());
    };
    let path = fs::canonicalize(file)?;
    if digest(&path)? != *pin {
        return Err("source digest mismatch".into());
    }
    let mut info = json!({"repository":format!("{}/{}",parts[0],parts[1]),"revision":parts[3],"source":url,"bytes":path.metadata()?.len(),"sha256":pin,"plan":"Compile one reviewed Rust file with rustc in offline bubblewrap, no Cargo scripts or execution"});
    if cmd == "source-preview" {
        return Ok(info);
    }
    if rest != ["--approve"] {
        return Err("review source and supply --approve".into());
    }
    if Path::new("/.flatpak-info").exists()
        || binary("bwrap").is_none()
        || binary("rustc").is_none()
    {
        return Err("requires a separate Linux development sandbox with bubblewrap, rustc and GCC. Flatpak runtime cannot compile. Select a reviewed executable instead.".into());
    }
    let d = root()?.join(".sources").join(pin);
    fs::create_dir_all(d.parent().unwrap())?;
    fs::create_dir(&d)?;
    let src = d.join("main.rs");
    fs::copy(path, &src)?;
    if digest(&src)? != *pin {
        return Err("snapshot changed".into());
    }
    let out = d.join("out");
    fs::create_dir(&out)?;
    let status = Command::new("/usr/bin/bwrap")
        .env_clear()
        .env("PATH", "/usr/bin")
        .args([
            "--unshare-all",
            "--die-with-parent",
            "--new-session",
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib64",
            "/lib64",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--ro-bind",
        ])
        .arg(src)
        .args(["/main.rs", "--bind"])
        .arg(&out)
        .args([
            "/out",
            "--chdir",
            "/tmp",
            "/usr/bin/rustc",
            "--edition=2021",
            "/main.rs",
            "-o",
            "/out/app",
        ])
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(
            "isolated compile failed; check user namespaces and compiler diagnostics".into(),
        );
    }
    info["artifact"] = json!(out.join("app"));
    Ok(info)
}

pub fn diagnostics() -> Value {
    let sandbox = Path::new("/.flatpak-info").exists();
    json!({"offline_preview":"cake source-preview URL FILE SHA256 (local only)",
           "network_allowed_by_cake":!sandbox,"curl":Path::new("/usr/bin/curl").is_file(),
           "build_allowed_by_cake":!sandbox,"bwrap":Path::new("/usr/bin/bwrap").is_file(),
           "rustc":Path::new("/usr/bin/rustc").is_file(),"gcc":Path::new("/usr/bin/gcc").is_file(),
           "guidance":"Use a reviewed executable in Flatpak. Offline compilation requires a separate development system with user namespaces, bubblewrap, rustc and GCC."})
}
