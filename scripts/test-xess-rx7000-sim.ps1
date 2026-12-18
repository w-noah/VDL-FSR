#requires -Version 5.1
<#
.SYNOPSIS
  模拟 RX 7000 及更早环境，自动测试 verify-xess-rx7000.ps1 的验证逻辑。
.DESCRIPTION
  在临时目录中构造一套模拟运行环境：
    - data\7952987A\settings.ini（frame_generation=2x, frame_generator=xess）
    - xess\libxess_fg.dll / libxess.dll / libxell.dll（占位文件）
    - logs\launcher.log（按真实日志格式生成的 RX 7000 + XeSS 换链日志）
  然后分别运行验证脚本的正向用例和反向用例，确认它能正确 PASS / FAIL。
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\test-xess-rx7000-sim.ps1
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\test-xess-rx7000-sim.ps1 -Keep
#>
param(
    [string]$VerifierPath = "",
    [switch]$Keep,
    [string]$XessSourceDir = ""
)

$ErrorActionPreference = "Stop"
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch {}

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $VerifierPath) { $VerifierPath = Join-Path $scriptDir "verify-xess-rx7000.ps1" }

if (-not (Test-Path -LiteralPath $VerifierPath -PathType Leaf)) {
    Write-Host "[FAIL] 找不到验证脚本：$VerifierPath" -ForegroundColor Red
    exit 2
}

$simRoot = Join-Path $env:TEMP ("vdl_xess_rx7000_sim_" + $PID)
if (Test-Path -LiteralPath $simRoot) {
    Remove-Item -LiteralPath $simRoot -Recurse -Force
}
New-Item -ItemType Directory -Path $simRoot -Force | Out-Null

# 时间线：settings 修改时间早于本局启动，避免触发“配置晚于启动”的 WARN
$now = Get-Date
$tStart = $now.AddMinutes(-2).ToUniversalTime()
$tSwap  = $tStart.AddSeconds(1)
$tStats = $tStart.AddSeconds(12)
$playStart = $tStart.ToString("yyyy-MM-ddTHH:mm:ss.123456Z")
$swapTime  = $tSwap.ToString("yyyy-MM-ddTHH:mm:ss.123456Z")
$statsTime = $tStats.ToString("yyyy-MM-ddTHH:mm:ss.123456Z")
$simSettingsTime = $now.AddMinutes(-10)

function New-SimEnvironment {
    param(
        [string]$Name,
        [string]$Rdna4 = "false",
        [string]$FrameGenerator = "xess",
        [string]$FrameGeneration = "2x",
        [bool]$IncludeSwapChain = $true,
        [bool]$IncludeStats = $true,
        [bool]$IncludeRuntime = $true,
        [string[]]$ExtraLogLines = @()
    )
    $dir = Join-Path $simRoot $Name
    $win = Join-Path $dir "win"
    $logs = Join-Path $win "logs"
    $data = Join-Path $win "data\7952987A"
    New-Item -ItemType Directory -Path $logs -Force | Out-Null
    New-Item -ItemType Directory -Path $data -Force | Out-Null

    # settings.ini
    $ini = @(
        "[picture]"
        "frame_rate = 60"
        "upscaler_mode = native"
        "frame_generation = $FrameGeneration"
        "frame_generator = $FrameGenerator"
        "panel_scale = 0.85"
    ) -join "`r`n"
    $iniPath = Join-Path $data "settings.ini"
    [System.IO.File]::WriteAllText($iniPath, $ini, (New-Object System.Text.UTF8Encoding($false)))
    (Get-Item -LiteralPath $iniPath).LastWriteTime = $simSettingsTime

    # xess 运行库（真实目录存在则做 junction，否则创建占位文件）
    if ($IncludeRuntime) {
        $xessDir = Join-Path $win "xess"
        if ($XessSourceDir -and (Test-Path -LiteralPath $XessSourceDir -PathType Container)) {
            try {
                New-Item -ItemType Junction -Path $xessDir -Target $XessSourceDir -ErrorAction Stop | Out-Null
            } catch {
                New-Item -ItemType Directory -Path $xessDir -Force | Out-Null
                foreach ($f in @("libxess_fg.dll", "libxell.dll", "libxess.dll")) {
                    [System.IO.File]::WriteAllBytes((Join-Path $xessDir $f), (New-Object byte[] 16))
                }
            }
        } else {
            New-Item -ItemType Directory -Path $xessDir -Force | Out-Null
            foreach ($f in @("libxess_fg.dll", "libxell.dll", "libxess.dll")) {
                $bytes = New-Object byte[] 1024
                [System.IO.File]::WriteAllBytes((Join-Path $xessDir $f), $bytes)
            }
        }
    }

    # launcher.log
    $log = @()
    $log += "[launcher] Play • D:\SIM\VDL-FSR-0.3.0RC-win64\vdl-fsr.exe"
    $log += "[stdout] settings       D:\SIM\VDL-FSR-0.3.0RC-win64\data\7952987A\settings.ini: 5 of 110 options set: frame_rate=60, upscaler_mode=原生, frame_generation=2×, frame_generator=XeSS, panel_scale=85%"
    $log += "[stderr] $playStart  INFO larp_gpu::host: host device: AMD card, its workarounds are on rdna2=false rdna4=$Rdna4 wine=false bvh_fences=true heap_first_lane=true coherent_views=true no_live_quads=true kills_go_on=`"all-but:35dff73759428365`" strict_fp=false shader_opt=16383"
    $log += "[stdout] dlss           XeSS: XeSS 2.0.2 at D:\SIM\VDL-FSR-0.3.0RC-win64\xess\libxess.dll"
    $log += "[stderr] $swapTime  INFO larp_gpu::reflex: Reflex: paused while XeSS frame generation uses Intel XeLL (set LARP_REFLEX_WITH_XEFG=1 to force both)"
    $log += "[stderr] $swapTime  INFO larp_gpu::antilag: Anti-Lag 2: paused while XeSS frame generation uses Intel XeLL"
    if ($IncludeSwapChain) {
        $log += "[stderr] $swapTime  INFO larp_gpu::xefg: XeSS frame generation: its swap chain presents version=`"1.3.1`" asked=2 most=2 multiplier=2"
    }
    if ($IncludeStats) {
        $log += "[stderr] $statsTime  INFO larp_gpu::xefg: XeSS frame generation: 41.8 presents a second, 83.7 pictures shown; between presents longest 26.9 ms, 0 over 50 ms, 0 over 100 ms; 0 without inputs, 0 paused; XeLL waited 0.0 ms a pass"
    }
    foreach ($extra in $ExtraLogLines) { $log += $extra }
    $log += "[launcher] Play finished"
    $logPath = Join-Path $logs "launcher.log"
    [System.IO.File]::WriteAllLines($logPath, $log, (New-Object System.Text.UTF8Encoding($false)))

    return @{ WinDir = $win; SettingsPath = $iniPath; LogPath = $logPath }
}

function Invoke-Case {
    param(
        [string]$Title,
        [hashtable]$Env,
        [int]$ExpectedExit,
        [string[]]$ExpectPatterns = @()
    )
    $args = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $VerifierPath, "-WinDir", $Env.WinDir)
    $psExe = "powershell.exe"
    $out = & $psExe @args 2>&1 | Out-String
    $code = $LASTEXITCODE
    $ok = ($code -eq $ExpectedExit)
    $missing = @()
    foreach ($p in $ExpectPatterns) {
        if ($out -notmatch $p) { $ok = $false; $missing += $p }
    }
    return [pscustomobject]@{
        Title       = $Title
        Ok          = $ok
        ExitCode    = $code
        Expected    = $ExpectedExit
        Missing     = $missing
        Output      = $out
    }
}

$cases = @()
try {
    Write-Host ""
    Write-Host "================================================================" -ForegroundColor Cyan
    Write-Host "  VDL-FSR · 模拟 RX 7000 环境测试验证脚本" -ForegroundColor Cyan
    Write-Host "================================================================" -ForegroundColor Cyan

    # 正向：RX 7000（rdna4=false）+ XeSS 换链 + 实际补帧
    $envOk = New-SimEnvironment -Name "case_pass_legacy"
    $cases += Invoke-Case -Title "正向：RX 7000 环境应 PASS" -Env $envOk -ExpectedExit 0 -ExpectPatterns @(
        '\[PASS\] RX 7000 分支',
        '\[PASS\] XeSS 换链.*multiplier=2|\[PASS\] XeSS 换链.*实际 2×',
        '\[PASS\] 实际补帧',
        '结论：PASS'
    )

    # 反向：RX 9000（rdna4=true）不应通过 RX 7000 验证
    $envRx9 = New-SimEnvironment -Name "case_fail_rdna4" -Rdna4 "true"
    $cases += Invoke-Case -Title "反向：rdna4=true（RX 9000）应 FAIL" -Env $envRx9 -ExpectedExit 1 -ExpectPatterns @(
        '\[FAIL\] RX 7000 分支'
    )

    # 反向：设置仍为 FSR4 应 FAIL
    $envFsr4 = New-SimEnvironment -Name "case_fail_setting" -FrameGenerator "fsr4"
    $cases += Invoke-Case -Title "反向：frame_generator=fsr4 应 FAIL" -Env $envFsr4 -ExpectedExit 1 -ExpectPatterns @(
        '\[FAIL\] settings\.ini'
    )

    # 反向：日志出现 FSR 帧生成回退应 FAIL
    $envFallback = New-SimEnvironment -Name "case_fail_fsr_fallback" -ExtraLogLines @(
        "[stderr] $statsTime  INFO larp_gpu::fsrfg: FSR frame generation: on"
    )
    $cases += Invoke-Case -Title "反向：出现 FSR 帧生成回退应 FAIL" -Env $envFallback -ExpectedExit 1 -ExpectPatterns @(
        '\[FAIL\] FSR 回退检查'
    )

    # 反向：XeSS 不受支持提示应 FAIL
    $envUnsupported = New-SimEnvironment -Name "case_fail_unsupported" -ExtraLogLines @(
        "[stderr] $swapTime  WARN larp_gpu::xefg: XeSS frame generation: not supported on this device; presenting without it"
    )
    $cases += Invoke-Case -Title "反向：XeSS 不受支持提示应 FAIL" -Env $envUnsupported -ExpectedExit 1 -ExpectPatterns @(
        '\[FAIL\] XeSS 失败提示'
    )

    # 反向：缺少 XeSS 运行库应 FAIL
    $envNoRuntime = New-SimEnvironment -Name "case_fail_no_runtime" -IncludeRuntime $false
    $cases += Invoke-Case -Title "反向：缺少 xess 运行库应 FAIL" -Env $envNoRuntime -ExpectedExit 1 -ExpectPatterns @(
        '\[FAIL\] XeSS 运行库'
    )

    # 反向：没有 XeSS 换链日志应 FAIL
    $envNoSwap = New-SimEnvironment -Name "case_fail_no_swapchain" -IncludeSwapChain $false -IncludeStats $false
    $cases += Invoke-Case -Title "反向：未出现 XeSS 换链日志应 FAIL" -Env $envNoSwap -ExpectedExit 1 -ExpectPatterns @(
        '\[FAIL\] XeSS 换链'
    )

    # 输出汇总
    Write-Host ""
    $failed = 0
    foreach ($c in $cases) {
        if ($c.Ok) {
            Write-Host ("[PASS] {0}（退出码 {1}）" -f $c.Title, $c.ExitCode) -ForegroundColor Green
        } else {
            $failed++
            Write-Host ("[FAIL] {0}（退出码 {1}，预期 {2}）" -f $c.Title, $c.ExitCode, $c.Expected) -ForegroundColor Red
            if ($c.Missing.Count -gt 0) {
                Write-Host ("       缺少预期输出：{0}" -f ($c.Missing -join "；")) -ForegroundColor Yellow
            }
            Write-Host "       ---- 验证脚本输出 ----" -ForegroundColor DarkGray
            $c.Output -split "`r?`n" | ForEach-Object { Write-Host ("       {0}" -f $_) -ForegroundColor DarkGray }
        }
    }

    Write-Host ""
    Write-Host "================================================================" -ForegroundColor Cyan
    if ($failed -eq 0) {
        Write-Host ("模拟测试全部通过：{0}/{0} 个用例符合预期。" -f $cases.Count) -ForegroundColor Green
    } else {
        Write-Host ("模拟测试失败：{0}/{1} 个用例不符合预期。" -f $failed, $cases.Count) -ForegroundColor Red
    }
    if ($Keep) {
        Write-Host "已保留模拟环境目录：$simRoot" -ForegroundColor Yellow
        Write-Host "可手动查看：$simRoot\case_pass_legacy\win\logs\launcher.log" -ForegroundColor DarkGray
        Write-Host "手动运行验证：powershell -ExecutionPolicy Bypass -File `"$VerifierPath`" -WinDir `"$simRoot\case_pass_legacy\win`"" -ForegroundColor DarkGray
    }
    Write-Host "================================================================" -ForegroundColor Cyan
    if ($failed -eq 0) { $exitCode = 0 } else { $exitCode = 1 }
} finally {
    if (-not $Keep) {
        if ($simRoot -and (Test-Path -LiteralPath $simRoot)) {
            Remove-Item -LiteralPath $simRoot -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}
exit $exitCode
