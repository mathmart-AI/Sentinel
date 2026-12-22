@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem Sentinel v5 runs with the interactive user's normal rights.
set "SentinelRoot=%ProgramFiles%"
if defined ProgramW6432 set "SentinelRoot=%ProgramW6432%"
if exist "%SentinelRoot%\Sentinel Maintenance\Sentinel.exe" (
    start "" "%SentinelRoot%\Sentinel Maintenance\Sentinel.exe"
    exit /b
)

echo Sentinel Maintenance v5 n'est pas encore installe.
echo Lancez le Setup x64, puis ouvrez Sentinel depuis le menu Demarrer.
echo https://github.com/mathmart-AI/maintenance-AI/releases/latest
echo Le dossier dist contient cet installateur apres compilation. Voir README.md.
echo Pour le dashboard historique, ouvrez Lancer-Maintenance-v4.bat.
pause
exit /b 1
