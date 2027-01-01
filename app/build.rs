fn main() {
    // The picture is built into the program, and Cargo does not notice by itself when it changes.
    println!("cargo:rerun-if-changed=icons/tray.png");
    tauri_build::build()
}
