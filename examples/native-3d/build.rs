#[path = "../../crates/native/fixtures/source.rs"]
mod source;
fn main() {
    println!("cargo:rerun-if-changed=../../crates/native/fixtures");
    let baked = source::fixture();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("catalogue"), baked.catalogue).unwrap();
    let mut records = String::from("&[");
    for (digest, record) in baked.records {
        std::fs::write(out.join(digest.to_string()), record).unwrap();
        records += &format!(
            "({digest}u64,include_bytes!(concat!(env!(\"OUT_DIR\"),\"/{digest}\")) as &[u8]),"
        );
    }
    std::fs::write(out.join("records.rs"), records + "]").unwrap();
}
