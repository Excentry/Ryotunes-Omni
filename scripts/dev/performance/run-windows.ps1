param(
    [Parameter(Mandatory)][string]$LibmpvDir,
    [string]$OutDir = (Join-Path $env:TEMP ("ryotunes-w71-" + (Get-Date).ToUniversalTime().ToString('yyyyMMddTHHmmssZ'))),
    [int]$Port = 9338,
    [switch]$Trace,
    [switch]$TraceBenchmark,
    [ValidateSet('10000:control', '10000:scroll', '10000:list', '50000:cold-search', '50000:search-diagnostic', '50000:control', '50000:scroll', '50000:list')]
    [string]$TracePhase
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..\..')
$app = $null
$previousArguments = $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
$previousLib = $env:LIB
$previousPath = $env:PATH
$vitePort = 5183
$outLog = Join-Path $OutDir 'tauri-dev.stdout.log'
$errorLog = Join-Path $OutDir 'tauri-dev.stderr.log'

try {
    foreach ($checkPort in @($Port, $vitePort)) {
        $portProbe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, $checkPort)
        try {
            $portProbe.Start()
        } catch {
            throw "Required W71 port $checkPort is already in use"
        } finally {
            $portProbe.Stop()
        }
    }

    $env:LIB = "$LibmpvDir;$env:LIB"
    $env:PATH = "$LibmpvDir;$env:PATH"

    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port --remote-debugging-address=127.0.0.1"
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    $tauri = (Get-Command cargo-tauri -ErrorAction Stop).Source
    $app = Start-Process -FilePath $tauri -ArgumentList @(
        'dev',
        '--no-watch',
        '--config',
        'scripts/dev/performance/tauri.performance.conf.json'
    ) -WorkingDirectory $root -PassThru -NoNewWindow -RedirectStandardOutput $outLog -RedirectStandardError $errorLog

    $deadline = (Get-Date).AddSeconds(600)
    do {
        try {
            $targets = Invoke-RestMethod -Uri "http://127.0.0.1:$Port/json" -TimeoutSec 2
            if ($targets | Where-Object {
                $_.type -eq 'page' -and ($_.url.StartsWith("http://localhost:$vitePort/") -or $_.url.StartsWith('http://tauri.localhost/'))
            }) { break }
        } catch {}
        if ($app.HasExited) {
            throw "Tauri development process exited; inspect $errorLog"
        }
        Start-Sleep -Milliseconds 250
    } while ((Get-Date) -lt $deadline)

    if (-not ($targets | Where-Object {
        $_.type -eq 'page' -and ($_.url.StartsWith("http://localhost:$vitePort/") -or $_.url.StartsWith('http://tauri.localhost/'))
    })) {
        throw 'W71 WebView2 did not expose its local debugging target'
    }

    $os = Get-CimInstance Win32_OperatingSystem
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $computer = Get-CimInstance Win32_ComputerSystem
    $display = Get-CimInstance Win32_VideoController | Select-Object -First 1
    $environment = [ordered]@{
        date = (Get-Date).ToUniversalTime().ToString('o')
        windows = $os.Caption
        windowsVersion = $os.Version
        windowsBuild = $os.BuildNumber
        cpu = $cpu.Name
        logicalProcessors = $computer.NumberOfLogicalProcessors
        ramGiB = [math]::Round($computer.TotalPhysicalMemory / 1GB, 1)
        display = if ($display.CurrentHorizontalResolution -and $display.CurrentVerticalResolution) {
            "$($display.CurrentHorizontalResolution)x$($display.CurrentVerticalResolution)"
        } else { 'unknown' }
        commit = (git -C $root rev-parse HEAD).Trim()
        dirtyPaths = @(git -C $root status --short)
        node = (node --version).Trim()
        pnpm = (pnpm --version).Trim()
    }
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    $environment | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 (Join-Path $OutDir 'w71-environment.json')

    if ($Trace -or $TraceBenchmark -or $TracePhase) {
        $appWindow = Get-Process -Name 'ryotune-omni' -ErrorAction Stop |
            Where-Object { $_.MainWindowHandle -ne 0 } |
            Select-Object -First 1
        if (-not $appWindow) { throw 'W71 app window was not found for focused trace capture' }
        $shell = New-Object -ComObject WScript.Shell
        if (-not $shell.AppActivate($appWindow.Id)) { throw 'Could not focus W71 app window for trace capture' }
        Start-Sleep -Milliseconds 500
    }

    $runner = if ($Trace -or $TraceBenchmark -or $TracePhase) { 'win-trace.mjs' } else { 'win-benchmark.mjs' }
    if ($TracePhase) {
        node (Join-Path $PSScriptRoot $runner) $Port $OutDir 'phase' $TracePhase
    } else {
        $mode = if ($TraceBenchmark) { 'benchmark' } else { 'profile' }
        node (Join-Path $PSScriptRoot $runner) $Port $OutDir $mode
    }
    if ($LASTEXITCODE) { throw 'W71 benchmark failed' }
    Write-Output $OutDir
} finally {
    if ($app -and -not $app.HasExited) {
        & taskkill.exe /PID $app.Id /T /F 2>$null | Out-Null
    }
    if ($null -eq $previousArguments) {
        Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue
    } else {
        $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $previousArguments
    }
    $env:LIB = $previousLib
    $env:PATH = $previousPath
}
