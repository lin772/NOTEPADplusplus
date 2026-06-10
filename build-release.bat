@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0"
if errorlevel 1 (
  echo [ERROR] cd to script folder failed.
  pause
  exit /b 1
)

if /i "%~1"=="help" goto :usage
if /i "%~1"=="-h" goto :usage
if /i "%~1"=="/?" goto :usage

set "MODE=nsis"
if /i "%~1"=="exe" set "MODE=exe"
if not "%~1"=="" if /i not "%~1"=="exe" goto :usage

if not exist "package.json" (
  echo [ERROR] package.json not found: %cd%
  pause
  exit /b 1
)
if not exist "src-tauri\Cargo.toml" (
  echo [ERROR] src-tauri\Cargo.toml not found.
  pause
  exit /b 1
)

echo ========================================
echo   Notepad++ release build (Tauri)
echo ========================================
echo.
echo Dir: %cd%
if "!MODE!"=="exe" (
  echo Mode: EXE only (no NSIS download)
) else (
  echo Mode: NSIS installer (needs network for tools on first run)
)
echo.

where node >nul 2>nul
if errorlevel 1 (
  echo [ERROR] Node.js not found.
  pause
  exit /b 1
)
echo [OK] node

where rustc >nul 2>nul
if errorlevel 1 (
  echo [ERROR] Rust not found.
  pause
  exit /b 1
)
echo [OK] rustc
echo.

echo [1/4] Remove dist...
if exist dist rmdir /s /q dist 2>nul
echo [OK] clean
echo.

echo [2/4] npm install...
call npm install
if not "!ERRORLEVEL!"=="0" (
  echo [ERROR] npm install failed code=!ERRORLEVEL!
  pause
  exit /b 1
)
echo [OK] npm install
echo.

echo [3/4] npm run build...
call npm run build
if not "!ERRORLEVEL!"=="0" (
  echo [ERROR] npm run build failed code=!ERRORLEVEL!
  pause
  exit /b 1
)
echo [OK] frontend build
echo.

if "!MODE!"=="exe" goto :do_exe

echo [4/4] npm run tauri:build (NSIS)...
call npm run tauri:build
set "RC=!ERRORLEVEL!"
if not "!RC!"=="0" (
  echo.
  echo [WARN] tauri:build failed code=!RC!  (often NSIS download timeout)
  echo See 手动构建步骤.txt FAQ 5.
  echo.
  set "TRYEXE="
  set /p TRYEXE=Build EXE only now without installer? [Y/N]: 
  if /i "!TRYEXE!"=="Y" (
    echo.
    echo [4b/4] npm run tauri:build:exe ...
    call npm run tauri:build:exe
    if not "!ERRORLEVEL!"=="0" (
      echo [ERROR] tauri:build:exe failed code=!ERRORLEVEL!
      pause
      exit /b 1
    )
    goto :ok_exe_only
  )
  pause
  exit /b 1
)
goto :ok_nsis

:do_exe
echo [4/4] npm run tauri:build:exe...
call npm run tauri:build:exe
if not "!ERRORLEVEL!"=="0" (
  echo [ERROR] tauri:build:exe failed code=!ERRORLEVEL!
  pause
  exit /b 1
)
goto :ok_exe_only

:ok_exe_only
echo.
echo ===== BUILD OK (EXE only) =====
echo  %cd%\src-tauri\target\release\notepad-plus-plus.exe
echo.
pause
endlocal
exit /b 0

:ok_nsis
echo.
echo ===== BUILD OK (NSIS) =====
echo  Installer: %cd%\src-tauri\target\release\bundle\nsis\
echo  Exe:       %cd%\src-tauri\target\release\notepad-plus-plus.exe
echo.
pause
endlocal
exit /b 0

:usage
echo Usage:
echo   %~nx0        Full build + NSIS installer
echo   %~nx0 exe    Full build but final step is exe only (no NSIS)
echo   %~nx0 help   This help
echo.
pause
endlocal
exit /b 0
