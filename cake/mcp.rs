use super::*;
use std::io::BufRead;
const TOOLS: [&str; 9] = [
    "list",
    "inspect",
    "preview",
    "validate",
    "build",
    "launch",
    "status",
    "stop",
    "diagnostics",
];
fn catalog() -> Value {
    let tools:Vec<_>=TOOLS.iter().map(|name|{
 let mut schema=json!({"type":"object","properties":{},"additionalProperties":false});
 let field=match *name{"list"|"diagnostics"=>None,"validate"=>Some("recipe"),_=>Some("id")};
 if let Some(key)=field{schema["properties"][key]=json!({"type":"string","maxLength":if key=="id"{64}else{16384}});schema["required"]=json!([key]);}
 json!({"name":name,"description":format!("Cake v1 {name}. validate takes JSON text. build, launch and stop require one-use local permission."),"inputSchema":schema})
 }).collect();
    json!({"tools":tools})
}
pub fn grant(action: &str, id: &str) -> Result<Value> {
    if !matches!(action, "launch" | "stop" | "build") {
        return Err("unknown grant".into());
    }
    let p = load(id)?;
    if action == "stop" && portal::external(p.recipe.backend) {
        return Err("stop in external launcher".into());
    }
    if action != "stop" {
        check(&p)?
    }
    fs::write(dir(id)?.join(format!("grant-{action}")), b"")?;
    Ok(json!("one use within five minutes"))
}
fn call(params: &Value) -> Result<Value> {
    let name = params["name"].as_str().ok_or("missing name")?;
    let empty = json!({});
    let args = params
        .get("arguments")
        .unwrap_or(&empty)
        .as_object()
        .ok_or("expected object")?;
    if args.is_empty() {
        return match name {
            "list" => list(),
            "diagnostics" => Ok(diagnostics()),
            _ => Err("missing argument".into()),
        };
    }
    if args.len() != 1 {
        return Err("unexpected arguments".into());
    }
    if name == "validate" {
        return Ok(preview(parse(
            args.get("recipe")
                .and_then(Value::as_str)
                .ok_or("expected recipe text")?
                .as_bytes(),
        )?));
    }
    let id = args
        .get("id")
        .and_then(Value::as_str)
        .ok_or("expected ID")?;
    let profile = load(id)?;
    match name {
        "inspect" | "status" => inspect(&profile),
        "preview" => Ok(preview(profile.recipe)),
        "build" | "launch" | "stop" => {
            let path = dir(id)?.join(format!("grant-{name}"));
            let age = path
                .metadata()
                .and_then(|m| m.modified())
                .map_err(|_| "local grant required")?
                .elapsed()?;
            fs::remove_file(path)?;
            if age > Duration::from_secs(300) {
                return Err("grant expired".into());
            }
            match name {
                "build" => build(id),
                "stop" => stop(id),
                "launch" if portal::external(profile.recipe.backend) => handoff(id),
                _ => {
                    let mut child = Command::new(env::current_exe()?)
                        .args(["run", id])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()?;
                    std::thread::sleep(Duration::from_millis(100));
                    if let Some(s) = child.try_wait()? {
                        if !s.success() {
                            return Err(
                                "launch failed or app exited with error; check status".into()
                            );
                        }
                    } else {
                        std::thread::spawn(move || {
                            let _ = child.wait();
                        });
                    }
                    inspect(&load(id)?)
                }
            }
        }
        _ => Err("unknown tool".into()),
    }
}
fn respond(v: Value) -> Option<Value> {
    let id = v.get("id")?;
    let result = match v["method"].as_str() {
        Some("initialize") => {
            json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"cake","version":env!("CARGO_PKG_VERSION")}})
        }
        Some("ping") => json!({}),
        Some("tools/list") => catalog(),
        Some("tools/call") => {
            let (error, msg) = match call(&v["params"]) {
                Ok(v) => (false, v.to_string()),
                Err(e) => (true, e.to_string()),
            };
            json!({"isError":error,"content":[{"type":"text","text":msg}]})
        }
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown method"}}),
            )
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn serve() -> Result<i32> {
    let mut input = io::stdin().lock();
    loop {
        let mut line = String::new();
        if input.by_ref().take(65537).read_line(&mut line)? == 0 {
            break;
        }
        if line.len() > 65536 {
            return Err("request too large".into());
        }
        let out = match serde_json::from_str(&line) {
            Ok(v) => respond(v),
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(v) = out {
            println!("{v}");
            io::stdout().flush()?
        }
    }
    Ok(0)
}
