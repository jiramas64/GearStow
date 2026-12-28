//! Windows の exe にアイコンとバージョン情報を付ける。CLI と GUI で共用するビルドスクリプト。

fn main() {
    println!("cargo::rerun-if-changed=../../packaging/windows/resource.rs");
    println!("cargo::rerun-if-changed=../../assets/gearstow.ico");
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("../../assets/gearstow.ico")
            .set("ProductName", "GearStow")
            .set("FileDescription", "GearStow")
            .set("LegalCopyright", "MIT License");
        // 見た目だけの情報なので、リソースコンパイラが無くてもビルドは続ける
        if let Err(e) = resource.compile() {
            println!("cargo::warning=アイコンを付けられませんでした: {e}");
        }
    }
}
