fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");

    let metadata = cargo_metadata::MetadataCommand::new()
        .exec()
        .expect("Loading metadatates from Cargo.toml failed");

    let root_pkg = metadata
        .root_package()
        .expect("Root package is missing in Cargo.toml");

    // Load data from [package.metadata.app]
    if let Some(app_metadata) = root_pkg.metadata.get("app").and_then(|v| v.as_object()) {
        for (key, value) in app_metadata {
            if let Some(value_str) = value.as_str() {
                let env_var_name = format!("APP_{}", key.to_uppercase());
                
                println!("cargo:rustc-env={}={}", env_var_name, value_str);
            }
        }
    }
}