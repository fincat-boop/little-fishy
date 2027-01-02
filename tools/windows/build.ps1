# Builds the installer in target/<target>/release/bundle/nsis/. Needs Rust, Node and Visual Studio's C++ tools.
# -Arch arm64 is for Windows on ARM.
param([ValidateSet('x64', 'arm64')][string]$Arch = 'x64')
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location "$PSScriptRoot\..\.."

# The translation engine: llama.cpp's official build. The version and the hashes are fixed. The one for x64 uses
# the graphics card through Vulkan where there is one, and the processor where there is none.
$tag = 'b12977'
$builds = @{
  x64   = @{ name = 'win-vulkan-x64'; hash = '7eb25d19b6279242eadcd6bca45a1ffb2660b7de7fe074014ae6e2dc739c511f'; target = 'x86_64-pc-windows-msvc' }
  arm64 = @{ name = 'win-cpu-arm64'; hash = '623c2062368a14660c16d837c6b9c71e36981f21ed0bb80e226ac631552f0782'; target = 'aarch64-pc-windows-msvc' }
}
$b = $builds[$Arch]
$tmp = New-Item -ItemType Directory (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid()))
$zip = "$tmp\engine.zip"
curl.exe -fsSL --proto '=https' -o $zip "https://github.com/ggml-org/llama.cpp/releases/download/$tag/llama-$tag-bin-$($b.name).zip"
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $b.hash) { throw 'The engine is not the published file.' }
Expand-Archive $zip "$tmp\engine"
$from = (Get-ChildItem "$tmp\engine" -Recurse -Filter llama-server.exe).DirectoryName
$out = 'vendor\engine'
if (Test-Path $out) { Remove-Item $out -Recurse }
New-Item -ItemType Directory $out | Out-Null
# Only what the server loads.
$parts = 'llama-server.exe', 'llama-server-impl.dll', 'llama-common.dll', 'llama.dll', 'mtmd.dll', 'ggml.dll', 'ggml-base.dll', 'libomp.dll', 'ggml-cpu*.dll', 'ggml-vulkan.dll', 'LICENSE*'
foreach ($p in $parts) { Copy-Item "$from\$p" $out -ErrorAction SilentlyContinue }
# Microsoft's C++ runtime, which a new computer may not have. Microsoft allows passing these files on.
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
$crt = Get-ChildItem "$vs\VC\Redist\MSVC\*\$Arch\Microsoft.VC*.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
if (-not $crt) { throw "Visual Studio has no C++ runtime for $Arch." }
foreach ($f in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') { Copy-Item "$crt\$f" $out }
Get-ChildItem $out | Format-Table Name, Length

rustup target add $b.target
# Without the builder's home folder in error messages, and without needing the C++ runtime for the app itself.
$env:RUSTFLAGS = "-C target-feature=+crt-static --remap-path-prefix=$env:USERPROFILE\.cargo=/cargo --remap-path-prefix=$PWD=/fishy"
Push-Location app
npx --yes '@tauri-apps/cli@2.13.1' build --target $b.target
Pop-Location
Get-ChildItem "target\$($b.target)\release\bundle\nsis\*.exe" | ForEach-Object { Get-FileHash $_ -Algorithm SHA256 } | Format-List
