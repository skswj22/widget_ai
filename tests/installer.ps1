[CmdletBinding()]
param(
    [ValidateSet('Hooks','Package','Staged','Install','Uninstall')]
    [string]$Mode = 'Package',
    [string]$Installer,
    [string]$SevenZip
)
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$manifest = Join-Path $project 'src-tauri/Cargo.toml'
$target = (cargo metadata --manifest-path $manifest --no-deps --format-version 1 | ConvertFrom-Json).target_directory
if ($LASTEXITCODE -ne 0) { throw 'Cargo 대상 폴더를 확인할 수 없습니다.' }
$release = Join-Path $target 'release'
$files = @('widget_ai.exe', 'widget-statusline.exe')
if ($Mode -eq 'Hooks') {
    # Runs the real hooks in a stand-in installer. It only touches a temporary folder and registry key.
    $nsis = Get-ChildItem (Join-Path $env:LOCALAPPDATA 'tauri') -Filter 'NSIS*' -Directory |
        ForEach-Object { Join-Path $_.FullName 'makensis.exe' } | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (!$nsis) { throw '먼저 npm run build:installer로 NSIS를 준비하세요.' }
    $dir = (New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('widget-hooks-' + [guid]::NewGuid()))).FullName
    $runKey = 'Software\widget_ai-hooks-' + [guid]::NewGuid()
    try {
        $nsi = Join-Path $PSScriptRoot 'hooks.nsi'
        $hooks = Join-Path $project 'src-tauri/installer/hooks.nsh'
        & $nsis /V1 /INPUTCHARSET UTF8 "/DHOOKS=$hooks" "/DOUT=$dir" '/DSTUB' $nsi
        if ($LASTEXITCODE -ne 0) { throw '모의 앱 컴파일 실패' }
        & $nsis /V1 /INPUTCHARSET UTF8 "/DHOOKS=$hooks" "/DOUT=$dir" "/DWIDGET_RUN_KEY=$runKey" $nsi
        if ($LASTEXITCODE -ne 0) { throw '설치 훅 컴파일 실패' }
        $log = Join-Path $dir 'calls.log'
        $app = Join-Path $dir 'app'
        $helper = Join-Path $app 'widget-statusline.exe'
        $data = Join-Path $dir 'local/widget_ai'
        $env:LOCALAPPDATA = Join-Path $dir 'local'
        function Invoke-Step([string]$name, [string]$exe, [string]$flags, [int]$code, [string]$calls, [bool]$kept) {
            Remove-Item $log -ErrorAction SilentlyContinue
            $proc = Start-Process $exe -ArgumentList $flags -Wait -PassThru
            $actual = (Get-Content $log -ErrorAction SilentlyContinue) -join '|'
            if ($proc.ExitCode -ne $code -or $actual -ne $calls -or (Test-Path "$helper") -ne $kept) {
                throw "$name 실패: 종료 코드 $($proc.ExitCode), 호출 '$actual', 보조 파일 $(Test-Path "$helper")"
            }
            Write-Output "${name}: 통과"
        }
        $setup = Join-Path $dir 'setup.exe'
        $remove = Join-Path $app 'uninstall.exe'
        Invoke-Step 'install_finishes_link' $setup "/S /D=$app" 0 '--finish-install' $true
        Invoke-Step 'update_keeps_link' $remove "/S /UPDATE _?=$app" 0 '' $false
        Invoke-Step 'install_again' $setup "/S /D=$app" 0 '--finish-install' $true
        Invoke-Step 'replace_marks_link' $remove "/S _?=$app" 0 '--prepare-uninstall --reinstalling' $false
        Invoke-Step 'install_after_replace' $setup "/S /D=$app" 0 '--finish-install' $true
        Set-Content "$dir/fail" ''
        Invoke-Step 'failed_restore_stops_replace' $remove "/S _?=$app" 1 '--prepare-uninstall --reinstalling' $true
        Remove-Item "$dir/fail"
        # Claude can be running the helper at any moment.
        function Start-Helper {
            Copy-Item "$env:WINDIR/System32/PING.EXE" $helper -Force
            Start-Process $helper -ArgumentList '-n 60 127.0.0.1' -PassThru -WindowStyle Hidden
        }
        $busy = Start-Helper
        try {
            Invoke-Step 'update_replaces_busy_helper' $setup "/S /D=$app" 0 '--finish-install' $true
            if ((Get-FileHash $helper).Hash -ne (Get-FileHash "$dir/app.exe").Hash) { throw '사용 중인 보조 프로그램이 교체되지 않았습니다.' }
        } finally { Stop-Process $busy -ErrorAction SilentlyContinue }
        $busy = Start-Helper
        try {
            Invoke-Step 'uninstall_removes_busy_helper' $remove "/S _?=$app" 0 '--prepare-uninstall --reinstalling' $false
        } finally { Stop-Process $busy -ErrorAction SilentlyContinue }
        $null = New-Item -ItemType Directory -Force $data
        foreach ($name in 'modes.json','claude-limits.json') { Set-Content "$data/$name" '{}' }
        Invoke-Step 'install_before_data' $setup "/S /D=$app" 0 '--finish-install' $true
        Invoke-Step 'uninstall_keeps_data' $remove "/S _?=$app" 0 '--prepare-uninstall --reinstalling' $false
        if (!(Test-Path "$data/modes.json")) { throw '선택하지 않은 앱 데이터가 지워졌습니다.' }
        Invoke-Step 'install_with_data' $setup "/S /D=$app" 0 '--finish-install' $true
        Invoke-Step 'uninstall_deletes_data' $remove "/S /DELETEAPPDATA _?=$app" 0 '--prepare-uninstall --reinstalling' $false
        if (Test-Path $data) { throw '앱 데이터가 남았습니다.' }
        Invoke-Step 'install_last' $setup "/S /D=$app" 0 '--finish-install' $true
        # The temporary copy keeps running after the first process ends.
        Remove-Item $log
        Start-Process $remove -ArgumentList '/S' -Wait
        for ($i = 0; $i -lt 100 -and (Test-Path "$helper"); $i++) { Start-Sleep -Milliseconds 100 }
        if ((Test-Path "$helper") -or (Get-Content $log) -ne '--prepare-uninstall') { throw 'plain_uninstall 실패' }
        Write-Output 'plain_uninstall: 통과'
        Start-Process $setup -ArgumentList '/S /DEFAULTDIR' -Wait
        if ((Get-Content "$dir/default.txt") -ne (Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs\widget_ai')) { throw 'default_directory 실패' }
        Write-Output 'default_directory: 통과'
        function Test-Autostart([string]$name, [string]$before, [string]$flags, [string]$after) {
            $null = New-Item "HKCU:\$runKey" -Force
            if ($before) { Set-ItemProperty "HKCU:\$runKey" 'widget_ai' $before }
            Start-Process $setup -ArgumentList "/S $flags /D=$app" -Wait
            $actual = (Get-Item "HKCU:\$runKey").GetValue('widget_ai')
            if ("$actual" -ne $after) { throw "$name 실패: '$actual'" }
            Write-Output "${name}: 통과"
        }
        Test-Autostart 'silent_update_leaves_autostart' '"C:\Old\app.exe"' '' '"C:\Old\app.exe"'
        Test-Autostart 'replace_keeps_autostart_off' '' '/REPLACE' ''
        Test-Autostart 'replace_keeps_autostart' '"C:\Old\app.exe"' '/REPLACE' "`"$app\app.exe`""
    } finally {
        Remove-Item -LiteralPath $dir -Recurse -Force
        Remove-Item "HKCU:\$runKey" -Recurse -ErrorAction SilentlyContinue
    }
    return
}
if (!$Installer) {
    $packages = @(Get-ChildItem (Join-Path $release 'bundle/nsis') -Filter '*-setup.exe' -File -ErrorAction SilentlyContinue)
    if ($packages.Count -ne 1) { throw 'package_has_helper: 설치 파일이 하나여야 합니다.' }
    $Installer = $packages[0].FullName
}
function Check-Binaries([string]$folder) {
    foreach ($name in $files) {
        $actual = Join-Path $folder $name
        $expected = Join-Path $release $name
        $bytes = [IO.File]::ReadAllBytes($expected)
        if ($name -eq 'widget_ai.exe') {
            # Tauri marks the bundled executable as NSIS and resets the release binary afterwards.
            $marker = '__TAURI_BUNDLE_TYPE_VAR_UNK'
            $offset = [Text.Encoding]::ASCII.GetString($bytes).IndexOf($marker, [StringComparison]::Ordinal)
            if ($offset -lt 0) { throw 'Tauri 번들 표시를 찾지 못했습니다.' }
            [Text.Encoding]::ASCII.GetBytes('NSS').CopyTo($bytes, $offset + $marker.Length - 3)
        }
        $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
        if (!(Test-Path -LiteralPath $actual) -or (Get-FileHash $actual).Hash -ne $hash) {
            throw "package_has_helper: $name 파일이 빌드 결과와 다릅니다."
        }
    }
}
function Test-Restore([string]$folder, [string]$settings) {
    $app = Join-Path $folder 'widget_ai.exe'
    $helper = Join-Path $folder 'widget-statusline.exe'
    $original = 'pwsh.exe -NoProfile -File "C:/Scripts/statusline.ps1"'
    $link = @{statusLine = @{type='command';command='"' + $helper + '" ' + $original}; theme='dark'}
    $link | ConvertTo-Json -Depth 4 | Set-Content $settings
    $hash = (Get-FileHash $settings).Hash
    $file = Get-Item $settings
    $file.IsReadOnly = $true
    try {
        $proc = Start-Process $app -ArgumentList '--prepare-uninstall' -Wait -PassThru
        if ($proc.ExitCode -eq 0 -or !(Test-Path $helper) -or (Get-FileHash $settings).Hash -ne $hash) {
            throw 'block_uninstall_on_restore_failure: 복원 실패 시 원본을 보존해야 합니다.'
        }
    } finally { $file.IsReadOnly = $false }
    Write-Output 'block_uninstall_on_restore_failure: 통과'
    $proc = Start-Process $app -ArgumentList '--prepare-uninstall' -Wait -PassThru
    $restored = Get-Content $settings -Raw | ConvertFrom-Json
    if ($proc.ExitCode -ne 0 -or $restored.statusLine.command -ne $original -or $restored.theme -ne 'dark') {
        throw 'uninstall_restores_only_link: 상태줄 복원 실패'
    }
    Write-Output 'uninstall_restores_only_link: 통과'
}
if ($Mode -in 'Package','Staged') {
    if (!$SevenZip) { $SevenZip = (Get-Command 7z.exe -ErrorAction Stop).Source }
    $dir = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('widget-package-' + [guid]::NewGuid()))
    try {
        $entries = & $SevenZip l -slt $Installer
        foreach ($name in $files) {
            if (@($entries -eq "Path = $name").Count -ne 1) { throw "$name 파일이 정확히 하나여야 합니다." }
        }
        & $SevenZip x $Installer "-o$($dir.FullName)" -y | Out-Null
        if ($LASTEXITCODE -ne 0) { throw '설치 파일을 열지 못했습니다.' }
        Check-Binaries $dir.FullName
        if ($Mode -eq 'Staged') {
            $env:CLAUDE_CONFIG_DIR = Join-Path $dir.FullName '.claude'
            $env:LOCALAPPDATA = Join-Path $dir.FullName 'local'
            $null = New-Item -Type Directory $env:CLAUDE_CONFIG_DIR, $env:LOCALAPPDATA
            $settings = Join-Path $env:CLAUDE_CONFIG_DIR 'settings.json'
            $helper = Join-Path $dir.FullName 'widget-statusline.exe'
            $meta = New-Item -Type Directory (Join-Path $env:LOCALAPPDATA 'widget_ai')
            $registered = @{type='command';command=$helper.Replace('\','/') + ' --managed $BASH$PSHOME; exit $LASTEXITCODE'}
            $original = @{type='command';command='echo widget-test'}
            @{statusLine=$registered} | ConvertTo-Json | Set-Content $settings
            @{settings=$settings;registered=$registered;original=$original} |
                ConvertTo-Json | Set-Content (Join-Path $meta.FullName 'claude-link.json')
            $result = '{}' | powershell.exe -NoProfile -Command $registered.command
            if ($LASTEXITCODE -ne 0 -or $result -ne 'widget-test') { throw '기존 상태줄 출력 실패' }
            $proc = Start-Process (Join-Path $dir.FullName 'widget_ai.exe') -ArgumentList '--prepare-uninstall' -Wait -PassThru
            if ($proc.ExitCode -ne 0 -or (Get-Content $settings -Raw | ConvertFrom-Json).statusLine.command -ne $original.command) {
                throw '관리 중인 상태줄 복원 실패'
            }
            Write-Output 'managed_statusline: 통과'
            @{statusLine=$registered} | ConvertTo-Json | Set-Content $settings
            @{settings=$settings;registered=$registered;original=$original} |
                ConvertTo-Json | Set-Content (Join-Path $meta.FullName 'claude-link.json')
            $app = Join-Path $dir.FullName 'widget_ai.exe'
            foreach ($step in @('--prepare-uninstall --reinstalling', $original.command), @('--finish-install', $registered.command)) {
                $proc = Start-Process $app -ArgumentList $step[0] -Wait -PassThru
                if ($proc.ExitCode -ne 0 -or (Get-Content $settings -Raw | ConvertFrom-Json).statusLine.command -ne $step[1]) {
                    throw "replace_keeps_link: $($step[0]) 실패"
                }
            }
            Write-Output 'replace_keeps_link: 통과'
            Remove-Item (Join-Path $meta.FullName 'claude-link.json')
            Test-Restore $dir.FullName (Join-Path $env:CLAUDE_CONFIG_DIR 'settings.json')
        }
        Write-Output 'package_has_helper: 두 실행 파일 모두 빌드 결과와 일치합니다.'
    } finally {
        Remove-Item -LiteralPath $dir.FullName -Recurse -Force
    }
    return
}
# The NSIS installer creates shortcuts and a per-user uninstall entry.
if ($env:WIDGET_AI_TEST_PROFILE -ne 'isolated') {
    throw '설치 및 제거 시험은 격리된 Windows 테스트 계정에서만 실행합니다.'
}
$install = Join-Path $env:LOCALAPPDATA 'Programs/widget_ai'
$settings = Join-Path $env:USERPROFILE '.claude/settings.json'
$state = Join-Path $env:LOCALAPPDATA 'widget_ai/modes.json'
if ((Test-Path $settings) -or (Test-Path $install) -or (Test-Path $state)) {
    throw '비어 있는 테스트 계정이 필요합니다.'
}
function Run-Installer([string]$exe, [string]$flags) {
    $proc = Start-Process -FilePath $exe -ArgumentList $flags -Wait -PassThru
    if ($proc.ExitCode -ne 0) { throw "설치 프로그램 종료 코드 $($proc.ExitCode)" }
}
Run-Installer $Installer '/S'
Check-Binaries $install
if (Test-Path $settings) { throw 'fresh_install_unchanged: Claude 설정이 생성됐습니다.' }
Write-Output 'fresh_install_unchanged: 통과'
$null = New-Item -ItemType Directory -Force (Split-Path $settings), (Split-Path $state)
$helper = Join-Path $install 'widget-statusline.exe'
$original = 'pwsh.exe -NoProfile -File "C:/Scripts/statusline.ps1"'
$link = @{statusLine = @{type='command';command='"' + $helper + '" ' + $original}}
$link | ConvertTo-Json -Depth 4 | Set-Content $settings
'{"desktop":false,"taskbar":true,"position":[10,20]}' | Set-Content $state
$hash = (Get-FileHash $settings).Hash
$modeHash = (Get-FileHash $state).Hash
Run-Installer $Installer '/S /UPDATE'
Check-Binaries $install
if ((Get-FileHash $settings).Hash -ne $hash -or (Get-FileHash $state).Hash -ne $modeHash) {
    throw 'same_path_upgrade: 기존 사용자 설정이 달라졌습니다.'
}
Write-Output 'same_path_upgrade: 통과'
if ($Mode -eq 'Uninstall') {
    Test-Restore $install $settings
    $link | ConvertTo-Json -Depth 4 | Set-Content $settings
    $uninstaller = Join-Path $install 'uninstall.exe'
    $file = Get-Item $settings
    $file.IsReadOnly = $true
    try {
        # Without _?= the uninstaller hands over to a temporary copy and always returns 0.
        $proc = Start-Process $uninstaller -ArgumentList "/S _?=$install" -Wait -PassThru
        if ($proc.ExitCode -eq 0 -or !(Test-Path $helper) -or !(Test-Path $uninstaller)) {
            throw '복원 실패 후에도 제거가 진행되었습니다.'
        }
    } finally { $file.IsReadOnly = $false }
    Run-Installer $uninstaller '/S'
    for ($i = 0; $i -lt 100 -and (Test-Path $install); $i++) { Start-Sleep -Milliseconds 100 }
    if ((Test-Path $helper) -or (Get-Content $settings -Raw | ConvertFrom-Json).statusLine.command -ne $original) {
        throw '제거 후 상태줄 복원 실패'
    }
    Write-Output 'uninstall: 통과'
}
