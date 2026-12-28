# Encodes the synthetic WAV files to AAC-LC 192 kbps (the highest rate that encoder offers) with the encoder built into Windows
# (Windows.Media.Transcoding). Usage: encode-aac.ps1 -Folder <media folder>
param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
$null = [Windows.Media.Transcoding.MediaTranscoder, Windows.Media.Transcoding, ContentType = WindowsRuntime]
$null = [Windows.Media.MediaProperties.MediaEncodingProfile, Windows.Media.MediaProperties, ContentType = WindowsRuntime]
$ext = [System.WindowsRuntimeSystemExtensions].GetMethods()
$opOf = ($ext | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
$actOf = ($ext | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncActionWithProgress`1' })[0]
function Wait-Op($op, [type]$type) { $t = $opOf.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(); $t.Result }
$dir = Wait-Op ([Windows.Storage.StorageFolder, Windows.Storage, ContentType = WindowsRuntime]::GetFolderFromPathAsync((Resolve-Path $Folder).Path)) ([Windows.Storage.StorageFolder])
foreach ($wav in Get-ChildItem $Folder -Filter *.wav) {
    $src = Wait-Op ([Windows.Storage.StorageFile]::GetFileFromPathAsync($wav.FullName)) ([Windows.Storage.StorageFile])
    $dst = Wait-Op ($dir.CreateFileAsync($wav.BaseName + '.m4a', [Windows.Storage.CreationCollisionOption]::ReplaceExisting)) ([Windows.Storage.StorageFile])
    $p = [Windows.Media.MediaProperties.MediaEncodingProfile]::CreateM4a([Windows.Media.MediaProperties.AudioEncodingQuality]::High)
    $p.Audio.Bitrate = 192000
    $prep = Wait-Op (([Windows.Media.Transcoding.MediaTranscoder]::new()).PrepareFileTranscodeAsync($src, $dst, $p)) ([Windows.Media.Transcoding.PrepareTranscodeResult])
    if (-not $prep.CanTranscode) { throw "cannot encode $($wav.Name): $($prep.FailureReason)" }
    $actOf.MakeGenericMethod([double]).Invoke($null, @($prep.TranscodeAsync())).Wait()
    "$($wav.BaseName).m4a $((Get-Item ($wav.FullName -replace 'wav$','m4a')).Length) bytes"
}
