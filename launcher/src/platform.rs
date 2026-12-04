use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

pub const GAME_AVAILABLE: bool = cfg!(all(
    any(windows, target_os = "linux"),
    target_arch = "x86_64"
));
pub const UNAVAILABLE: &str = "The launcher is ready on this platform. Installing and playing the game will be available after the native game port.";
pub const LAUNCHER_NAME: &str = if cfg!(windows) {
    "Lollipop Chainsaw Launcher.exe"
} else {
    "lollipop-launcher"
};

pub const MANAGED_UPDATES: &str =
    "RecompLauncher keeps this up to date. Use its Set Up Again option to rebuild.";

pub fn managed() -> bool {
    std::env::var_os("RECOMPLAUNCHER").is_some_and(|s| s == "1")
}

pub fn data_directory() -> Option<PathBuf> {
    std::env::var_os("RECOMPLAUNCHER_DATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

pub fn require_game_support() -> Result<()> {
    if !GAME_AVAILABLE {
        bail!(UNAVAILABLE);
    }
    Ok(())
}

pub fn build_directory(destination: &Path) -> PathBuf {
    destination.join(if cfg!(windows) {
        "out/build/win-amd64-release"
    } else if cfg!(target_os = "macos") {
        "out/build/macos-release"
    } else {
        "out/build/linux-amd64-release"
    })
}

pub fn executable(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.into()
    }
}

pub fn open_path(path: impl AsRef<std::ffi::OsStr>) -> Result<()> {
    open::that(path)?;
    Ok(())
}

pub fn open_url(url: &str) -> Result<()> {
    let parsed = reqwest::Url::parse(url)?;
    anyhow::ensure!(
        matches!(parsed.scheme(), "https" | "http"),
        "Only web links can be opened."
    );
    open_path(url)
}

pub fn check_closed(destination: &Path, launcher: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let build = build_directory(destination);
        let mut paths = Vec::new();
        if build.is_dir() {
            for entry in std::fs::read_dir(build)? {
                let path = entry?.path();
                if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("dll"))
                {
                    paths.push(path);
                }
            }
        }
        let path = destination.join(LAUNCHER_NAME);
        if path.is_file() && !same_path(&path, launcher) {
            paths.push(path);
        }
        for path in paths {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(path)
                .map_err(|_| {
                    anyhow::anyhow!("Close the game and its other launcher window before updating.")
                })?;
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = launcher;
        if let Ok(game) = std::fs::metadata(build_directory(destination).join("lollipop")) {
            for entry in std::fs::read_dir("/proc")?.filter_map(Result::ok) {
                if entry
                    .file_name()
                    .to_string_lossy()
                    .bytes()
                    .all(|c| c.is_ascii_digit())
                    && std::fs::metadata(entry.path().join("exe"))
                        .is_ok_and(|m| m.dev() == game.dev() && m.ino() == game.ino())
                {
                    bail!("Close the game before updating this installation.");
                }
            }
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = (destination, launcher);
    Ok(())
}

pub fn canonical_path(path: &Path) -> Result<PathBuf> {
    let canonical = std::fs::canonicalize(path)?;
    #[cfg(windows)]
    {
        // Windows tools and COM shortcuts expect ordinary drive/UNC paths, not Rust's verbatim prefix.
        let text = canonical.to_string_lossy();
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{unc}")));
        }
        if let Some(disk) = text.strip_prefix(r"\\?\") {
            return Ok(PathBuf::from(disk));
        }
    }
    Ok(canonical)
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        std::fs::canonicalize(a)
            .unwrap_or_else(|_| a.to_owned())
            .to_string_lossy()
            .eq_ignore_ascii_case(
                &std::fs::canonicalize(b)
                    .unwrap_or_else(|_| b.to_owned())
                    .to_string_lossy(),
            )
    } else {
        a == b
    }
}

#[cfg(windows)]
pub fn binary_version(path: &Path, product: bool) -> Result<[u16; 4]> {
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // Windows owns the pointer returned by VerQueryValueW inside our version buffer.
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), ptr::null_mut());
        anyhow::ensure!(
            size > 0 && size < 64 * 1024 * 1024,
            "The executable has no valid version information."
        );
        let mut bytes = vec![0u8; size as usize];
        anyhow::ensure!(
            GetFileVersionInfoW(name.as_ptr(), 0, size, bytes.as_mut_ptr().cast()) != 0,
            "Could not read executable version information."
        );
        let mut value = ptr::null_mut();
        let mut length = 0;
        anyhow::ensure!(
            VerQueryValueW(
                bytes.as_ptr().cast(),
                [b'\\' as u16, 0].as_ptr(),
                &mut value,
                &mut length
            ) != 0
                && !value.is_null()
                && length as usize >= size_of::<VS_FIXEDFILEINFO>(),
            "Invalid executable version information."
        );
        let version = ptr::read_unaligned(value.cast::<VS_FIXEDFILEINFO>());
        anyhow::ensure!(
            version.dwSignature == 0xfeef04bd,
            "Invalid executable version signature."
        );
        let (high, low) = if product {
            (version.dwProductVersionMS, version.dwProductVersionLS)
        } else {
            (version.dwFileVersionMS, version.dwFileVersionLS)
        };
        Ok([
            (high >> 16) as u16,
            high as u16,
            (low >> 16) as u16,
            low as u16,
        ])
    }
}

pub fn runtime_available(directory: &Path) -> bool {
    #[cfg(windows)]
    {
        [
            "msvcp140.dll",
            "msvcp140_atomic_wait.dll",
            "vcruntime140.dll",
            "vcruntime140_1.dll",
        ]
        .iter()
        .all(|name| {
            binary_version(&directory.join(name), false).is_ok_and(|v| v >= [14, 44, 35211, 0])
        })
    }
    #[cfg(not(windows))]
    {
        let _ = directory;
        false
    }
}
