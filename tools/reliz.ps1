# PR #11 main'ga qo'shilgach, 0.4.5 ni kompyuterdagi kalit bilan chiqaradi.
#   irm https://raw.githubusercontent.com/mirkomilcoder/veluna/claude/nashr-0.4.5/tools/reliz.ps1 | iex
& {
    $ErrorActionPreference = 'Stop'

    function Yur([scriptblock]$ish, $xato) {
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

    Write-Host "`nchiqar.ps1 qidirilmoqda (bir necha daqiqa olishi mumkin)" -ForegroundColor Cyan
    $joylar = @(Join-Path ([Environment]::GetFolderPath('Desktop')) 'VELUNA'; $env:USERPROFILE) + @(
        Get-PSDrive -PSProvider FileSystem | Where-Object { $_.Free -gt 0 } | ForEach-Object { $_.Root })
    $skript = $null
    foreach ($qayer in $joylar) {
        $skript = Get-ChildItem $qayer -Recurse -Filter 'chiqar.ps1' -File -ErrorAction SilentlyContinue |
            Where-Object { $_.Directory.Name -eq 'ornatish' -and (Test-Path (Join-Path $_.Directory.Parent.FullName '.git')) } |
            Select-Object -First 1
        if ($skript) { break }
    }
    if (-not $skript) {
        throw "Bu kompyuterda ornatish\chiqar.ps1 yo'q. Reliz avval qaysi kompyuterda chiqqan bo'lsa, shu buyruqni o'sha yerda bering."
    }
    $loyiha = $skript.Directory.Parent.FullName
    Write-Host "Loyiha: $loyiha" -ForegroundColor Green

    Push-Location $loyiha
    try {
        Yur { git fetch origin } "GitHub'ga ulanib bo'lmadi."
        $versiya = (git show origin/main:Cargo.toml | Select-String '^version = "(.+)"').Matches[0].Groups[1].Value
        if ($versiya -ne '0.4.5') {
            Start-Process 'https://github.com/mirkomilcoder/veluna/pull/11'
            throw "main'da hali $versiya turibdi. Ochilgan sahifada PR #11 ni main'ga qo'shing, keyin buyruqni qayta bering."
        }

        # Push qilinmagan ishing yo'qolmasin: hammasi zaxira branchda qoladi.
        $zaxira = 'zaxira-' + (Get-Date -Format 'yyyyMMdd-HHmmss')
        Yur { git switch -c $zaxira } 'Zaxira ochilmadi.'
        if (git status --porcelain '--untracked-files=no') {
            Yur { git commit -a -m 'Reliz oldidan zaxira' } "O'zgarishlar zaxiraga olinmadi."
        }
        $ortiqcha = @(git log --oneline "origin/main..$zaxira")
        if ($ortiqcha.Count) {
            Write-Host "`nBu ishlaring GitHub'da yo'q va 0.4.5 ga kirmaydi:" -ForegroundColor Yellow
            $ortiqcha | ForEach-Object { Write-Host "  $_" }
            Write-Host "Ular '$zaxira' branchida saqlandi."
        }
        Yur { git switch -C main origin/main } "main ochilmadi. '$zaxira' da hammasi joyida."

        $javob = Read-Host "`n0.4.5 HAMMA foydalanuvchilarga chiqadi. O'zingda sinab ko'rdingmi va chiqaraymi? (ha/yo'q)"
        if ($javob.Trim() -ne 'ha') { Write-Host 'Chiqarilmadi.'; return }
        & $skript.FullName
    } finally { Pop-Location }
}
