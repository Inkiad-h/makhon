# Draws Makhon's icon (a butter-yellow tile with a mouse wheel) at every size Windows asks
# for and packs them into .ico files. Run from anywhere:  powershell -File assets\make-icons.ps1
Add-Type -AssemblyName System.Drawing

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$sizes = 16, 20, 24, 32, 40, 48, 64, 96, 128, 256

function New-RoundRect([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

function Draw-Icon([int]$s, [bool]$paused) {
    $bmp = New-Object System.Drawing.Bitmap $s, $s, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)

    if ($paused) {
        $top = [System.Drawing.Color]::FromArgb(255, 236, 236, 236); $bottom = [System.Drawing.Color]::FromArgb(255, 170, 170, 170)
        $edge = [System.Drawing.Color]::FromArgb(255, 130, 130, 130); $ink = [System.Drawing.Color]::FromArgb(255, 80, 80, 80)
        $shine = [System.Drawing.Color]::FromArgb(255, 220, 220, 220)
    } else {
        $top = [System.Drawing.Color]::FromArgb(255, 255, 231, 140); $bottom = [System.Drawing.Color]::FromArgb(255, 246, 182, 56)
        $edge = [System.Drawing.Color]::FromArgb(255, 214, 146, 36); $ink = [System.Drawing.Color]::FromArgb(255, 104, 66, 16)
        $shine = [System.Drawing.Color]::FromArgb(255, 255, 240, 186)
    }

    $m = [Math]::Max(0.5, $s * 0.05)
    $tile = New-RoundRect $m $m ($s - 2 * $m) ($s - 2 * $m) ($s * 0.24)
    $rect = New-Object System.Drawing.RectangleF 0, 0, $s, $s
    $grad = New-Object System.Drawing.Drawing2D.LinearGradientBrush $rect, $top, $bottom, 90
    $g.FillPath($grad, $tile)
    $pen = New-Object System.Drawing.Pen $edge, ([Math]::Max(1.0, $s / 40.0))
    $g.DrawPath($pen, $tile)

    # Mouse wheel: a deep-brown capsule with a butter highlight gliding through it.
    $cw = [Math]::Max(4.0, $s * 0.30); $ch = $s * 0.56
    $cx = ($s - $cw) / 2; $cy = ($s - $ch) / 2
    $cap = New-RoundRect $cx $cy $cw $ch ($cw / 2)
    $g.FillPath((New-Object System.Drawing.SolidBrush $ink), $cap)
    $hw = $cw * 0.42; $hh = $ch * 0.34
    $hl = New-RoundRect ($cx + ($cw - $hw) / 2) ($cy + $ch * 0.16) $hw $hh ($hw / 2)
    $g.FillPath((New-Object System.Drawing.SolidBrush $shine), $hl)

    $g.Dispose()
    return $bmp
}

function Write-Ico([string]$path, [bool]$paused) {
    $pngs = foreach ($s in $sizes) {
        $bmp = Draw-Icon $s $paused
        $ms = New-Object System.IO.MemoryStream
        $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
        , @($s, $ms.ToArray())
    }
    $out = New-Object System.IO.MemoryStream
    $w = New-Object System.IO.BinaryWriter $out
    $w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]$pngs.Count)
    $offset = 6 + 16 * $pngs.Count
    foreach ($p in $pngs) {
        $s = $p[0]; $bytes = $p[1]
        $dim = if ($s -ge 256) { 0 } else { $s }
        $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
        $w.Write([UInt16]1); $w.Write([UInt16]32)
        $w.Write([UInt32]$bytes.Length); $w.Write([UInt32]$offset)
        $offset += $bytes.Length
    }
    foreach ($p in $pngs) { $w.Write([byte[]]$p[1]) }
    $w.Flush()
    [System.IO.File]::WriteAllBytes($path, $out.ToArray())
}

Write-Ico (Join-Path $here 'makhon.ico') $false
Write-Ico (Join-Path $here 'makhon-paused.ico') $true
$big = Draw-Icon 256 $false
$big.Save((Join-Path $here 'makhon.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$big.Dispose()
Write-Output "icons written to $here"
