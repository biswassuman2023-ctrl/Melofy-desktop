# Encodes every WAV in a folder to M4A with the encoder built into Windows (Windows.Media.Transcoding).
# Usage: encode-m4a.ps1 -Folder <folder with WAV files> -Codec aac|alac
#
# Rate, bits and channels are taken from the WAV, so nothing is resampled. AAC is made at 192 kbit/s,
# the highest rate this encoder offers. Prints one line per file and goes on if a format is refused:
#   ok <name> | failed <name> <reason>
param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][ValidateSet('aac', 'alac')][string]$Codec)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
$null = [Windows.Storage.StorageFolder, Windows.Storage, ContentType = WindowsRuntime]
$null = [Windows.Media.Transcoding.MediaTranscoder, Windows.Media.Transcoding, ContentType = WindowsRuntime]
$null = [Windows.Media.MediaProperties.MediaEncodingProfile, Windows.Media.MediaProperties, ContentType = WindowsRuntime]
$tasks = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 }
$operation = @($tasks | Where-Object { $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
$progress = @($tasks | Where-Object { $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncActionWithProgress`1' })[0]
function Wait-Operation($op, [type]$type) {
    $task = $operation.MakeGenericMethod($type).Invoke($null, @($op)); $task.Wait(); $task.Result
}
$quality = [Windows.Media.MediaProperties.AudioEncodingQuality]::High
$path = (Resolve-Path $Folder).Path
$target = Wait-Operation ([Windows.Storage.StorageFolder]::GetFolderFromPathAsync($path)) ([Windows.Storage.StorageFolder])
foreach ($wav in Get-ChildItem $path -Filter *.wav | Sort-Object Name) {
    try {
        $head = [byte[]]::new(36)
        $stream = [IO.File]::OpenRead($wav.FullName)
        try { $null = $stream.Read($head, 0, 36) } finally { $stream.Dispose() }
        $channels = [BitConverter]::ToUInt16($head, 22); $rate = [BitConverter]::ToUInt32($head, 24); $bits = [BitConverter]::ToUInt16($head, 34)
        if ($Codec -eq 'alac') {
            $made = [Windows.Media.MediaProperties.MediaEncodingProfile]::CreateAlac($quality)
        } else {
            $made = [Windows.Media.MediaProperties.MediaEncodingProfile]::CreateM4a($quality)
            $made.Audio.Bitrate = 192000
        }
        $made.Audio.SampleRate = $rate; $made.Audio.ChannelCount = $channels
        $made.Audio.BitsPerSample = $(if ($Codec -eq 'alac') { $bits } else { 16 })
        $from = Wait-Operation ([Windows.Storage.StorageFile]::GetFileFromPathAsync($wav.FullName)) ([Windows.Storage.StorageFile])
        $to = Wait-Operation ($target.CreateFileAsync($wav.BaseName + '.m4a', [Windows.Storage.CreationCollisionOption]::ReplaceExisting)) ([Windows.Storage.StorageFile])
        $transcoder = [Windows.Media.Transcoding.MediaTranscoder]::new()
        $ready = Wait-Operation ($transcoder.PrepareFileTranscodeAsync($from, $to, $made)) ([Windows.Media.Transcoding.PrepareTranscodeResult])
        if (-not $ready.CanTranscode) { throw "refused: $($ready.FailureReason)" }
        $progress.MakeGenericMethod([double]).Invoke($null, @($ready.TranscodeAsync())).Wait()
        "ok $($wav.BaseName)"
    } catch {
        "failed $($wav.BaseName) $($_.Exception.GetBaseException().Message)"
    }
}
