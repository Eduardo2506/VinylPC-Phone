use std::io::Write;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-env-changed=VINYL_PAYLOAD");
    println!("cargo:rerun-if-env-changed=VINYL_VERSION");
    let program = std::env::var("VINYL_PAYLOAD").expect("VINYL_PAYLOAD");
    println!("cargo:rerun-if-changed={program}");
    let whole = std::fs::read(&program).expect("program");
    let packed = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("vinyl.zst");
    let file = std::fs::File::create(packed).expect("packed file");
    let mut packer = zstd::Encoder::new(file, 21).expect("packer");
    packer.window_log(26).expect("window");
    packer.long_distance_matching(true).expect("matching");
    packer.write_all(&whole).expect("pack");
    packer.finish().expect("finish");

    let version = std::env::var("VINYL_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut looks = winresource::WindowsResource::new();
    looks.set_icon("../assets/app-icons/icon.ico");
    looks.set("ProductName", "Vinyl");
    looks.set("FileDescription", "Instalar Vinyl");
    looks.set("CompanyName", "Eduardo2506");
    looks.set("FileVersion", &version);
    looks.set("ProductVersion", &version);
    let parts: Vec<u64> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    if let [major, minor, patch] = parts[..] {
        let number = major << 48 | minor << 32 | patch << 16;
        looks.set_version_info(winresource::VersionInfo::FILEVERSION, number);
        looks.set_version_info(winresource::VersionInfo::PRODUCTVERSION, number);
    }
    looks.compile().expect("icon");
}
