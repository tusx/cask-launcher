use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        io::AsRawFd,
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
mod mcp;
mod portal;
mod source;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Backend {
    Demo,
    Native,
    Bottles,
    Lutris,
    Steam,
}
use Backend::*;
#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Recipe {
    version: u8,
    id: String,
    backend: Backend,
    resources: Vec<String>,
    #[serde(default)]
    seconds: u8,
    #[serde(default)]
    exit: u8,
}
#[derive(Serialize, Deserialize)]
struct Profile {
    recipe: Recipe,
    file: Option<PathBuf>,
    digest: Option<String>,
    target: Option<String>,
}
fn valid(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn parse(data: &[u8]) -> Result<Recipe> {
    let r: Recipe = serde_json::from_slice(data)?;
    if data.len() > 16384
        || r.version != 1
        || !valid(&r.id)
        || r.resources != ["saves"]
        || r.seconds > 60
        || r.exit > 125
        || (r.backend != Demo && (r.seconds != 0 || r.exit != 0))
    {
        return Err("invalid v1 recipe, resources or demo arguments".into());
    }
    Ok(r)
}
fn read(p: &Path) -> Result<Vec<u8>> {
    let mut data = vec![];
    File::open(p)?.take(16385).read_to_end(&mut data)?;
    Ok(data)
}
fn root() -> Result<PathBuf> {
    let base = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|v| PathBuf::from(v).join(".local/share")))
        .ok_or("no data directory")?;
    if !base.is_absolute() {
        return Err("absolute data directory required".into());
    }
    Ok(base.join("cake-launcher"))
}
fn dir(id: &str) -> Result<PathBuf> {
    if !valid(id) {
        return Err("invalid profile ID".into());
    }
    Ok(root()?.join(id))
}
fn load(id: &str) -> Result<Profile> {
    let p: Profile = serde_json::from_slice(&fs::read(dir(id)?.join("profile.json"))?)?;
    if parse(&serde_json::to_vec(&p.recipe)?)?.id != id {
        return Err("profile mismatch".into());
    }
    Ok(p)
}
fn digest(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    if !f.metadata()?.is_file() {
        return Err("regular file required".into());
    }
    let mut h = Sha256::new();
    io::copy(&mut f, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
fn register(r: Recipe, args: &[String]) -> Result<Value> {
    let mut p = Profile {
        recipe: r,
        file: None,
        digest: None,
        target: None,
    };
    match (p.recipe.backend,args){
 (Demo,[])=>{},
 (Native,[_])|(Bottles,[_,_])=>{
 let file=fs::canonicalize(&args[0])?;
 let mut magic=[0;4];File::open(&file)?.read_exact(&mut magic)?;
 if p.recipe.backend==Native{
 if magic!=*b"\x7fELF"||file.metadata()?.permissions().mode()&0o111==0{return Err("select an executable Linux ELF".into())}
 }else{
 if !magic.starts_with(b"MZ")||!valid(&args[1]){return Err("select an EXE and a dedicated bottle name".into())}
 p.target=Some(args[1].clone());
 }
 p.digest=Some(digest(&file)?);p.file=Some(file);
 },
 (Lutris|Steam,[id])=>{portal::uri(p.recipe.backend,Some(id))?;p.target=Some(id.clone())},
 _=>return Err("expected owner selection: native FILE, bottles EXE BOTTLE, lutris/steam numeric ID, demo no arguments".into())
 }
    let d = dir(&p.recipe.id)?;
    fs::create_dir_all(root()?)?;
    fs::create_dir(&d)?;
    File::create(d.join("lock"))?;
    fs::write(d.join("profile.json"), serde_json::to_vec(&p)?)?;
    inspect(&p)
}
fn binary(name: &str) -> Option<PathBuf> {
    ["/app/bin", "/usr/bin"]
        .iter()
        .map(|d| Path::new(d).join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}
fn diagnostics() -> Value {
    let sandbox = Path::new("/.flatpak-info").exists();
    let mut v = json!({"flatpak":sandbox,"open_uri_blocked":portal::available().err().map(|e|e.to_string()),"handler":"unknown until handoff","source":source::diagnostics()});
    for (key, bin, id) in [
        ("bottles", "bottles-cli", "com.usebottles.bottles"),
        ("lutris", "lutris", "net.lutris.Lutris"),
        ("steam", "steam", "com.valvesoftware.Steam"),
    ] {
        let visible = !sandbox
            && ["/var/lib/flatpak/app", "/usr/local/share/flatpak/app"]
                .iter()
                .any(|base| Path::new(base).join(id).is_dir());
        v[key] = json!({"local_cli":binary(bin).is_some(),"system_flatpak_visible":visible,"guidance":guide(key)});
    }
    v
}
fn guide(key: &str) -> &'static str {
    match key{
 "bottles"=>"Install Bottles and create a dedicated bottle manually. If bottles-cli is unavailable here, use Run Executable in Bottles. Cake cannot start it.",
 "lutris"=>"Install https://lutris.net/downloads/ and register the lutris handler and entry. Open manually if unavailable.",
 _=>"Install https://store.steampowered.com/about/ and register the steam handler. Open manually if unavailable."
}
}
fn check(p: &Profile) -> Result<()> {
    match p.recipe.backend {
        Lutris | Steam => {
            portal::uri(p.recipe.backend, p.target.as_deref())?;
            portal::available()?
        }
        Bottles if binary("bottles-cli").is_none() => return Err(guide("bottles").into()),

        Native | Bottles => {
            let path = p.file.as_ref().ok_or("missing file selection")?;
            if Some(digest(path)?) != p.digest {
                return Err("selected file changed; review and register a new ID".into());
            }
        }
        _ => {}
    }
    Ok(())
}
fn inspect(p: &Profile) -> Result<Value> {
    let d = dir(&p.recipe.id)?;
    if portal::external(p.recipe.backend) {
        return Ok(
            json!({"recipe":p.recipe,"entry":p.target,"built":d.join("saves").is_dir(),"blocked":check(p).err().map(|e|e.to_string()),"running":null,"can_stop":false,"last_handoff":fs::read_to_string(d.join("handoff")).ok()}),
        );
    }
    Ok(
        json!({"can_stop":true,"recipe":p.recipe,"sha256":p.digest,"built":d.join("saves").is_dir(),"blocked":check(p).err().map(|e|e.to_string()),"running":running(&d)?,"last_exit":fs::read_to_string(d.join("exit")).ok()}),
    )
}
fn build(id: &str) -> Result<Value> {
    let p = load(id)?;
    check(&p)?;
    fs::create_dir_all(dir(id)?.join("saves"))?;
    inspect(&p)
}
fn lock(d: &Path) -> io::Result<File> {
    let f = OpenOptions::new()
        .truncate(false)
        .write(true)
        .open(d.join("lock"))?;
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(f)
}
fn running(d: &Path) -> Result<bool> {
    match lock(d) {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(true),
        Err(e) => Err(e.into()),
    }
}
fn socket(f: &File) -> String {
    format!("/proc/self/fd/{}/control", f.as_raw_fd())
}
fn stop(id: &str) -> Result<Value> {
    let d = dir(id)?;
    if portal::external(load(id)?.recipe.backend) {
        return Err("stop in the external launcher".into());
    }
    let f = File::open(d)?;
    UnixStream::connect(socket(&f))?;
    Ok(json!("stop requested"))
}
fn handoff(id: &str) -> Result<Value> {
    let p = load(id)?;
    let d = dir(id)?;
    let _guard = lock(&d).map_err(|_| "handoff already pending")?;
    if !portal::external(p.recipe.backend) || !d.join("saves").is_dir() {
        return Err("build an external profile first".into());
    }
    check(&p)?;
    let receipt = d.join("handoff");
    fs::write(&receipt, "unknown")?;
    let result = portal::send(&p);
    fs::write(receipt, if result.is_ok() { "accepted" } else { "failed" })
        .map_err(|_| "handoff attempted, receipt unavailable. Check launcher before retrying")?;
    result
}
fn launch(id: &str) -> Result<i32> {
    let p = load(id)?;
    let d = dir(id)?;
    let _guard = lock(&d).map_err(|_| "profile locked or unavailable")?;
    if !d.join("saves").is_dir() {
        return Err("build this profile first".into());
    }
    check(&p)?;
    let selected;
    let mut c = match p.recipe.backend {
        Demo => {
            let mut c = Command::new(env::current_exe()?.with_file_name("cake-demo"));
            c.args([p.recipe.seconds.to_string(), p.recipe.exit.to_string()]);
            c
        }
        Native => {
            selected = File::open(p.file.unwrap())?;
            let fd = PathBuf::from(format!("/proc/self/fd/{}", selected.as_raw_fd()));
            if Some(digest(&fd)?) != p.digest {
                return Err("selection changed".into());
            }
            Command::new(fd)
        }
        Bottles => {
            let mut c = Command::new(binary("bottles-cli").unwrap());
            c.args(["run", "-b", &p.target.unwrap(), "-e"])
                .arg(p.file.unwrap());
            c
        }
        Lutris | Steam => return Err("use portal handoff".into()),
    };
    let f = File::open(&d)?;
    let addr = socket(&f);
    let _ = fs::remove_file(&addr);
    let listener = UnixListener::bind(&addr)?;
    listener.set_nonblocking(true)?;

    if matches!(p.recipe.backend, Native | Demo) {
        c.env_clear()
            .env("HOME", &d)
            .env("PATH", "/app/bin:/usr/bin")
            .env("XDG_DATA_HOME", &d);
        if p.recipe.backend == Native {
            for key in ["WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "LANG"] {
                if let Some(value) = env::var_os(key) {
                    c.env(key, value);
                }
            }
        }
    }
    let mut child = c
        .stdin(Stdio::null())
        .current_dir(&d)
        .process_group(0)
        .spawn()?;
    let code = loop {
        if let Some(s) = child.try_wait()? {
            break s.code().unwrap_or(128);
        }
        if listener.accept().is_ok() {
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
            child.wait()?;
            break 137;
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    fs::write(d.join("exit"), code.to_string())?;
    fs::remove_file(addr)?;
    Ok(code)
}
fn list() -> Result<Value> {
    let mut ids = vec![];
    if root()?.is_dir() {
        for entry in fs::read_dir(root()?)? {
            let id = entry?.file_name().to_string_lossy().into_owned();
            if valid(&id) && load(&id).is_ok() {
                ids.push(id)
            }
        }
    }
    ids.sort();
    Ok(json!(ids))
}
fn preview(r: Recipe) -> Value {
    json!({"recipe":r,"changes":"Register immutable profile, then build private saves directory. Run separately.","adapters":diagnostics()})
}
fn cli() -> Result<i32> {
    unsafe {
        libc::umask(0o077);
    }
    let a: Vec<_> = env::args().skip(1).collect();
    let (cmd, args) = a.split_first().ok_or("use cake help")?;
    let out=match (cmd.as_str(),args){
 ("help"|"--help",[])=>json!("Cake Launcher | preview FILE | import FILE --approve [SELECTION...] | list | inspect/build/run/status/stop ID | diagnostics | mcp | grant ACTION ID | source-info/source-fetch/source-preview/source-build (see guide)"),
 ("list",[])=>list()?,("diagnostics",[])=>diagnostics(),
 ("preview"|"validate",[file])=>preview(parse(&read(Path::new(file))?)?),
 ("import",[file,yes,selection @ ..]) if yes=="--approve"=>register(parse(&read(Path::new(file))?)?,selection)?,
 ("inspect"|"status",[id])=>inspect(&load(id)?)?,("build",[id])=>build(id)?,
 ("run",[id]) if portal::external(load(id)?.recipe.backend)=>handoff(id)?,("run",[id])=>return launch(id),("stop",[id])=>stop(id)?,
 ("grant",[action,id])=>mcp::grant(action,id)?,("mcp",[])=>return mcp::serve(),
 ("source-info"|"source-fetch"|"source-preview"|"source-build",_)=>source::handle(cmd,args)?,
 _=>return Err("invalid command or missing approval; use cake help".into())
 };
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(0)
}
fn main() {
    std::process::exit(cli().unwrap_or_else(|e| {
        eprintln!("Cake Launcher: {e}");
        1
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_are_single_safe_components() {
        for id in [
            "",
            ".",
            "..",
            "/abc",
            "--run",
            "foo bar",
            "A",
            "x;y",
            &"a".repeat(65),
        ] {
            assert!(!valid(id))
        }
        assert!(valid("demo-1"));
    }
    #[test]
    fn strict_demo() {
        let data = include_str!("demo.json");
        assert!(parse(data.as_bytes()).is_ok());
        assert!(parse(data.replace("{", "{\"id\":\"extra\",").as_bytes()).is_err());
        assert!(parse(data.replace("saves", "../saves").as_bytes()).is_err());
    }
    #[test]
    fn steam_requires_selection() {
        let mut recipe = parse(include_bytes!("demo.json")).unwrap();
        recipe.backend = Steam;
        assert!(check(&Profile {
            recipe,
            file: None,
            digest: None,
            target: None
        })
        .is_err());
    }
}
