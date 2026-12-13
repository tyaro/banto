#requires -Version 7.4
# Windows 専用の試験。実サービスに接続せず、起動役と管理役を子プロセスで模擬する。
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This test requires Windows.' }

$worker = @'
$ErrorActionPreference = 'Stop'
$mutex = [Threading.Mutex]::new($false, $env:BANTO_LAB_MUTEX)
$owned = $false
try {
    try {
        $owned = $mutex.WaitOne(0)
    } catch [Threading.AbandonedMutexException] {
        $owned = $true
        [Console]::WriteLine('abandoned')
        return
    }
    if (-not $owned) {
        [Console]::WriteLine('busy')
        return
    }
    # ロック取得前に読んだ値を使わない。単純化した試験用の状態だけを読む。
    if ($env:BANTO_LAB_ACTOR -eq 'startup' -and
        [IO.File]::ReadAllText($env:BANTO_LAB_CHECKPOINT) -cne 'confirmed') {
        [Console]::WriteLine('blocked')
        return
    }
    if ($env:BANTO_LAB_ACTOR -eq 'manager' -and $env:BANTO_LAB_MARK_PENDING -eq '1') {
        [IO.File]::WriteAllText($env:BANTO_LAB_CHECKPOINT, 'pending')
    }
    [Console]::WriteLine('locked')
    if ($env:BANTO_LAB_HOLD -eq '1') {
        $command = [Console]::In.ReadLineAsync().WaitAsync([TimeSpan]::FromSeconds(20)).GetAwaiter().GetResult()
        if ($command -cne 'release') { throw 'Test controller disconnected.' }
    }
} finally {
    if ($owned) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
'@

function Start-CutoverTestActor([string]$Role, [bool]$Hold = $false, [bool]$MarkPending = $false) {
    $settings = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
    $settings.UseShellExecute = $false
    $settings.CreateNoWindow = $true
    $settings.RedirectStandardInput = $true
    $settings.RedirectStandardOutput = $true
    $settings.RedirectStandardError = $true
    $settings.Environment['BANTO_LAB_MUTEX'] = $mutexName
    $settings.Environment['BANTO_LAB_CHECKPOINT'] = $checkpoint
    $settings.Environment['BANTO_LAB_ACTOR'] = $Role
    $settings.Environment['BANTO_LAB_HOLD'] = if ($Hold) { '1' } else { '0' }
    $settings.Environment['BANTO_LAB_MARK_PENDING'] = if ($MarkPending) { '1' } else { '0' }
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($worker))
    foreach ($argument in @('-NoProfile', '-NonInteractive', '-EncodedCommand', $encoded)) {
        $settings.ArgumentList.Add($argument)
    }
    $child = [Diagnostics.Process]::Start($settings)
    $children.Add($child)
    return $child
}

function Read-CutoverTestReply([Diagnostics.Process]$Child, [string]$Expected) {
    $reply = $Child.StandardOutput.ReadLineAsync().WaitAsync([TimeSpan]::FromSeconds(10)).GetAwaiter().GetResult()
    if ($reply -cne $Expected) { throw "Expected '$Expected', received '$reply'." }
}

function Confirm-CutoverTestExit([Diagnostics.Process]$Child) {
    if (-not $Child.WaitForExit(10000)) { throw 'Test actor did not exit.' }
    if ($Child.ExitCode -ne 0) { throw $Child.StandardError.ReadToEnd() }
}

function Test-CutoverActorReply([string]$Role, [string]$Expected) {
    $child = Start-CutoverTestActor $Role
    Read-CutoverTestReply $child $Expected
    Confirm-CutoverTestExit $child
}

$workspace = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$id = [Guid]::NewGuid().ToString('N')
$directory = Join-Path $workspace ".pg-cutover-mutex-$id"
$checkpoint = Join-Path $directory 'checkpoint'
$mutexName = "Global\BantoCutoverLab-$id"
$children = [Collections.Generic.List[Diagnostics.Process]]::new()
New-Item -ItemType Directory -Path $directory | Out-Null
$anchor = $null
try {
    [IO.File]::WriteAllText($checkpoint, 'confirmed')
    $manager = Start-CutoverTestActor 'manager' $true
    Read-CutoverTestReply $manager 'locked'
    Test-CutoverActorReply 'startup' 'busy'
    $manager.StandardInput.WriteLine('release')
    Confirm-CutoverTestExit $manager

    $startup = Start-CutoverTestActor 'startup' $true
    Read-CutoverTestReply $startup 'locked'
    Test-CutoverActorReply 'manager' 'busy'
    $startup.StandardInput.WriteLine('release')
    Confirm-CutoverTestExit $startup
    Write-Output 'PASS startup and management exclude each other'

    # 別ハンドルを保持し、所有者の終了後も同じ mutex オブジェクトを残す。
    $anchor = [Threading.Mutex]::new($false, $mutexName)
    $manager = Start-CutoverTestActor 'manager' $true $true
    Read-CutoverTestReply $manager 'locked'
    if ([IO.File]::ReadAllText($checkpoint) -cne 'pending') { throw 'Manager did not mark pending.' }
    $manager.Kill()
    if (-not $manager.WaitForExit(10000)) { throw 'Test manager did not stop.' }
    Test-CutoverActorReply 'startup' 'abandoned'
    $anchor.Dispose()
    $anchor = $null

    # すべてのハンドルが閉じ、mutex が新規作成されても pending は残る。
    Test-CutoverActorReply 'startup' 'blocked'
    Test-CutoverActorReply 'manager' 'locked'
    Test-CutoverActorReply 'startup' 'blocked'
    Write-Output 'PASS abandoned and recreated mutexes never authorize pending startup'
} finally {
    if ($anchor) { $anchor.Dispose() }
    foreach ($child in $children) {
        if (-not $child.HasExited) {
            $child.Kill()
            if (-not $child.WaitForExit(10000)) { throw 'Test actor still running.' }
        }
        $child.Dispose()
    }
    if ((Resolve-Path -LiteralPath $directory).Path -ne $directory -or
        -not $directory.StartsWith($workspace + [IO.Path]::DirectorySeparatorChar) -or
        (Get-Item -LiteralPath $directory -Force).LinkType) {
        throw "Unexpected test directory: $directory"
    }
    Remove-Item -LiteralPath $directory -Recurse -Force
}
