@echo off
setlocal
cd /d "%~dp0"

REM Daily development: Vite + Tauri reload. No NSIS, no reinstalling the app.
where node >nul 2>nul
if errorlevel 1 (
    echo [ERROR] Node.js not found.
    pause
    exit /b 1
)
where rustc >nul 2>nul
if errorlevel 1 (
    echo [ERROR] Rust not found.
    pause
    exit /b 1
)

echo [dev] npm run tauri:dev  (close this window to stop)
echo [dev] Edit src/ or src-tauri/src/ then save; frontend hot-reloads, Rust rebuilds on change.
echo.
call npm run tauri:dev
pause
endlocal
