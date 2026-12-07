mod dlc;
mod files;
mod installation;
mod packaging;
mod platform;
mod recomplauncher;
mod releases;
mod settings;
mod tools;

fn temp_dir() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}
