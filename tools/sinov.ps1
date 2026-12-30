# Veluna'ni o'z kompyuteringda yig'ib, sinash uchun o'rnatuvchi yasaydi.
# Hech narsani chiqarmaydi va eski loyiha papkangga tegmaydi.
#   irm https://raw.githubusercontent.com/mirkomilcoder/veluna/claude/nashr-0.4.5/tools/sinov.ps1 | iex
& {
    $ErrorActionPreference = 'Stop'
    $branch = 'claude/nashr-0.4.5'
    $url = 'https://github.com/mirkomilcoder/veluna.git'
    $joy = Join-Path $env:USERPROFILE 'veluna-sinov'

    function Kerak($nom, $qayerdan) {
        if (-not (Get-Command $nom -ErrorAction SilentlyContinue)) {
            throw "$nom o'rnatilmagan. $qayerdan dan o'rnatib, PowerShell'ni qayta oching."
        }
    }
    function Yur([scriptblock]$ish, $xato) {
        # Dasturlar ogohlantirishni ham xato oqimiga yozadi: natijaga qaraymiz.
        $ErrorActionPreference = 'Continue'
        & $ish
        if ($LASTEXITCODE -ne 0) { throw $xato }
    }

    # Rust va yig'ish dasturlari alohida papkada turgan bo'lsa, shu oynaga ulanadi.
    $asbob = Join-Path $env:USERPROFILE 'veluna-tools'
    if (Test-Path (Join-Path $asbob 'cargo\bin\cargo.exe')) {
        $env:CARGO_HOME = Join-Path $asbob 'cargo'
        $env:RUSTUP_HOME = Join-Path $asbob 'rustup'
        $binlar = @(Join-Path $asbob 'cargo\bin')
        $kerakli = 'x86_64-w64-mingw32-clang.exe', 'node.exe', 'npm.cmd', 'git.exe'
        $binlar += Get-ChildItem $asbob -Recurse -File -ErrorAction SilentlyContinue |
            Where-Object { $kerakli -contains $_.Name -and $_.FullName -notmatch 'node_modules' } |
            ForEach-Object { $_.DirectoryName } | Select-Object -Unique
        $env:Path = ($binlar -join ';') + ';' + $env:Path
        Write-Host "Asboblar: $asbob" -ForegroundColor Green
    }

    Kerak 'git' 'https://git-scm.com'
    Kerak 'cargo' 'https://rustup.rs'
    Kerak 'npm.cmd' 'https://nodejs.org'

    Write-Host "`n1/5  Kod olinmoqda: $joy" -ForegroundColor Cyan
    if (-not (Test-Path (Join-Path $joy '.git'))) {
        Yur { git clone --branch $branch $url $joy } "Kod olinmadi. Internetni tekshiring."
    } else {
        Yur { git -C $joy fetch origin $branch } "Kod yangilanmadi. Internetni tekshiring."
        Yur { git -C $joy checkout --detach FETCH_HEAD } "Kod yangilanmadi: $joy ichida o'zgargan fayl bor."
    }

    # Yig'ish sozlamasi repoda turmaydi: eski loyihadan olinadi.
    $eski = Join-Path ([Environment]::GetFolderPath('Desktop')) 'VELUNA\.cargo\config.toml'
    if (Test-Path $eski) {
        New-Item (Join-Path $joy '.cargo') -ItemType Directory -Force | Out-Null
        Copy-Item $eski (Join-Path $joy '.cargo\config.toml') -Force
    }
    $eskiJoy = $env:CARGO_TARGET_DIR
    $env:CARGO_TARGET_DIR = Join-Path $joy 'target'

    Push-Location $joy
    try {
        Write-Host "`n2/5  Testlar (birinchi marta uzoq davom etadi)" -ForegroundColor Cyan
        Yur { cargo test --workspace --exclude veluna-settings --exclude veluna-setup } "Test o'tmadi. Yuqoridagi matnni Claude'ga yuboring."

        Write-Host "`n3/5  Sozlamalar ilovasi" -ForegroundColor Cyan
        Push-Location 'apps\settings'
        try {
            Yur { npx.cmd -y pnpm@10 install --frozen-lockfile } "Kutubxonalar o'rnatilmadi."
            Yur { npx.cmd -y pnpm@10 tauri build --no-bundle } "Sozlamalar yig'ilmadi."
        } finally { Pop-Location }

        Write-Host "`n4/5  Dastur" -ForegroundColor Cyan
        Yur { cargo build --release -p veluna -p veluna-hook -p veluna-setup } "Dastur yig'ilmadi."

        Write-Host "`n5/5  O'rnatuvchi" -ForegroundColor Cyan
        $chiqqan = Join-Path $joy 'target\release'
        $yuklovchi = Get-ChildItem (Join-Path $chiqqan 'build') -Recurse -Filter 'WebView2Loader.dll' |
            Where-Object { $_.FullName -match 'x64' } | Select-Object -First 1
        if (-not $yuklovchi) { throw 'WebView2Loader.dll topilmadi.' }
        $fayllar = [ordered]@{
            'LICENSE'            = Join-Path $joy 'LICENSE'
            'ochir.ps1'          = Join-Path $joy 'tools\ochir.ps1'
            'WebView2Loader.dll' = $yuklovchi.FullName
        }
        foreach ($nom in 'veluna.exe', 'veluna-settings.exe', 'veluna_hook.dll') {
            $fayllar[$nom] = Join-Path $chiqqan $nom
        }
        foreach ($rasm in Get-ChildItem (Join-Path $joy 'apps\settings\wallpapers') -File) {
            $fayllar["wallpapers/$($rasm.Name)"] = $rasm.FullName
        }
        Add-Type -AssemblyName 'System.IO.Compression', 'System.IO.Compression.FileSystem'
        $zip = Join-Path $env:TEMP 'veluna-sinov.zip'
        if (Test-Path $zip) { Remove-Item $zip }
        $arxiv = [IO.Compression.ZipFile]::Open($zip, 'Create')
        try {
            foreach ($bir in $fayllar.GetEnumerator()) {
                [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($arxiv, $bir.Value, $bir.Key)
            }
        } finally { $arxiv.Dispose() }
        $ichi = [IO.File]::ReadAllBytes($zip)
        $tayyor = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Veluna-sinov-0.4.5.exe'
        $oqim = [IO.File]::Create($tayyor)
        try {
            foreach ($bolak in
                [IO.File]::ReadAllBytes((Join-Path $chiqqan 'Veluna-Setup.exe')),
                $ichi,
                [Text.Encoding]::ASCII.GetBytes('VELUNAZ1'),
                [BitConverter]::GetBytes([uint64]$ichi.Length)) {
                $oqim.Write($bolak, 0, $bolak.Length)
            }
        } finally { $oqim.Dispose() }
        Remove-Item $zip
        Write-Host "`nTAYYOR: $tayyor" -ForegroundColor Green
        Write-Host 'Uni ochib, yangi Veluna ni sinab ko''ring. Yoqmasa, eski o''rnatuvchini qayta oching.'
    } finally {
        Pop-Location
        $env:CARGO_TARGET_DIR = $eskiJoy
    }
}
