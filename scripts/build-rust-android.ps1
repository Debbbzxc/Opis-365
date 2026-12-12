Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$rustDir = Join-Path $repoRoot "rust"
$androidMainDir = Join-Path $repoRoot "android\app\src\main"
$jniLibsDir = Join-Path $androidMainDir "jniLibs"

function Get-NdkHostTag {
    if ($env:OS -eq "Windows_NT") {
        return "windows-x86_64"
    }
    if ((Test-Path Variable:IsMacOS) -and $IsMacOS) {
        return "darwin-x86_64"
    }
    return "linux-x86_64"
}

function Resolve-AndroidNdkHome {
    $hostTag = Get-NdkHostTag

    $envNdkHome = [Environment]::GetEnvironmentVariable("ANDROID_NDK_HOME")
    if (-not [string]::IsNullOrWhiteSpace($envNdkHome) -and (Test-Path $envNdkHome)) {
        return $envNdkHome
    }

    $sdkRoots = @()
    $envAndroidHome = [Environment]::GetEnvironmentVariable("ANDROID_HOME")
    if (-not [string]::IsNullOrWhiteSpace($envAndroidHome)) {
        $sdkRoots += (Join-Path $envAndroidHome "ndk")
    }
    $envLocalAppData = [Environment]::GetEnvironmentVariable("LOCALAPPDATA")
    if (-not [string]::IsNullOrWhiteSpace($envLocalAppData)) {
        $sdkRoots += (Join-Path $envLocalAppData "Android\Sdk\ndk")
    }

    $candidates = @()
    foreach ($ndkParent in $sdkRoots) {
        if (-not (Test-Path $ndkParent)) {
            continue
        }
        foreach ($dir in (Get-ChildItem -Path $ndkParent -Directory)) {
            $binDir = Join-Path $dir.FullName "toolchains\llvm\prebuilt\$hostTag\bin"
            if (Test-Path $binDir) {
                $ver = $null
                [void][Version]::TryParse($dir.Name, [ref]$ver)
                $candidates += [PSCustomObject]@{
                    Path = $dir.FullName
                    Version = if ($null -ne $ver) { $ver } else { [Version]"0.0" }
                    Name = $dir.Name
                }
            }
        }
    }

    $selected = $candidates | Sort-Object -Property Version, Name -Descending | Select-Object -First 1
    if ($null -ne $selected) {
        return $selected.Path
    }

    throw "Android NDK not found. Checked ANDROID_NDK_HOME, ANDROID_HOME\ndk, and LOCALAPPDATA\Android\Sdk\ndk."
}

$ndkHome = Resolve-AndroidNdkHome
$hostTag = Get-NdkHostTag
$ndkBin = Join-Path $ndkHome "toolchains\llvm\prebuilt\$hostTag\bin"
$clangExt = if ($hostTag -eq "windows-x86_64") { ".cmd" } else { "" }
$exeExt = if ($hostTag -eq "windows-x86_64") { ".exe" } else { "" }

$aarch64Linker = Join-Path $ndkBin "aarch64-linux-android29-clang$clangExt"
$x86_64Linker = Join-Path $ndkBin "x86_64-linux-android29-clang$clangExt"
$llvmAr = Join-Path $ndkBin "llvm-ar$exeExt"

foreach ($toolPath in @($aarch64Linker, $x86_64Linker, $llvmAr)) {
    if (-not (Test-Path $toolPath)) {
        Write-Error "Required NDK toolchain binary not found: $toolPath"
        exit 1
    }
}

$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = $aarch64Linker
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_AR = $llvmAr
$env:CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER = $x86_64Linker
$env:CARGO_TARGET_X86_64_LINUX_ANDROID_AR = $llvmAr

Write-Host "==> Using Android NDK: $ndkHome"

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
    & cargo run -p uniffi-bindgen -- generate --library target/aarch64-linux-android/release/libopis_core.so --language kotlin --config opis-core/uniffi.toml --out-dir ../android/app/src/main/java
    if ($LASTEXITCODE -ne 0) {
        Write-Error "uniffi-bindgen failed with exit code $LASTEXITCODE."
        exit $LASTEXITCODE
    }

    Write-Host "==> Rust Android build and UniFFI binding generation completed successfully."
}
finally {
    Pop-Location
}
