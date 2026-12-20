fn main() {
    let secs: u64 = std::env::args()
        .nth(1)
        .unwrap_or_default()
        .parse()
        .unwrap_or_default();
    std::fs::write("saves/demo.txt", "Cake Launcher\n").unwrap();
    println!("Cake demo ready");
    std::thread::sleep(std::time::Duration::from_secs(secs));
    eprintln!("Cake demo finished");
    std::process::exit(
        std::env::args()
            .nth(2)
            .unwrap_or_default()
            .parse()
            .unwrap_or_default(),
    )
}
