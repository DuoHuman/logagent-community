fn main() {
    #[cfg(target_os = "windows")]
    {
        // Tauri 1.x links against Common Controls v6 (TaskDialogIndirect).
        // Without an embedded manifest that requests v6, test executables
        // fail to start with STATUS_ENTRYPOINT_NOT_FOUND. Embed the manifest
        // for every link target; binaries get it through tauri-build instead.
        let manifest_path = std::path::PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()),
        )
        .join("window-app-manifest.xml");
        if std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default() == "msvc" {
            println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
            println!(
                "cargo:rustc-link-arg=/MANIFESTINPUT:{}",
                manifest_path.display()
            );
            println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
        }
        println!("cargo:rerun-if-changed=window-app-manifest.xml");
        let manifest = include_str!("window-app-manifest.xml");
        let windows = tauri_build::WindowsAttributes::new().app_manifest(manifest);
        let attrs = tauri_build::Attributes::new().windows_attributes(windows);
        tauri_build::try_build(attrs).expect("tauri-build failed");
    }

    #[cfg(not(target_os = "windows"))]
    {
        tauri_build::build();
    }
}
