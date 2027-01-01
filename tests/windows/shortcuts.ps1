# Start menu / desktop shortcut names (dot-sourced by test.ps1).
# 0.1.0 made "Programs\clipit\clipit.lnk" (lowercase, empty icon); Windows
# paths ignore case, so a newer setup writing "Clipit\Clipit.lnk" over
# it used to keep the old names and Start showed "clipit". The setup now
# removes the old shortcuts first and makes them fresh.

$StartDir = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"

function NewLnk($path, $target, $arguments = '', $icon = '') {
    $sh = New-Object -ComObject WScript.Shell
    $l = $sh.CreateShortcut($path)
    $l.TargetPath = $target
    $l.Arguments = $arguments
    if ($icon) { $l.IconLocation = $icon }
    $l.Save()
}

function ReadLnk($path) {
    (New-Object -ComObject WScript.Shell).CreateShortcut($path)
}

# Before the install: what 0.1.0 left (lowercase folder and names, no icon),
# and an old lowercase desktop shortcut.
function OldShortcuts($exe) {
    New-Item -ItemType Directory -Force "$StartDir\clipit" | Out-Null
    NewLnk "$StartDir\clipit\clipit.lnk" $exe
    NewLnk "$StartDir\clipit\Uninstall.lnk" ($exe -replace 'clipit\.exe$', 'uninstall.exe')
    NewLnk "$env:USERPROFILE\Desktop\clipit.lnk" $exe
}

# The exact-case name of the single entry of $dir matching $name (any case).
function ExactName($dir, $name) {
    $e = Get-ChildItem -LiteralPath $dir -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -ieq $name } | Select-Object -First 1
    if ($e) { $e.Name } else { '' }
}

# After the install over OldShortcuts: capitalized folder and names, icons
# pointing at the exe, the Settings shortcut, the desktop one kept.
function ShortcutChecks($exe) {
    $folder = ExactName $StartDir 'clipit'
    Check 'shortcuts: Start menu folder is "Clipit" (exact case)' ($folder -ceq 'Clipit') "found '$folder'"
    $dir = "$StartDir\Clipit"
    $main = ExactName $dir 'clipit.lnk'
    Check 'shortcuts: "Clipit.lnk" (exact case)' ($main -ceq 'Clipit.lnk') "found '$main'"
    $l = ReadLnk "$dir\Clipit.lnk"
    Check 'shortcuts: Clipit.lnk targets the exe' ($l.TargetPath -ieq $exe) $l.TargetPath
    Check 'shortcuts: Clipit.lnk icon is the exe' ($l.IconLocation -ieq "$exe,0") $l.IconLocation
    $s = ReadLnk "$dir\Clipit Settings.lnk"
    Check 'shortcuts: "Clipit Settings.lnk" runs clipit.exe settings' ((Test-Path "$dir\Clipit Settings.lnk") -and $s.TargetPath -ieq $exe -and $s.Arguments -eq 'settings') "$($s.TargetPath) $($s.Arguments)"
    Check 'shortcuts: Clipit Settings.lnk icon is the exe' ($s.IconLocation -ieq "$exe,0") $s.IconLocation
    $u = ExactName $dir 'uninstall.lnk'
    Check 'shortcuts: Uninstall.lnk' ($u -ceq 'Uninstall.lnk') "found '$u'"
    # (A fresh install ticks "Desktop shortcut"; the upgrade checks below
    # test that an existing one decides.)
    $d = ExactName "$env:USERPROFILE\Desktop" 'clipit.lnk'
    Check 'shortcuts: the desktop shortcut is "Clipit.lnk"' ($d -ceq 'Clipit.lnk') "found '$d'"
    $dl = ReadLnk "$env:USERPROFILE\Desktop\Clipit.lnk"
    Check 'shortcuts: desktop icon is the exe' ($dl.IconLocation -ieq "$exe,0") $dl.IconLocation
}

# A silent update over an install keeps a desktop shortcut only where one
# existed: none before -> none after; an old lowercase one -> "Clipit.lnk".
# Also a lowercase Start folder holding a file of the user's own is kept
# (with the file) but renamed "Clipit". Runs $setup /S twice.
function UpgradeShortcutChecks($setup, $exe) {
    Get-ChildItem "$env:USERPROFILE\Desktop" -Filter '*.lnk' | Where-Object { $_.Name -ieq 'clipit.lnk' } | Remove-Item -Force
    $p = Start-Process $setup -ArgumentList '/S' -Wait -PassThru
    Check 'shortcuts (update): no desktop shortcut before, none after' ($p.ExitCode -eq 0 -and -not (ExactName "$env:USERPROFILE\Desktop" 'clipit.lnk')) "exit=$($p.ExitCode) found '$(ExactName "$env:USERPROFILE\Desktop" 'clipit.lnk')'"
    NewLnk "$env:USERPROFILE\Desktop\clipit.lnk" $exe
    $dir = ExactName $StartDir 'clipit'
    if ($dir) { Rename-Item "$StartDir\$dir" 'clipit-tmp'; Rename-Item "$StartDir\clipit-tmp" 'clipit' }
    else { New-Item -ItemType Directory "$StartDir\clipit" | Out-Null }
    Set-Content "$StartDir\clipit\my notes.txt" 'mine'
    $p = Start-Process $setup -ArgumentList '/S' -Wait -PassThru
    $d = ExactName "$env:USERPROFILE\Desktop" 'clipit.lnk'
    Check 'shortcuts (update): an old lowercase desktop shortcut comes back as "Clipit.lnk"' ($p.ExitCode -eq 0 -and $d -ceq 'Clipit.lnk') "exit=$($p.ExitCode) found '$d'"
    $f = ExactName $StartDir 'clipit'
    Check 'shortcuts (update): a Start folder with a user file is renamed "Clipit", the file kept' ($f -ceq 'Clipit' -and (Test-Path "$StartDir\Clipit\my notes.txt") -and (Test-Path "$StartDir\Clipit\Clipit.lnk")) "found '$f'"
    Remove-Item "$StartDir\Clipit\my notes.txt" -Force -ErrorAction SilentlyContinue
}

# After the uninstall: no shortcut of any version is left.
function ShortcutsGone {
    Check 'shortcuts: uninstall removes the Start menu folder (any case)' (-not (ExactName $StartDir 'clipit')) (ExactName $StartDir 'clipit')
    Check 'shortcuts: uninstall removes the desktop shortcut' (-not (ExactName "$env:USERPROFILE\Desktop" 'clipit.lnk'))
}
