#requires -Version 5.1
param(
    [string]$OutputFile = (Join-Path $PSScriptRoot '../out/launcher/Lollipop Chainsaw Launcher.exe'),
    [string]$SdkDirectory = (Join-Path $PSScriptRoot '../out/sdk-0.11.0'),
    [string]$LlvmDirectory,
    [switch]$Tests
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$cargo = (Get-Command cargo -ErrorAction Stop).Source
if ($Tests) {
    & $cargo test --locked --target-dir (Join-Path $root 'out/launcher/cargo') --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'Launcher tests failed.' }
    return
}
if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT -or -not [Environment]::Is64BitProcess) {
    throw 'Packaged game setup currently requires Windows x64. Use cargo build for the Linux/macOS launcher.'
}
& "$PSScriptRoot/scripts/Pack-Sdk.ps1" -SdkDirectory $SdkDirectory -OutputFile (Join-Path $root 'out/launcher/sdk.zip') | Out-Null
if (-not $LlvmDirectory) {
    $compiler = Get-Command clang++.exe -ErrorAction SilentlyContinue
    $LlvmDirectory = if ($compiler) { Split-Path $compiler.Source -Parent } else { Join-Path $env:ProgramFiles 'LLVM/bin' }
}
& "$PSScriptRoot/scripts/Pack-Compiler.ps1" -LlvmDirectory $LlvmDirectory -OutputFile (Join-Path $root 'out/launcher/llvm.tar.gz') | Out-Null
& "$PSScriptRoot/scripts/Get-RustNotices.ps1" -OutputFile (Join-Path $root 'out/launcher/NOTICES.Rust')
$previousBundle = $env:LOLLIPOP_BUNDLE_WINDOWS
Push-Location $root
try {
    $env:LOLLIPOP_BUNDLE_WINDOWS = '1'
    & $cargo build --locked --release --target x86_64-pc-windows-msvc --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'Launcher build failed.' }
} finally {
    $env:LOLLIPOP_BUNDLE_WINDOWS = $previousBundle
    Pop-Location
}
$destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputFile)
[IO.Directory]::CreateDirectory((Split-Path $destination -Parent)) | Out-Null
Copy-Item -LiteralPath (Join-Path $root 'out/launcher/cargo/x86_64-pc-windows-msvc/release/lollipop-launcher.exe') -Destination $destination -Force
Write-Output $destination
