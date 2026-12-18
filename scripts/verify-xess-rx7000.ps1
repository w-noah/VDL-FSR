#requires -Version 5.1
<#
.SYNOPSIS
  验证 RX 7000 及更早显卡上 Intel XeSS 帧生成换链是否真正生效。
.DESCRIPTION
  分析启动器 logs\launcher.log 的“最近一局 Play”日志，并检查：
    1) 本机/日志中的显卡是否为 RX 7000 及更早（non-RDNA4）
    2) settings.ini：frame_generator = xess，frame_generation 开启
    3) xess 目录下 libxess_fg.dll / libxell.dll 是否存在
    4) 日志中是否出现 larp_gpu::xefg 的 XeSS 换链建立与补帧统计
    5) 是否错误回退/运行 FSR 帧生成，或出现 XeSS 初始化失败
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\verify-xess-rx7000.ps1
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\verify-xess-rx7000.ps1 -WinDir "D:\VDL-FSR-0.3.0RC-win64"
#>
param(
    [string]$WinDir = "E:\GTA6-Cyberleek\构建测试\VDL-FSR项目\VDL-FSR0.3.0RC\VDL-FSR-0.3.0RC-win64\VDL-FSR-0.3.0RC-win64",
    [string]$LogPath = "",
    [string]$SettingsPath = ""
)

$ErrorActionPreference = "Stop"
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch {}

$results = @()
function Add-Result {
    param([string]$Status, [string]$Name, [string]$Detail, [string[]]$Evidence = @())
    $script:results += [pscustomobject]@{
        Status   = $Status
        Name     = $Name
        Detail   = $Detail
        Evidence = $Evidence
    }
}
function Add-Evidence {
    param([System.Collections.IEnumerable]$Lines, [int]$Max = 2)
    $out = @()
    $n = 0
    foreach ($l in $Lines) {
        if ($n -ge $Max) { break }
        $t = $l.Trim()
        if ($t.Length -gt 240) { $t = $t.Substring(0, 240) + "..." }
        $out += $t
        $n++
    }
    return $out
}

Write-Host ""
Write-Host "================================================================" -ForegroundColor Cyan
Write-Host "  VDL-FSR · RX 7000 及更早系列 XeSS 帧生成换链验证" -ForegroundColor Cyan
Write-Host "================================================================" -ForegroundColor Cyan

# ---------- 路径检查 ----------
if (-not (Test-Path -LiteralPath $WinDir -PathType Container)) {
    Add-Result "FAIL" "游戏运行目录" "目录不存在：$WinDir（可用 -WinDir 指定）"
    $WinDir = $null
}

if (-not $LogPath -and $WinDir) {
    $LogPath = Join-Path $WinDir "logs\launcher.log"
}
if (-not $LogPath) { $LogPath = "" }
$logExists = $false
if ($LogPath -and (Test-Path -LiteralPath $LogPath -PathType Leaf)) {
    $logExists = $true
    Add-Result "PASS" "日志文件" $LogPath
} else {
    Add-Result "FAIL" "日志文件" "未找到 launcher.log：$LogPath"
}

# ---------- 本机显卡（仅作参考；最终以日志里的 rdna4 标记为准） ----------
$gpuName = $null
$devId = $null
$localRdna4 = $null
try {
    $adapters = Get-CimInstance Win32_VideoController -ErrorAction Stop |
        Where-Object { ($_.PNPDeviceID -match 'VEN_1002') -or ($_.Name -match 'Radeon|AMD') }
    foreach ($a in $adapters) {
        if ($a.PNPDeviceID -match 'DEV_([0-9A-Fa-f]{4})') {
            $gpuName = $a.Name
            $devId = [Convert]::ToInt32($matches[1], 16)
            $localRdna4 = (($devId -ge 0x7550 -and $devId -le 0x755F) -or ($devId -ge 0x7590 -and $devId -le 0x759F))
            break
        }
    }
    if (-not $gpuName) {
        $first = $adapters | Select-Object -First 1
        if ($first) { $gpuName = $first.Name }
    }
} catch { }

if ($gpuName) {
    $hexId = if ($devId -ne $null) { "0x{0:X4}" -f $devId } else { "未知" }
    $cls = if ($localRdna4 -eq $true) { "RX 9000（RDNA4）" } elseif ($localRdna4 -eq $false) { "RX 7000 及更早（非 RDNA4）" } else { "未知" }
    Add-Result "INFO" "本机显卡" "$gpuName / DEV=$hexId / 归类：$cls"
} else {
    Add-Result "INFO" "本机显卡" "未能读取到 AMD 显卡信息（如果只分析复制来的日志可忽略）"
}

# ---------- xess 运行库文件 ----------
$xessEnv = [Environment]::GetEnvironmentVariable("LARP_XESS_PATH")
$candidates = @()
if ($xessEnv -and $xessEnv.Trim()) { $candidates += $xessEnv.Trim() }
if ($WinDir) {
    $candidates += (Join-Path $WinDir "xess")
    $candidates += $WinDir
}
$foundXessDir = $null
foreach ($c in $candidates) {
    $fgDll = Join-Path $c "libxess_fg.dll"
    $xellDll = Join-Path $c "libxell.dll"
    if ((Test-Path -LiteralPath $fgDll -PathType Leaf) -and (Test-Path -LiteralPath $xellDll -PathType Leaf)) {
        $foundXessDir = $c
        break
    }
}
if ($foundXessDir) {
    $sizes = @()
    foreach ($f in @("libxess_fg.dll", "libxell.dll", "libxess.dll")) {
        $p = Join-Path $foundXessDir $f
        if (Test-Path -LiteralPath $p -PathType Leaf) {
            $sizes += ("{0}={1:N0}B" -f $f, (Get-Item -LiteralPath $p).Length)
        } else {
            $sizes += "$f=缺失"
        }
    }
    Add-Result "PASS" "XeSS 运行库" $foundXessDir $sizes
} elseif ($WinDir) {
    $detail = "未在 LARP_XESS_PATH / xess\ / 运行目录找到同时存在的 libxess_fg.dll 与 libxell.dll"
    $hint = @()
    foreach ($c in $candidates) {
        $hint += ("{0}: libxess_fg.dll={1}, libxell.dll={2}" -f $c,
            (Test-Path -LiteralPath (Join-Path $c "libxess_fg.dll")), (Test-Path -LiteralPath (Join-Path $c "libxell.dll")))
    }
    Add-Result "FAIL" "XeSS 运行库" $detail $hint
}

# ---------- settings.ini ----------
if (-not $SettingsPath -and $WinDir) {
    $dataDir = Join-Path $WinDir "data"
    if (Test-Path -LiteralPath $dataDir -PathType Container) {
        $cand = Get-ChildItem -LiteralPath $dataDir -Filter "settings.ini" -Recurse -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if ($cand) { $SettingsPath = $cand.FullName }
    }
}
$settingsItem = $null
$iniFrameGenerator = $null
$iniFrameGeneration = $null
if ($SettingsPath -and (Test-Path -LiteralPath $SettingsPath -PathType Leaf)) {
    $settingsItem = Get-Item -LiteralPath $SettingsPath
    $iniLines = Get-Content -LiteralPath $SettingsPath -Encoding UTF8
    foreach ($l in $iniLines) {
        $m = [regex]::Match($l, '^\s*frame_generator\s*=\s*([^;#]*)')
        if ($m.Success) { $iniFrameGenerator = $m.Groups[1].Value.Trim() }
        $m = [regex]::Match($l, '^\s*frame_generation\s*=\s*([^;#]*)')
        if ($m.Success) { $iniFrameGeneration = $m.Groups[1].Value.Trim() }
    }
    $fgOn = $false
    if ($iniFrameGeneration) {
        $fgOn = -not (($iniFrameGeneration -ieq 'default') -or ($iniFrameGeneration -ieq 'off') -or ($iniFrameGeneration -eq '0'))
    }
    $genOk = ($iniFrameGenerator -ieq 'xess')
    if ($genOk -and $fgOn) {
        Add-Result "PASS" "settings.ini" "frame_generator=$iniFrameGenerator, frame_generation=$iniFrameGeneration" @($settingsItem.FullName)
    } else {
        $why = @()
        if (-not $genOk) { $why += "frame_generator=$iniFrameGenerator（应为 xess）" }
        if (-not $fgOn) { $why += "frame_generation=$iniFrameGeneration（应为开启，例如 2x）" }
        Add-Result "FAIL" "settings.ini" ($why -join "；") @($settingsItem.FullName)
    }
} else {
    Add-Result "FAIL" "settings.ini" "未找到 data\*\settings.ini（可用 -SettingsPath 指定）"
}

# ---------- 日志分析：最近一局 Play ----------
$session = @()
$sessionStartLocal = $null
$sessionFinished = $false
$sessionTimeText = "未知"
if ($logExists) {
    $lines = @(Get-Content -LiteralPath $LogPath -Encoding UTF8)
    $startIdx = -1
    for ($i = $lines.Count - 1; $i -ge 0; $i--) {
        if ($lines[$i] -match '^\[launcher\] Play (?!finished)') { $startIdx = $i; break }
    }
    if ($startIdx -lt 0) {
        Add-Result "FAIL" "最近一局 Play" "日志中未找到 '[launcher] Play ...' 启动记录"
    } else {
        $endIdx = $lines.Count - 1
        for ($i = $startIdx + 1; $i -lt $lines.Count; $i++) {
            if ($lines[$i] -match '^\[launcher\] Play finished') { $endIdx = $i; $sessionFinished = $true; break }
        }
        $session = @($lines[$startIdx..$endIdx])
        foreach ($l in $session) {
            $tm = [regex]::Match($l, '(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})')
            if ($tm.Success) {
                try {
                    $sessionStartLocal = [DateTime]::Parse($tm.Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
                    $sessionTimeText = $sessionStartLocal.ToString("yyyy-MM-dd HH:mm:ss")
                } catch {}
                break
            }
        }
        $stateText = if ($sessionFinished) { "已结束" } else { "仍在运行或未正常退出（按当前日志分析）" }
        Add-Result "INFO" "最近一局 Play" "本局开始时间（本地）：$sessionTimeText；状态：$stateText" @($lines[$startIdx])
        if ($settingsItem -and $sessionStartLocal) {
            $delta = $settingsItem.LastWriteTime - $sessionStartLocal
            if ($delta.TotalSeconds -gt 5) {
                Add-Result "WARN" "配置写入时间" ("settings.ini 最后修改于 {0}，晚于本局启动 {1}；如果是在本局运行中才切换为 XeSS，需要重新启动游戏再测。" -f $settingsItem.LastWriteTime.ToString("yyyy-MM-dd HH:mm:ss"), $sessionTimeText)
            }
        }
    }
}

if ($session.Count -gt 0) {
    # 1) 运行时识别的显卡分支
    $rdna4Line = @($session | Where-Object { $_ -match 'host device: AMD card,.*rdna4=' }) | Select-Object -First 1
    if ($rdna4Line) {
        $m = [regex]::Match($rdna4Line, 'rdna4=(true|false)')
        $rdna4 = $m.Groups[1].Value
        if ($rdna4 -eq 'false') {
            Add-Result "PASS" "RX 7000 分支" "日志显示 rdna4=false，非 RDNA4 路径已生效" @($rdna4Line)
        } else {
            Add-Result "FAIL" "RX 7000 分支" "日志显示 rdna4=true，本局是 RX 9000（RDNA4），没有覆盖 RX 7000 及更早分支" @($rdna4Line)
        }
    } else {
        Add-Result "WARN" "RX 7000 分支" "本局日志未找到 'host device: AMD card ... rdna4=' 行"
    }

    # 2) XeSS 运行库加载
    $xessFound = @($session | Where-Object { $_ -match 'XeSS: XeSS\s+[\d\.]+\s+at\s+.*libxess\.dll' })
    if ($xessFound.Count -gt 0) {
        Add-Result "PASS" "XeSS 运行库识别" "启动时已识别 XeSS 运行库" (Add-Evidence $xessFound 1)
    } else {
        Add-Result "WARN" "XeSS 运行库识别" "未找到 'XeSS: XeSS x.y.z at ...libxess.dll' 行"
    }

    # 3) 启动时设置是否已为 XeSS
    $cfgXess = @($session | Where-Object { $_ -match 'frame_generator\s*=\s*XeSS' })
    if ($cfgXess.Count -gt 0) {
        Add-Result "PASS" "启动时配置" "本局启动时 frame_generator 已是 XeSS" (Add-Evidence $cfgXess 1)
    } else {
        Add-Result "WARN" "启动时配置" "本局日志未出现 frame_generator=XeSS（可能本局启动时还不是 XeSS，或设置行未打印）"
    }

    # 4) XeSS 换链是否建立
    $xefgSwap = @($session | Where-Object { $_ -match 'larp_gpu::xefg: XeSS frame generation: its swap chain presents' })
    if ($xefgSwap.Count -gt 0) {
        $line = $xefgSwap[$xefgSwap.Count - 1]
        $m = [regex]::Match($line, 'version="([^"]+)"\s+asked=(\d+)\s+most=(\d+)\s+multiplier=(\d+)')
        if ($m.Success) {
            $ver = $m.Groups[1].Value; $asked = $m.Groups[2].Value; $most = $m.Groups[3].Value; $mul = [int]$m.Groups[4].Value
            if ($mul -ge 2) {
                Add-Result "PASS" "XeSS 换链" ("XeSS 换链已建立：version={0}，请求 {1}×，上限 {2}×，实际 {3}×" -f $ver, $asked, $most, $mul) (Add-Evidence $xefgSwap 1)
            } else {
                Add-Result "FAIL" "XeSS 换链" ("XeSS 换链已建立但倍率仅为 {0}×" -f $mul) (Add-Evidence $xefgSwap 1)
            }
        } else {
            Add-Result "PASS" "XeSS 换链" "日志出现 XeSS 换链建立行（未能解析倍率字段）" (Add-Evidence $xefgSwap 1)
        }
    } else {
        Add-Result "FAIL" "XeSS 换链" "本局日志未出现 'larp_gpu::xefg: XeSS frame generation: its swap chain presents'" (Add-Evidence @($session | Where-Object { $_ -match 'xefg|XeSS frame generation' }) 3)
    }

    # 5) 实际补帧统计
    $genLines = @($session | Where-Object { $_ -match 'larp_gpu::xefg: XeSS frame generation: (generating shown=|[\d\.]+ presents a second)' })
    $observed = $false
    $sampleGen = @()
    $maxRatio = 0.0
    foreach ($l in $genLines) {
        $m = [regex]::Match($l, '([\d\.]+) presents a second, ([\d\.]+) pictures shown')
        if ($m.Success) {
            $pres = [double]::Parse($m.Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture)
            $pics = [double]::Parse($m.Groups[2].Value, [Globalization.CultureInfo]::InvariantCulture)
            if ($pres -gt 0) {
                $ratio = $pics / $pres
                if ($ratio -gt $maxRatio) { $maxRatio = $ratio; $sampleGen = @($l) }
                if ($ratio -ge 1.5) { $observed = $true }
            }
        }
        if ($l -match 'generating shown=(\d+)') {
            $shown = [int]$Matches[1]
            if ($shown -ge 2) { $observed = $true; if ($sampleGen.Count -eq 0) { $sampleGen = @($l) } }
        }
    }
    if ($observed) {
        Add-Result "PASS" "实际补帧" ("已观察到 XeSS 实际生成帧，最高画面/提交比约 {0:N2}×" -f $maxRatio) (Add-Evidence $sampleGen 1)
    } elseif ($xefgSwap.Count -gt 0) {
        Add-Result "WARN" "实际补帧" "XeSS 换链已建立，但本局太短或未捕获到 'pictures shown' / 'generating shown' 统计；建议进游戏游玩数秒后再退出重测"
    } else {
        Add-Result "FAIL" "实际补帧" "没有 XeSS 实际生成帧的统计记录"
    }

    # 6) 不能回退到 FSR 帧生成
    $fsrRan = @($session | Where-Object {
        ($_ -match 'larp_gpu::fsrfg: FSR frame generation:') -or
        ($_ -match 'larp_gpu::dlssfg: FSR frame generation: (on|context made|proxy input)') -or
        ($_ -match 'frame generation by FSR: on') -or
        ($_ -match 'frame generation by FSR at the start')
    })
    if ($fsrRan.Count -gt 0) {
        Add-Result "FAIL" "FSR 回退检查" "本局仍出现 FSR 帧生成运行/回退痕迹，XeSS 未真正接管" (Add-Evidence $fsrRan 2)
    } else {
        Add-Result "PASS" "FSR 回退检查" "本局日志没有 FSR 帧生成运行记录"
    }

    # 7) XeSS 失败/回退提示
    $failPatterns = @(
        'XeSS frame generation: not supported on this device',
        'XeSS frame generation: its swap chain could not be made',
        'XeSS frame generation: XeLL could not be made',
        'XeSS frame generation: not loaded',
        'Intel XeSS runtime not found',
        'frame generation stays off on RX 7000 and older',
        'frame generation: Intel XeSS is chosen for the next start'
    )
    $bad = @()
    foreach ($p in $failPatterns) {
        $hit = @($session | Where-Object { $_ -match [regex]::Escape($p) })
        if ($hit.Count -gt 0) { $bad += $hit[0] }
    }
    if ($bad.Count -gt 0) {
        Add-Result "FAIL" "XeSS 失败提示" "本局出现 XeSS 初始化失败/未生效/回退提示" (Add-Evidence $bad 3)
    } else {
        Add-Result "PASS" "XeSS 失败提示" "未出现 XeSS 不受支持、换链失败、运行库缺失或回退提示"
    }

    # 8) XeLL 接管低延迟（可选信息）
    $xell = @($session | Where-Object { $_ -match 'paused while XeSS frame generation uses Intel XeLL' })
    if ($xell.Count -gt 0) {
        Add-Result "INFO" "XeLL 低延迟" "Reflex/Anti-Lag 已按预期让位给 XeLL" (Add-Evidence $xell 2)
    }

    # 9) 生成失败告警计数
    $genFail = @($session | Where-Object { $_ -match 'XeSS frame generation: generating failed' })
    if ($genFail.Count -gt 0) {
        Add-Result "WARN" "生成失败告警" ("本局出现 {0} 次 'generating failed' 告警" -f $genFail.Count) (Add-Evidence $genFail 1)
    }
}

# ---------- 输出结果 ----------
Write-Host ""
$passCount = 0; $failCount = 0; $warnCount = 0
foreach ($r in $results) {
    $color = "Gray"
    if ($r.Status -eq "PASS") { $color = "Green"; $passCount++ }
    elseif ($r.Status -eq "FAIL") { $color = "Red"; $failCount++ }
    elseif ($r.Status -eq "WARN") { $color = "Yellow"; $warnCount++ }
    Write-Host ("[{0}] {1}: {2}" -f $r.Status, $r.Name, $r.Detail) -ForegroundColor $color
    if ($r.Evidence -and $r.Evidence.Count -gt 0) {
        foreach ($e in $r.Evidence) {
            Write-Host ("       > {0}" -f $e) -ForegroundColor DarkGray
        }
    }
}

Write-Host ""
Write-Host "================================================================" -ForegroundColor Cyan
if ($failCount -eq 0) {
    Write-Host ("结论：PASS（{0} 项通过，{1} 项警告）—— XeSS 换链已在非 RDNA4 路径生效。" -f $passCount, $warnCount) -ForegroundColor Green
} else {
    Write-Host ("结论：FAIL（{0} 项失败，{1} 项通过，{2} 项警告）—— 请查看上方红色项目。" -f $failCount, $passCount, $warnCount) -ForegroundColor Red
}
Write-Host "提示：本脚本分析的是 logs\launcher.log 最近一局 Play；切换帧生成技术为“重启生效”，请确保先设置好再启动游戏。" -ForegroundColor DarkGray
Write-Host "================================================================" -ForegroundColor Cyan

if ($failCount -gt 0) { exit 1 } else { exit 0 }
