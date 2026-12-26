fn main() {
    // Naming the commands makes Tauri refuse them to anything that capabilities/default.json doesn't list.
    let commands = tauri_build::AppManifest::new().commands(&[
        "choose_package",
        "chosen_package",
        "open_package",
        "play",
        "course_update",
        "end_course",
        "course_statements",
        "export_statements",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
        .expect("the build settings are not valid");
}
