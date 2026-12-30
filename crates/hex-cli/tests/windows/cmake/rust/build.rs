fn main() {
    println!("cargo:rerun-if-changed=c");
    let built = cmake::build("c");
    println!("cargo:rustc-link-search=native={}/lib", built.display());
    println!("cargo:rustc-link-lib=static=made_with_cmake");
    // This one says which C++ library it needs too.
    cc::Build::new()
        .cpp(true)
        .file("c/cc.cpp")
        .compile("made_with_cc");
}
