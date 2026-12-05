fn main() {
    println!("cargo:rerun-if-changed=makhon.rc");
    println!("cargo:rerun-if-changed=makhon.manifest");
    println!("cargo:rerun-if-changed=../assets/makhon.ico");
    println!("cargo:rerun-if-changed=../assets/makhon-paused.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("makhon.rc", embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
}
