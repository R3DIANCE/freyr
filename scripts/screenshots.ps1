# Regenerates the app screenshots used by the README and the website
# (site/src/assets/app-dark.webp, app-light.webp) from the sample-data build.
#
#   powershell -File scripts/screenshots.ps1
#
# Windows only. The demo build goes to its own target dir (target/demo) so a
# normal build, which would show real mail, can never be captured by mistake.
# Needs Bun (for sharp, a site dev dependency) to write WebP.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$demoDir = Join-Path $root "target\demo"
$exe = Join-Path $demoDir "release\freyr.exe"
$assets = Join-Path $root "site\src\assets"
$tmp = Join-Path ([IO.Path]::GetTempPath()) "freyr-shots"
New-Item -ItemType Directory -Force $tmp | Out-Null

cargo build --release -p freyr --features demo --target-dir $demoDir --manifest-path (Join-Path $root "Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "demo build failed" }

Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @"
using System; using System.Drawing; using System.Runtime.InteropServices;
public static class FreyrShot {
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  public struct RECT { public int L, T, R, B; }
  // PrintWindow includes the 8px invisible resize border on the left: crop it.
  public static void Save(IntPtr h, string path) {
    RECT r; GetWindowRect(h, out r);
    using (var bmp = new Bitmap(r.R - r.L, r.B - r.T)) {
      using (var g = Graphics.FromImage(bmp)) { var dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); }
      int w = Math.Min(1280, bmp.Width - 8), hh = Math.Min(800, bmp.Height - 8);
      using (var crop = bmp.Clone(new Rectangle(8, 0, w, hh), bmp.PixelFormat)) crop.Save(path);
    }
  }
}
"@

foreach ($theme in "dark", "light") {
  $env:FREYR_MESSAGE = "5"          # the "Photos from the weekend" sample: links, an image, RTL text
  $env:FREYR_THEME = $theme
  $p = Start-Process $exe -PassThru
  Start-Sleep -Seconds 4
  $p.Refresh()
  [FreyrShot]::Save($p.MainWindowHandle, (Join-Path $tmp "app-$theme.png"))
  Stop-Process -Id $p.Id
  Start-Sleep -Milliseconds 500
}
Remove-Item Env:FREYR_MESSAGE, Env:FREYR_THEME

Push-Location (Join-Path $root "site")
try {
  foreach ($theme in "dark", "light") {
    $src = (Join-Path $tmp "app-$theme.png") -replace '\\', '/'
    $dst = (Join-Path $assets "app-$theme.webp") -replace '\\', '/'
    bun -e "await (await import('sharp')).default('$src').webp({ quality: 85 }).toFile('$dst')"
    if ($LASTEXITCODE -ne 0) { throw "WebP conversion failed" }
    Write-Host "wrote $dst"
  }
} finally { Pop-Location }
