param(
    [string]$BuildRoot = (Join-Path $env:LOCALAPPDATA 'GTAVI Trainer\build'),
    [switch]$Offline
)
$ErrorActionPreference = 'Stop'
$sourceRoot = Split-Path $PSScriptRoot -Parent
$rustBuild = Join-Path $BuildRoot 'rust'
$version = (Get-Content -LiteralPath "$sourceRoot\VERSION" -Raw).Trim()
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid release version' }

function Invoke-Checked {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with $LASTEXITCODE" }
}

$cargoOptions = @('--locked', '--manifest-path', "$sourceRoot\Cargo.toml", '--target-dir', $rustBuild)
if ($Offline) { $cargoOptions += '--offline' }
Invoke-Checked cargo @('fmt', '--manifest-path', "$sourceRoot\Cargo.toml", '--all', '--', '--check')
Invoke-Checked cargo (@('clippy', '--workspace', '--all-targets') + $cargoOptions + @('--', '-D', 'warnings'))
Invoke-Checked cargo (@('build', '--workspace', '--release') + $cargoOptions)

$binaryDirectory = Join-Path $rustBuild 'release'
# The deployed hyphenated DLL may be loaded by the game. Build, validate and
# package a fresh copy instead of overwriting any active trainer deployment.
$staging = Join-Path $BuildRoot ("staging-" + [guid]::NewGuid().ToString('N'))
$testDirectory = Join-Path $staging 'test-host'
New-Item -ItemType Directory -Path $testDirectory -Force | Out-Null
foreach ($binary in @('gtavi-trainer.exe', 'gtavi-native-cli.exe', 'victory-gtavi-test-host.exe')) {
    Copy-Item -LiteralPath (Join-Path $binaryDirectory $binary) -Destination $testDirectory
}
Copy-Item -LiteralPath "$binaryDirectory\gtavi_native.dll" -Destination "$testDirectory\gtavi-native.dll"
$previousTestDirectory = $env:GTAVI_NATIVE_TEST_DIR
try {
    $env:GTAVI_NATIVE_TEST_DIR = $testDirectory
    Invoke-Checked cargo (@('test', '--workspace') + $cargoOptions + @('--', '--include-ignored'))
} finally {
    $env:GTAVI_NATIVE_TEST_DIR = $previousTestDirectory
}

# Use a new staging directory so an older package cannot leave stale binaries or scripts.
$packageName = "GTAVI-Trainer-$version-windows-x64"
$package = Join-Path $staging $packageName
New-Item -ItemType Directory -Path $package -Force | Out-Null
foreach ($binary in @('gtavi-trainer.exe', 'gtavi-native-cli.exe', 'gtavi-native.dll')) {
    Copy-Item -LiteralPath (Join-Path $testDirectory $binary) -Destination $package
}
foreach ($document in @('README.md', 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'VERSION', 'CHANGELOG.md')) {
    Copy-Item -LiteralPath (Join-Path $sourceRoot $document) -Destination $package
}
Copy-Item -LiteralPath "$sourceRoot\licenses" -Destination $package -Recurse
Copy-Item -LiteralPath "$sourceRoot\docs" -Destination $package -Recurse
$archive = Join-Path $BuildRoot "$packageName.zip"
Compress-Archive -LiteralPath $package -DestinationPath $archive -Force
$checksum = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
"$checksum  $packageName.zip" | Set-Content -LiteralPath "$archive.sha256" -Encoding ascii
Write-Output "Built $archive"
Write-Output "Unpacked package: $package"
