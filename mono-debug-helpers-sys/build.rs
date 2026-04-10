use std::env;
use std::path::PathBuf;

fn main() {
    for (k, v) in std::env::vars() {
        println!("{}={}", k, v);
    }

    let bindings = bindgen::Builder::default()
        .header("src/wrapper.h")
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))
        .clang_arg("-I/usr/include/mono-2.0") // TODO use the include path that wrapped_mono determined
        .allowlist_recursively(false)
        .allowlist_function("mono_type_get_desc")
        .allowlist_function("mono_type_full_name")
        .allowlist_function("mono_signature_.*")
        .allowlist_function("mono_method_.*")
        .allowlist_type("MonoMethodDesc")
        .blocklist_var(".*")
        .generate()
        .expect("Unable to generate bindings");

    let out_path = PathBuf::from(env::var("OUT_DIR").unwrap());
    bindings
        .write_to_file(out_path.join("bindings.rs"))
        .expect("Couldn't write bindings!");
}
