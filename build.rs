fn main() { println!("cargo:rustc-link-arg-bins={}/res/app.o", std::env::var("CARGO_MANIFEST_DIR").unwrap()); println!("cargo:rerun-if-changed=res/app.o"); }
