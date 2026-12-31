# Copies the source of IVY Toolbox into the four app projects next to it
# (ivy_light_app, ivy_side_monitors, ivy_frost, ivy_glow). Run it after every change here,
# then commit and push all five. README.md, README.txt and CLAUDE.md of each app are left alone.
$ErrorActionPreference = 'Stop'
$from = Split-Path $PSScriptRoot -Parent
$root = Split-Path $from -Parent
foreach ($app in 'ivy_light_app', 'ivy_side_monitors', 'ivy_frost', 'ivy_glow') {
    $to = Join-Path $root $app
    New-Item -ItemType Directory -Force $to, "$to\app\data" | Out-Null
    foreach ($dir in 'src', 'ui', 'assets') {
        robocopy "$from\$dir" "$to\$dir" /MIR /NJH /NJS /NDL /NFL /NP | Out-Null
        if ($LASTEXITCODE -ge 8) { throw "Copying $dir to $app failed" }
    }
    foreach ($file in 'Cargo.toml', 'Cargo.lock', 'build.rs', '.gitignore', '.gitattributes') { Copy-Item "$from\$file" "$to\$file" }
    Copy-Item "$from\TECHNICAL.md" "$to\TECHNICAL.md"
    Copy-Item "$from\app\data\config.json" "$to\app\data\config.json"
    if ($app -eq 'ivy_frost') {
        foreach ($dir in 'app\media\ivy', 'app\data\frost') {
            robocopy "$from\$dir" "$to\$dir" /MIR /NJH /NJS /NDL /NFL /NP | Out-Null
            if ($LASTEXITCODE -ge 8) { throw "Copying $dir to $app failed" }
        }
    }
    "$app is up to date"
}
exit 0
