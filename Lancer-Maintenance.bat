@echo off
:: ============================================
:: Lanceur Windows-Maintenance-v3.ps1
:: Double-cliquer pour executer en admin
:: ============================================

:: Verifier si on est admin
net session >nul 2>&1
if %errorLevel% neq 0 (
    echo Relancement en tant qu'administrateur...
    powershell -Command "Start-Process '%~f0' -Verb RunAs"
    exit /b
)

echo.
echo  ╔══════════════════════════════════════════╗
echo  ║   Windows Maintenance v3.0               ║
echo  ║   Par Mathis Martini                      ║
echo  ╚══════════════════════════════════════════╝
echo.

:: Options : decommenter la ligne voulue
:: Mode normal (tout actif) :
powershell -ExecutionPolicy Bypass -File "%~dp0Windows-Maintenance-v3.ps1"

:: Mode dry-run (ne fait rien, montre ce qui serait fait) :
:: powershell -ExecutionPolicy Bypass -File "%~dp0Windows-Maintenance-v3.ps1" -DryRun

:: Mode rapide (sans MAJ ni defrag) :
:: powershell -ExecutionPolicy Bypass -File "%~dp0Windows-Maintenance-v3.ps1" -SkipUpdates -SkipDefrag

:: Mode complet avec flush RAM :
:: powershell -ExecutionPolicy Bypass -File "%~dp0Windows-Maintenance-v3.ps1" -ForceRAMFlush

echo.
echo Maintenance terminee. Appuyer sur une touche pour fermer.
pause >nul
