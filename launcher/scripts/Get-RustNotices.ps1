#requires -Version 5.1
param([Parameter(Mandatory)][string]$OutputFile)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
$metadata = & cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc --manifest-path (Join-Path $root 'launcher/Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'Could not read the locked Rust dependency notices.' }
$packages = ($metadata | ConvertFrom-Json).packages | Sort-Object name, version
$text = [Text.StringBuilder]::new()
[void]$text.AppendLine('Rust launcher dependency notices')
[void]$text.AppendLine('Slint is used under the Slint Royalty-free Desktop, Mobile, and Web Applications License; see LICENSE.Slint, section 2(b), and the attribution badge on the public project README at https://github.com/kxrxh/lollipop-chainsaw-recomp#readme.')
foreach ($package in $packages) {
    if ($package.name -eq 'lollipop-launcher') { continue }
    [void]$text.AppendLine("`n$($package.name) $($package.version)")
    [void]$text.AppendLine("License expression: $($package.license)")
    [void]$text.AppendLine("Source: $($package.repository)")
    $directory = Split-Path $package.manifest_path -Parent
    $files = @(Get-ChildItem -LiteralPath $directory -File | Where-Object Name -Match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT)([-._]|$)')
    if ($package.license_file) {
        $licenseFile = Join-Path $directory $package.license_file
        if ([IO.File]::Exists($licenseFile)) { $files += Get-Item -LiteralPath $licenseFile }
    }
    foreach ($folder in 'LICENSES','licenses') {
        $path = Join-Path $directory $folder
        if ([IO.Directory]::Exists($path)) { $files += Get-ChildItem -LiteralPath $path -File -Recurse }
    }
    foreach ($file in $files | Sort-Object FullName -Unique) {
        [void]$text.AppendLine("`n--- $($file.Name) ---")
        [void]$text.AppendLine([IO.File]::ReadAllText($file.FullName))
    }
}
$sysroot = & rustc --print sysroot
if ($LASTEXITCODE -ne 0) { throw 'Could not locate the Rust runtime notices.' }
foreach ($name in 'COPYRIGHT','LICENSE-MIT','LICENSE-APACHE') {
    $current = switch ($name) {
        'COPYRIGHT' { 'COPYRIGHT.html' }
        'LICENSE-MIT' { 'licenses/MIT.txt' }
        'LICENSE-APACHE' { 'licenses/Apache-2.0.txt' }
    }
    $file = @("share/doc/rust/$name", $name, "share/doc/rust/$current") |
        ForEach-Object { Join-Path $sysroot $_ } |
        Where-Object { [IO.File]::Exists($_) } |
        Select-Object -First 1
    if (-not $file) { throw "Rust runtime notice is missing: $name. Install the rust-docs component before packaging." }
    [void]$text.AppendLine("`n--- Rust runtime / $name ---")
    [void]$text.AppendLine([IO.File]::ReadAllText($file))
}
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputFile)
[IO.Directory]::CreateDirectory((Split-Path $output -Parent)) | Out-Null
[IO.File]::WriteAllText($output,$text.ToString(),[Text.UTF8Encoding]::new($false))
