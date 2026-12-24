@echo off
chcp 65001 >nul
cd /d "%~dp0"
if exist session-server.exe (
    session-server.exe
    if errorlevel 1 pause
    exit /b
)
where cargo >nul 2>nul
if errorlevel 1 (
    echo This is the source repository, not the Windows game package.
    echo Download Session-v2-win64.zip from the latest successful Session v2 Windows workflow:
    echo https://github.com/SimarglGod/session-local-host-game/actions/workflows/session-v2.yml
    echo Extract the entire ZIP, then run its start.bat.
    echo Legacy Python prototype: start-legacy.bat
    pause
    exit /b 1
)
cargo run --manifest-path server-v2/Cargo.toml --release --locked
if errorlevel 1 pause
