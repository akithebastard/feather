fn main() {
    println!("cargo:rustc-link-arg-bins={}/res/setup.o", std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rerun-if-changed=res/setup.o");
    println!("cargo:rerun-if-changed=../target/release/feather.exe");
}
