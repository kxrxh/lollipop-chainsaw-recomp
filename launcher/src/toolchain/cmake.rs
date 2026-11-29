use super::{C_MAKE, installed, parent};
use crate::{files, tools::Tools};
use anyhow::{Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) fn prepare(tools: &Tools, cache: &Path, discover_installed: bool) -> Result<PathBuf> {
    if discover_installed
        && let Some(path) = installed(tools, &C_MAKE, cache)
        && !path.to_string_lossy().contains('[')
    {
        return Ok(path);
    }
    let executable = tools.get(&C_MAKE, cache, None)?;
    patch_detection(
        &parent(&executable, 2)?.join("share/cmake-3.31/Modules/CMakeCompilerIdDetection.cmake"),
    )?;
    Ok(executable)
}

fn patch_detection(path: &Path) -> Result<()> {
    const FUNCTION: &str = "function(compiler_id_detection outvar lang)";
    const ORIGINAL: &str = "${CMAKE_ROOT}/Modules/Compiler/";
    const FIXED: &str = "${_lollipop_root_glob}/Modules/Compiler/";
    const ESCAPE: &str =
        r#"string(REGEX REPLACE "([][])" "[\\1]" _lollipop_root_glob "${CMAKE_ROOT}")"#;
    let source = fs::read_to_string(path)?;
    if source.contains(ESCAPE) && source.matches(FIXED).count() == 2 && !source.contains(ORIGINAL) {
        return Ok(());
    }
    ensure!(
        !source.contains(ESCAPE)
            && source.matches(FUNCTION).count() == 1
            && source.matches(ORIGINAL).count() == 2,
        "The private CMake compiler-detection module does not match the pinned package."
    );
    // CMake already escapes compiler-probe paths; its own module search needs the same fix.
    let patched = source
        .replace(FUNCTION, &format!("{FUNCTION}\n  {ESCAPE}"))
        .replace(ORIGINAL, FIXED);
    files::atomic_write(path, patched.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_cmake_patch_is_idempotent_and_preserves_unknown_modules() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("CMakeCompilerIdDetection.cmake");
        fs::write(&path, concat!(
            "function(compiler_id_detection outvar lang)\n",
            "  file(GLOB lang_files \"${CMAKE_ROOT}/Modules/Compiler/*-DetermineCompiler.cmake\")\n",
            "  file(GLOB nonlang_files \"${CMAKE_ROOT}/Modules/Compiler/*-${nonlang}-DetermineCompiler.cmake\")\n",
            "endfunction()\n",
        )).unwrap();
        patch_detection(&path).unwrap();
        let fixed = fs::read(&path).unwrap();
        patch_detection(&path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), fixed);
        fs::write(&path, "unexpected module").unwrap();
        assert!(patch_detection(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "unexpected module");
    }
}
