use crate::{
    files, platform,
    releases::{self, Release},
    tools::Tools,
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(not(target_os = "linux"))]
const SHORTCUT_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$desktop = [Environment]::GetFolderPath('DesktopDirectory')
if (-not [IO.Directory]::Exists($desktop)) { throw 'Your desktop folder could not be found.' }
$target = $env:LOLLIPOP_SHORTCUT_TARGET
$directory = $env:LOLLIPOP_SHORTCUT_DIRECTORY
$path = [IO.Path]::Combine($desktop,'Lollipop Chainsaw Recomp.lnk')
$temporary = [IO.Path]::Combine($desktop,[Guid]::NewGuid().ToString('N') + '.lnk')
$shell = New-Object -ComObject WScript.Shell
try {
    if ([IO.File]::Exists($path)) {
        $old = $shell.CreateShortcut($path)
        $previous = $old.TargetPath
        [Runtime.InteropServices.Marshal]::FinalReleaseComObject($old) | Out-Null
        if ($previous -ine $target) { throw 'A different desktop shortcut already uses this name. Rename it, then try again.' }
    }
    $shortcut = $shell.CreateShortcut($temporary)
    $shortcut.TargetPath = $target
    $shortcut.Arguments = ''
    $shortcut.WorkingDirectory = $directory
    $shortcut.IconLocation = $target + ',0'
    $shortcut.Description = 'Open the Lollipop Chainsaw Recomp launcher'
    $shortcut.Save()
    [Runtime.InteropServices.Marshal]::FinalReleaseComObject($shortcut) | Out-Null
    if ([IO.File]::Exists($path)) { [IO.File]::Replace($temporary,$path,[NullString]::Value) } else { [IO.File]::Move($temporary,$path) }
} finally {
    if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) }
    [Runtime.InteropServices.Marshal]::FinalReleaseComObject($shell) | Out-Null
}
"#;

pub const FINISH: &str = "--finish-launcher-update";
pub struct Request {
    pub target: PathBuf,
    pub parent: u32,
    pub source: PathBuf,
    pub hash: String,
}
pub fn validate_request(arguments: &[String]) -> Result<Request> {
    ensure!(
        arguments.len() == 5 && arguments[0] == FINISH,
        "Invalid launcher update request."
    );
    let parent: u32 = arguments[2].parse().context("Invalid parent process")?;
    let target = PathBuf::from(&arguments[1]);
    let source = PathBuf::from(&arguments[3]);
    let hash = &arguments[4];
    ensure!(
        parent > 0
            && parent != std::process::id()
            && target.is_absolute()
            && source.is_absolute()
            && target
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            && !platform::same_path(&source, &target)
            && hash.len() == 64
            && hash
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
        "Invalid launcher update request."
    );
    Ok(Request {
        target,
        parent,
        source,
        hash: hash.clone(),
    })
}

#[cfg(not(target_os = "linux"))]
fn powershell(script: &str) -> Command {
    let path = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Windows"))
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut command = Command::new(path);
    let script =
        format!("trap {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}\n{script}");
    command.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        &script,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
}

pub fn prepare(
    release: &Release,
    executable: &Path,
    cache: &Path,
    tools: &Tools,
) -> Result<Option<(PathBuf, String)>> {
    ensure!(!platform::managed(), "{}", platform::MANAGED_UPDATES);
    platform::require_game_support()?;
    let (asset, digest) = releases::launcher_asset(release)?;
    if files::hash_file(executable)? == digest {
        return Ok(None);
    }
    let path = tools.get_package(
        "Launcher",
        &asset.url,
        digest,
        platform::LAUNCHER_NAME,
        cache,
        None,
    )?;
    releases::verify_download(&path, asset, digest)?;
    #[cfg(windows)]
    {
        // The executable's own version prevents downgrades independently of its release tag.
        let version = platform::binary_version(&path, true)?;
        let current = semver::Version::parse(releases::LAUNCHER_VERSION.trim())?;
        ensure!(
            (version[0] as u64, version[1] as u64, version[2] as u64)
                >= (current.major, current.minor, current.patch),
            "The latest published launcher is older than this build. The current launcher was kept."
        );
    }
    Ok(Some((path, digest.into())))
}
pub fn start_replacement(source: &Path, target: &Path, hash: &str) -> Result<()> {
    ensure!(!platform::managed(), "{}", platform::MANAGED_UPDATES);
    platform::require_game_support()?;
    ensure!(
        files::hash_file(source)? == hash,
        "The downloaded launcher changed before the update."
    );
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        // A running ELF can be replaced atomically. Set its mode before publication.
        files::no_links(target)?;
        let mut next = tempfile::NamedTempFile::new_in(
            target.parent().context("Missing launcher directory")?,
        )?;
        std::io::copy(&mut fs::File::open(source)?, next.as_file_mut())?;
        ensure!(
            files::hash_file(next.path())? == hash,
            "Launcher download changed."
        );
        next.as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))?;
        next.as_file().sync_all()?;
        next.persist(target)?;
        Command::new(target).spawn()?;
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let helper = source
            .parent()
            .context("Missing updater directory")?
            .join("updater.exe");
        fs::copy(std::env::current_exe()?, &helper)?;
        Command::new(helper)
            .args([
                FINISH,
                &target.to_string_lossy(),
                &std::process::id().to_string(),
                &source.to_string_lossy(),
                hash,
            ])
            .spawn()?;
        Ok(())
    }
}
pub fn complete(arguments: &[String]) -> Result<()> {
    ensure!(!platform::managed(), "{}", platform::MANAGED_UPDATES);
    platform::require_game_support()?;
    ensure!(
        cfg!(windows),
        "The launcher update helper is only used on Windows."
    );
    let request = validate_request(arguments)?;
    ensure!(
        files::hash_file(&request.source)? == request.hash,
        "The downloaded launcher failed its integrity check."
    );
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, WAIT_OBJECT_0},
            System::Threading::{OpenProcess, WaitForSingleObject},
        };
        // The helper only waits on the old process; it never terminates it.
        unsafe {
            let handle = OpenProcess(0x00100000, 0, request.parent);
            if !handle.is_null() {
                let result = WaitForSingleObject(handle, 60000);
                CloseHandle(handle);
                ensure!(
                    result == WAIT_OBJECT_0,
                    "Close the previous launcher before retrying the update."
                );
            } else {
                ensure!(
                    GetLastError() == ERROR_INVALID_PARAMETER,
                    "Could not wait for the previous launcher."
                );
            }
        }
    }
    replace_verified(&request.source, &request.target, &request.hash)?;
    Command::new(&request.target)
        .current_dir(
            request
                .target
                .parent()
                .context("Missing launcher directory")?,
        )
        .spawn()?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn desktop_entry(target: &Path) -> Result<String> {
    let target = target.to_str().context("Invalid launcher path")?;
    let mut escaped = String::new();
    for ch in target.chars() {
        match ch {
            '\\' => escaped.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                escaped.push_str(r"\\");
                escaped.push(ch);
            }
            '%' => escaped.push_str("%%"),
            c if c.is_control() => anyhow::bail!("Invalid desktop shortcut path."),
            c => escaped.push(c),
        }
    }
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=Lollipop Chainsaw Recomp\nExec=\"{escaped}\"\nTerminal=false\n"
    ))
}

pub fn create_shortcut(destination: &Path, executable: &Path) -> Result<()> {
    ensure!(
        !platform::managed(),
        "Desktop shortcuts are managed by RecompLauncher."
    );
    platform::require_game_support()?;
    ensure!(
        crate::game::ready(destination),
        "Install the launcher before creating its desktop shortcut."
    );
    let _lock = files::lock_installation(destination)?;
    if !destination.join(platform::LAUNCHER_NAME).is_file() {
        crate::game::install_launcher(executable, destination)?;
    }
    let target = destination.join(platform::LAUNCHER_NAME);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let desktop = Command::new("xdg-user-dir")
            .arg("DESKTOP")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| PathBuf::from(s.trim()))
            .filter(|p| p.is_absolute() && p.is_dir())
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(|h| PathBuf::from(h).join("Desktop"))
                    .filter(|p| p.is_dir())
            })
            .context("Your desktop folder could not be found.")?;
        let path = desktop.join("Lollipop Chainsaw Recomp.desktop");
        let entry = desktop_entry(&target)?;
        ensure!(
            !path.exists() || fs::read_to_string(&path)? == entry,
            "A different desktop shortcut already uses this name."
        );
        files::atomic_write(&path, entry.as_bytes())?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let output = powershell(SHORTCUT_SCRIPT)
            .env("LOLLIPOP_SHORTCUT_TARGET", target)
            .env("LOLLIPOP_SHORTCUT_DIRECTORY", destination)
            .output()?;
        ensure!(
            output.status.success(),
            "Couldn't create the desktop shortcut. {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
        Ok(())
    }
}

pub fn replace_verified(source: &Path, target: &Path, hash: &str) -> Result<()> {
    let bytes = fs::read(source)?;
    ensure!(
        files::hash(&bytes) == hash,
        "The downloaded launcher changed before replacement. The current launcher was kept."
    );
    files::atomic_write(target, &bytes)
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn shortcuts_keep_other_targets_and_can_update_the_current_launcher() {
        let temp = tempfile::tempdir().unwrap();
        let root = crate::platform::canonical_path(temp.path()).unwrap();
        let target = root.join(crate::platform::LAUNCHER_NAME);
        let retired = root.join("Play Lollipop Chainsaw.exe");
        let link = root.join("Lollipop Chainsaw Recomp.lnk");
        std::fs::write(&target, "current launcher").unwrap();
        std::fs::write(&retired, "retired launcher").unwrap();
        let output = super::powershell(
            r#"$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($env:LOLLIPOP_TEST_LINK)
$shortcut.TargetPath = $env:LOLLIPOP_TEST_RETIRED
$shortcut.Save()
"#,
        )
        .env("LOLLIPOP_TEST_LINK", &link)
        .env("LOLLIPOP_TEST_RETIRED", &retired)
        .output()
        .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let original = std::fs::read(&link).unwrap();
        let script = super::SHORTCUT_SCRIPT.replace(
            "[Environment]::GetFolderPath('DesktopDirectory')",
            "$env:LOLLIPOP_TEST_DESKTOP",
        );
        let run = || {
            super::powershell(&script)
                .env("LOLLIPOP_TEST_DESKTOP", &root)
                .env("LOLLIPOP_SHORTCUT_TARGET", &target)
                .env("LOLLIPOP_SHORTCUT_DIRECTORY", &root)
                .output()
                .unwrap()
        };
        let output = run();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("different desktop shortcut"));
        assert_eq!(std::fs::read(&link).unwrap(), original);
        std::fs::remove_file(&link).unwrap();
        for _ in 0..2 {
            let output = run();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(link.is_file());
        }
    }

    #[test]
    fn powershell_errors_keep_the_reason_without_a_stack_trace() {
        let output =
            super::powershell("throw 'A different desktop shortcut already uses this name.'")
                .output()
                .unwrap();
        assert!(!output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stderr).trim(),
            "A different desktop shortcut already uses this name."
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn desktop_shortcut_exec_preserves_literal_path_characters() {
    let entry = desktop_entry(Path::new(r#"/tmp/save 100%/a"b\c$d" It"#)).unwrap();
    assert!(
        entry
            .lines()
            .any(|line| line == r#"Exec="/tmp/save 100%%/a\\"b\\\\c\\$d\\" It""#)
    );
    assert!(desktop_entry(Path::new("/tmp/a\nb")).is_err());
}
