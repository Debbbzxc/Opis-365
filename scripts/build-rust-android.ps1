Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$rustDir = Join-Path $repoRoot "rust"
$androidMainDir = Join-Path $repoRoot "android\app\src\main"
$jniLibsDir = Join-Path $androidMainDir "jniLibs"

$targets = @(
    @{ Triple = "aarch64-linux-android"; Abi = "arm64-v8a" },
    @{ Triple = "x86_64-linux-android"; Abi = "x86_64" }
)

if (-not (Test-Path $rustDir)) {
    Write-Error "Rust workspace directory not found: $rustDir"
    exit 1
}

Push-Location $rustDir
try {
    foreach ($entry in $targets) {
        $triple = $entry.Triple
        $abi = $entry.Abi

        Write-Host "==> Building opis-core (release) for $triple..."
        & cargo build -p opis-core --target $triple --release
        if ($LASTEXITCODE -ne 0) {
            Write-Error "cargo build failed for target '$triple' with exit code $LASTEXITCODE."
            exit $LASTEXITCODE
        }

        $sourceLib = Join-Path $rustDir "target\$triple\release\libopis_core.so"
        if (-not (Test-Path $sourceLib)) {
            Write-Error "Expected shared library not found: $sourceLib"
            exit 1
        }

        $destDir = Join-Path $jniLibsDir $abi
        New-Item -ItemType Directory -Path $destDir -Force | Out-Null
        $destLib = Join-Path $destDir "libopis_core.so"

        Write-Host "==> Copying $sourceLib -> $destLib"
        Copy-Item -Path $sourceLib -Destination $destLib -Force
    }

    Write-Host "==> Generating UniFFI Kotlin bindings..."
    & cargo run -p uniffi-bindgen -- generate --library target/aarch64-linux-android/release/libopis_core.so --language kotlin --out-dir ../android/app/src/main/java
    if ($LASTEXITCODE -ne 0) {
        Write-Error "uniffi-bindgen failed with exit code $LASTEXITCODE."
        exit $LASTEXITCODE
    }

    Write-Host "==> Rust Android build and UniFFI binding generation completed successfully."
}
finally {
    Pop-Location
}
