function Find-IqlebTraces {
    param(
        [string]$Programs,
        [string]$Desktop,
        [string]$AppData,
        [string]$LocalAppData,
        [string]$Work,
        [scriptblock]$OpenKey = { param($Path) [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Path) }
    )
    $classes = "Software\Classes"
    foreach ($path in "Software\Microsoft\Windows\CurrentVersion\Uninstall\Iqleb", "$classes\Applications\iqleb-app.exe") {
        if (& $OpenKey $path) { "HKCU\$path" }
    }
    $associations = "$classes\SystemFileAssociations"
    $key = & $OpenKey $associations
    if ($key) {
        foreach ($name in $key.GetSubKeyNames()) {
            $verb = "$associations\$name\shell\ConvertWithIqleb"
            if (& $OpenKey $verb) { "HKCU\$verb" }
        }
    }
    $key = & $OpenKey $classes
    if ($key) {
        foreach ($name in @($key.GetSubKeyNames()) -like ".*") {
            if ((& $OpenKey "$classes\$name").GetValueNames() -contains "IqlebMenu") { "HKCU\$classes\$name IqlebMenu" }
        }
    }
    $key = & $OpenKey "Environment"
    if ($key) {
        foreach ($entry in "$($key.GetValue("Path"))" -split ";") {
            $dir = $entry.Trim().Trim('"').TrimEnd('\')
            if ($dir -and (($dir -split '\\')[-1] -ieq "Iqleb" -or [IO.File]::Exists("$dir\iqleb.exe") -or [IO.File]::Exists("$dir\iqleb-app.exe"))) { "user PATH entry $entry" }
        }
    }
    foreach ($path in "$Programs\Iqleb.lnk", "$Programs\Iqleb", "$Desktop\Iqleb.lnk", "$AppData\com.iqleb.desktop", "$LocalAppData\com.iqleb.desktop", "$LocalAppData\Iqleb", $Work) {
        if (Test-Path -LiteralPath $path) { $path }
    }
}
