# Builds the app icon from marke.mjs. The debug app must be running (test\app.ps1).
Set-Location $PSScriptRoot; node marke.mjs
$n = 16,20,24,32,40,48,64,128,256,512
$steps = @('alpha:1', 'size:600x600x1') + ($n | ForEach-Object { "clip:${_}x${_}"; "html:logo/symbol-$_.html"; "shot:logo/symbol-$_.png" }) + 'clip:32x32' + 'html:logo/symbol-schlaf.html' + 'shot:logo/symbol-schlaf.png' + 'html:logo/symbol-wach.html' + 'shot:logo/symbol-wach.png' + 'clip:' + 'alpha:' + 'size:1200x800' + 'app:'
node ..\test\cdp.mjs @steps
python -c "from PIL import Image as I; s=[16,20,24,32,40,48,64,128,256]; p=[I.open(f'logo/symbol-{n}.png').convert('RGBA') for n in s]; p[-1].save('../app/src-tauri/icons/icon.ico', sizes=[(n,n) for n in s], append_images=p[:-1]); I.open('logo/symbol-512.png').save('../app/src-tauri/icons/icon.png'); I.open('logo/symbol-wach.png').convert('RGBA').save('../app/src-tauri/icons/wach.png'); I.open('logo/symbol-schlaf.png').convert('RGBA').save('../app/src-tauri/icons/schlaf.png')"
Remove-Item logo\symbol-*.html
