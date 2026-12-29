# Builds the website and replaces the branch gh-pages with it, which GitHub Pages serves.
param(
    # Where to push. Defaults to this checkout's origin.
    [string]$Remote
)

$ErrorActionPreference = 'Stop'
$websitePath = Split-Path -Parent $PSScriptRoot
$sitePath = Join-Path $websitePath 'target\dx\holobase-website\release\web\public'

function Invoke-Native([scriptblock]$Command) {
    # Windows PowerShell turns redirected native stderr into errors that 'Stop' would
    # treat as failures. The exit code decides instead.
    $ErrorActionPreference = 'Continue'
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "Exit code ${LASTEXITCODE} from: $Command" }
}

if (-not $Remote) { $Remote = Invoke-Native { git -C $websitePath remote get-url origin } }
$sourceCommit = Invoke-Native { git -C $websitePath rev-parse --short HEAD }
$authorName = Invoke-Native { git -C $websitePath config user.name }
$authorEmail = Invoke-Native { git -C $websitePath config user.email }

# dx keeps the files of earlier builds, so empty its folder first.
if (Test-Path -LiteralPath $sitePath) { Remove-Item -LiteralPath $sitePath -Recurse -Force }
Push-Location $websitePath
try {
    Invoke-Native { dx build --web --release }
    Invoke-Native { cargo run -- (Join-Path $sitePath 'index.html') }
} finally { Pop-Location }

# The program holds folder paths of this computer. Blank them at the same length, because
# the file refers to its contents by position.
$latin1 = [Text.Encoding]::GetEncoding(28591)
foreach ($wasm in Get-ChildItem -LiteralPath $sitePath -Recurse -Filter '*.wasm') {
    $text = $latin1.GetString([IO.File]::ReadAllBytes($wasm.FullName))
    foreach ($folder in $websitePath, $env:USERPROFILE) {
        $text = $text -replace [regex]::Escape($folder), ('.' * $folder.Length)
    }
    if ($text -match '[a-z]:[\\/]+users[\\/]') { throw "$($wasm.Name) still holds a folder path of this computer." }
    [IO.File]::WriteAllBytes($wasm.FullName, $latin1.GetBytes($text))
}

# Without it, GitHub Pages runs Jekyll over the branch.
New-Item -ItemType File -Path (Join-Path $sitePath '.nojekyll') | Out-Null

Invoke-Native { git -C $sitePath init -q -b gh-pages }
Invoke-Native { git -C $sitePath -c core.autocrlf=false add -A }
Invoke-Native { git -C $sitePath -c user.name=$authorName -c user.email=$authorEmail commit -q -m "Publish website from $sourceCommit" }
Invoke-Native { git -C $sitePath push -q --force $Remote gh-pages }
Write-Host "Published website from $sourceCommit to gh-pages."
