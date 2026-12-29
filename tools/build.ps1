# Builds dist\MiSymbols-Setup.exe. Needs Rust, the Visual C++ build tools and Inno Setup 6.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
# Keeps the folders of this PC out of the published files.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$flags = '-Ctarget-feature=+crt-static', "--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$root=misymbols"
$previous = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    # The folder setup packages from, whatever Cargo is configured to use.
    cargo build --release --locked --manifest-path "$root\Cargo.toml" --target-dir "$root\target"
    if ($LASTEXITCODE) { throw 'build failed' }
}
finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previous
}
$iscc = "$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles |
    ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 was not found' }
& $iscc /Qp "$root\installer\misymbols.iss"
if ($LASTEXITCODE) { throw 'packaging failed' }
