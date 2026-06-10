@echo off
setlocal
echo ========================================
echo   Stop Cargo (free package cache lock)
echo ========================================
echo.
echo This force-closes all cargo.exe processes.
echo Use when build shows: Blocking waiting for file lock on package cache
echo.
echo Close other terminals that run cargo/rustc if you can, then press Ctrl+C to cancel, or
pause

taskkill /F /IM cargo.exe 2>nul
if errorlevel 1 (
    echo No running cargo.exe found (or access denied).
) else (
    echo cargo.exe processes were terminated.
)
echo.
echo Now run build-release.bat again. Prefer closing Cursor/VSCode first to avoid rust-analyzer restarting cargo.
pause
endlocal
