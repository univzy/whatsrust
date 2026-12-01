use std::{env, error::Error, fs, path::PathBuf, process::Command};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=schema");
    let mut files = Vec::new();
    for package in fs::read_dir("schema")? {
        let package = package?;
        if !package.file_type()?.is_dir() {
            continue;
        }
        for file in fs::read_dir(package.path())? {
            let file = file?;
            if file.path().extension().is_some_and(|ext| ext == "proto") {
                files.push(format!(
                    "{}/{}",
                    package.file_name().to_string_lossy(),
                    file.file_name().to_string_lossy()
                ));
            }
        }
    }
    files.sort_unstable();
    let descriptor =
        PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?).join("whatsrust.desc");
    let staged = descriptor.with_extension("next.desc");
    let output = Command::new(protoc_bin_vendored::protoc_bin_path()?)
        .current_dir("schema")
        .args([
            "--proto_path=.",
            "--include_imports",
            "--descriptor_set_out",
        ])
        .arg(&staged)
        .args(&files)
        .output()?;
    if !output.status.success() {
        return Err(format!("protoc: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    // Buffa watches this file, so preserve its timestamp when the schema is identical.
    let bytes = fs::read(&staged)?;
    if !fs::read(&descriptor).is_ok_and(|current| current == bytes) {
        fs::write(&descriptor, bytes)?;
    }
    buffa_build::Config::new()
        .descriptor_set(descriptor)
        .files(&files)
        .idiomatic_field_names(true)
        .box_type(buffa_build::PointerRepr::Box)
        .generate_views(false)
        .include_file("modules.rs")
        .compile()
}
