fn main() {
    println!("cargo:rerun-if-changed=assets/mardiq.ico");
    println!("cargo:rerun-if-changed=packaging/mardiq.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("packaging/mardiq.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Windows application resources");
    }
}
