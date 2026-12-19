use crate::app_log;
use std::fs;
use tauri_plugin_dialog::DialogExt;

pub fn select_path(app: tauri::AppHandle, file_name: String, content: String) {
    let app_for_cb = app.clone();
    app.dialog()
        .file()
        .set_file_name(file_name)
        .add_filter("Text File", &["txt"])
        .save_file(move |file_path| {
            if let Some(fp) = file_path {
                match fp.into_path() {
                    Ok(path) => {
                        if let Err(err) = fs::write(&path, &content) {
                            app_log::error(
                                Some(&app_for_cb),
                                "diagnostics",
                                &format!("Failed to save file {:?}: {err}", path),
                            );
                        }
                    }
                    Err(err) => {
                        app_log::error(
                            Some(&app_for_cb),
                            "diagnostics",
                            &format!("Invalid save file path: {err}"),
                        );
                    }
                }
            }
        });
}
