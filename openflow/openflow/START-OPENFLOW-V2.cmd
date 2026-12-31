@echo off
setlocal
cd /d "%~dp0"
title Veylopic Voice 0.2.4 development launch
where node >nul 2>nul
if errorlevel 1 goto prerequisites
where cargo >nul 2>nul
if errorlevel 1 goto prerequisites
where rustc >nul 2>nul
if errorlevel 1 goto prerequisites
echo Veylopic Voice starts with no paid API or automatic model downloads.
if not exist node_modules (
  call npm ci
  if errorlevel 1 goto failed
)
call npm run tauri dev
if errorlevel 1 goto failed
exit /b 0
:prerequisites
echo This is the source version, not a compiled installer.
echo Install Node.js 24, Rust stable 1.97 or newer, VS C++ build tools and WebView2.
echo Official setup: https://v2.tauri.app/start/prerequisites/
pause
exit /b 1
:failed
echo Veylopic Voice development launch failed. See the error above and README.md.
pause
exit /b 1
