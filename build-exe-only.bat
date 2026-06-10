@echo off
setlocal
cd /d "%~dp0"
echo Build release EXE only (no NSIS/WiX download). Run build-release.bat if you need an installer.
echo.

where node >nul 2>nul
if errorlevel 1 ( echo [ERROR] Node.js not found & pause & exit /b 1 )
where rustc >nul 2>nul
if errorlevel 1 ( echo [ERROR] Rust not found & pause & exit /b 1 )

call npm install
if errorlevel 1 ( echo [ERROR] npm install failed & pause & exit /b 1 )
call npm run build
if errorlevel 1 ( echo [ERROR] npm run build failed & pause & exit /b 1 )
call npm run tauri:build:exe
if errorlevel 1 ( echo [ERROR] tauri build --no-bundle failed & pause & exit /b 1 )

echo.
echo [OK] Output: src-tauri\target\release\notepad-plus-plus.exe
echo.
pause
endlocal
