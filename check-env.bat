@echo off
setlocal
cd /d "%~dp0"

echo ========================================
echo   Environment check
echo ========================================
echo.

echo [Current directory]
echo %cd%
echo.

echo [Script path]
echo %~dp0
echo.

echo [Node.js]
where node >nul 2>nul
if errorlevel 1 (
    echo [MISSING] node not in PATH
) else (
    echo [OK] node:
    where node
    node --version
)
echo.

echo [npm]
where npm >nul 2>nul
if errorlevel 1 (
    echo [MISSING] npm not in PATH
) else (
    echo [OK] npm:
    where npm
    npm --version
)
echo.

echo [Rust rustc]
where rustc >nul 2>nul
if errorlevel 1 (
    echo [MISSING] rustc not in PATH
) else (
    echo [OK] rustc:
    where rustc
    rustc --version
)
echo.

echo [Cargo]
where cargo >nul 2>nul
if errorlevel 1 (
    echo [MISSING] cargo not in PATH
) else (
    echo [OK] cargo:
    where cargo
    cargo --version
)
echo.

echo [Project files]
if exist "package.json" (echo [OK] package.json) else (echo [MISSING] package.json)
if exist "src-tauri" (echo [OK] src-tauri folder) else (echo [MISSING] src-tauri folder)
echo.

echo [PATH]
echo %PATH%
echo.

pause
endlocal
