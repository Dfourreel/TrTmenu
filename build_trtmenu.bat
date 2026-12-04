@echo off
title trtmenu - Build
cd /d "%~dp0"
where cargo >nul 2>&1
if errorlevel 1 (
    echo [ERREUR] Rust/Cargo non trouve. Installe depuis https://rustup.rs
    pause & exit /b 1
)
echo [1/3] Compilation...
cargo build --release
if errorlevel 1 ( echo [ERREUR] Build echoue. & pause & exit /b 1 )
echo [2/3] Fermeture de l'ancienne version...
taskkill /im trtmenu.exe /f >nul 2>&1
timeout /t 1 /nobreak >nul
if not exist dist mkdir dist
copy /y "target\release\trtmenu.exe" "dist\trtmenu.exe" >nul
if errorlevel 1 ( echo [ERREUR] Copie impossible. & pause & exit /b 1 )
echo [3/3] OK : dist\trtmenu.exe
echo.
set /p RUN="Lancer maintenant ? (o/n): "
if /i "%RUN%"=="o" start "" "dist\trtmenu.exe"
pause
