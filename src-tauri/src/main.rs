// Oculta la consola en Windows en las versiones de lanzamiento.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod jobs;
mod proc;
mod settings;
mod tools;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(jobs::Jobs::default())
        .invoke_handler(tauri::generate_handler![
            tools::tools_status,
            tools::install_tools,
            tools::update_ytdlp,
            jobs::fetch_info,
            jobs::download,
            jobs::cancel_download,
            settings::load_settings,
            settings::save_settings,
            settings::pick_folder,
            settings::open_folder,
            settings::reveal_file,
            settings::open_link,
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar Tonada");
}
