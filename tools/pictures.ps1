# Takes one picture of every screen with the window program itself. Silent, and without focus.
#
#   pictures.ps1 -Exe <melofy-window.exe> -Songs <folder> -Out <folder> [-Only name,name]
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$Songs,
    [Parameter(Mandatory)][string]$Out,
    [string[]]$Only = @('')
)
$Only = @($Only -split ',')   # -File passes a list as one text
$scenes = 'albums', 'album-open', 'songs', 'artists', 'artist', 'playlists', 'playlist', 'queue', 'menu', 'about',
    'search', 'names', 'strip', 'lyrics', 'lyrics-line', 'lyrics-long', 'lyrics-scripts', 'lyrics-none', 'compact', 'large', 'empty'
$shots = @($scenes | ForEach-Object { [pscustomobject]@{ name = $_; args = "--scene $_" } })
$shots += [pscustomobject]@{ name = 'smallest'; args = '--scene albums --size 480x560' }
$shots += [pscustomobject]@{ name = 'scale-150'; args = '--scene album-open --scale 1.5' }
New-Item -ItemType Directory -Force $Out | Out-Null
foreach ($shot in $shots | Where-Object { -not $Only[0] -or $Only -contains $_.name }) {
    $file = Join-Path $Out "$($shot.name).png"
    $line = "--songs `"$Songs`" --volume 0 --play $($shot.args) --snapshot `"$file`" --settle 1500"
    $p = Start-Process -FilePath $Exe -ArgumentList $line -PassThru -WindowStyle Normal
    if (-not $p.WaitForExit(20000)) { $p.Kill(); Write-Output "$($shot.name): no picture within 20 s"; continue }
    if (Test-Path $file) { Write-Output "$($shot.name): ok" } else { Write-Output "$($shot.name): failed" }
}
