@echo off
setlocal EnableExtensions EnableDelayedExpansion
title Sentinel Dashboard

:: ============================================================
:: Sentinel - lanceur local, authentifie et auto-eleve
:: ============================================================

net session >nul 2>&1
if %errorLevel% neq 0 goto ELEVATE
goto ADMIN_OK

:ELEVATE
powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
exit /b

:ADMIN_OK
cd /d "%~dp0"

set "SCRIPT_DIR=%~dp0"
set "WEB_DIR=%SCRIPT_DIR%web"
set "NODE_EXE=%WEB_DIR%\node.exe"
set "NODE_DOWNLOAD=%WEB_DIR%\node.exe.download"
set "NODE_VERSION=v24.18.0"
set "NODE_URL=https://nodejs.org/dist/%NODE_VERSION%/win-x64/node.exe"
set "NODE_SHA256=9a4eb5f1c29c6a2e93852ead46b999e284a6a5ca8bab4d4e241d587d025a52de"
set "LOG_FILE=%SCRIPT_DIR%launcher_debug.log"

echo ========== DEMARRAGE SENTINEL %DATE% %TIME% ========== > "%LOG_FILE%"
echo [*] Chemin du script : %SCRIPT_DIR% >> "%LOG_FILE%"

echo.
echo     ====================================================================
echo                    LANCEMENT DE SENTINEL DASHBOARD
echo     ====================================================================
echo.

if not exist "%NODE_EXE%" goto DOWNLOAD_NODE
call :VERIFY_NODE_FILE "%NODE_EXE%"
if errorlevel 1 goto DOWNLOAD_NODE

"%NODE_EXE%" --version > "%WEB_DIR%\node.version.tmp" 2>nul
set "FOUND_NODE_VERSION="
set /p FOUND_NODE_VERSION=<"%WEB_DIR%\node.version.tmp"
del /q "%WEB_DIR%\node.version.tmp" >nul 2>&1
if /I not "!FOUND_NODE_VERSION!"=="%NODE_VERSION%" (
  echo [!] Version Node incorrecte: !FOUND_NODE_VERSION! au lieu de %NODE_VERSION%. >> "%LOG_FILE%"
  goto DOWNLOAD_NODE
)
goto CHECK_DEPENDENCIES

:DOWNLOAD_NODE
echo [*] Telechargement et verification de Node.js %NODE_VERSION%...
echo [*] Source : %NODE_URL% >> "%LOG_FILE%"
del /q "%NODE_DOWNLOAD%" >nul 2>&1

powershell -NoProfile -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -Uri $env:NODE_URL -OutFile $env:NODE_DOWNLOAD -UseBasicParsing" >> "%LOG_FILE%" 2>&1
if errorlevel 1 goto NODE_ERROR

call :VERIFY_NODE_FILE "%NODE_DOWNLOAD%"
if errorlevel 1 (
  del /q "%NODE_DOWNLOAD%" >nul 2>&1
  echo [!] Le binaire Node.js telecharge n'a pas pu etre authentifie. >> "%LOG_FILE%"
  goto NODE_ERROR
)

move /y "%NODE_DOWNLOAD%" "%NODE_EXE%" >nul
if errorlevel 1 goto NODE_ERROR

"%NODE_EXE%" --version > "%WEB_DIR%\node.version.tmp" 2>nul
set "FOUND_NODE_VERSION="
set /p FOUND_NODE_VERSION=<"%WEB_DIR%\node.version.tmp"
del /q "%WEB_DIR%\node.version.tmp" >nul 2>&1
if /I not "!FOUND_NODE_VERSION!"=="%NODE_VERSION%" goto NODE_ERROR
echo [OK] Node.js verifie: !FOUND_NODE_VERSION! >> "%LOG_FILE%"
goto CHECK_DEPENDENCIES

:VERIFY_NODE_FILE
set "VERIFY_PATH=%~1"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; $file=$env:VERIFY_PATH; if(-not (Test-Path -LiteralPath $file -PathType Leaf)){ exit 1 }; $actual=(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant(); $expected=$env:NODE_SHA256.ToLowerInvariant(); if($actual -ne $expected){ throw 'Empreinte SHA-256 incorrecte' }; $sig=Get-AuthenticodeSignature -LiteralPath $file; if($sig.Status -eq 'Valid' -and $sig.SignerCertificate.Subject -match '(OpenJS|Node\.js|Node Foundation)'){ exit 0 }; Write-Output 'Signature Authenticode non exploitable; empreinte SHA-256 epinglee valide.'" >> "%LOG_FILE%" 2>&1
exit /b %errorlevel%

:CHECK_DEPENDENCIES
echo [*] Verification des dependances Express et ws... >> "%LOG_FILE%"
pushd "%WEB_DIR%"
"%NODE_EXE%" -e "require('express'); require('ws');" >> "%LOG_FILE%" 2>&1
set "DEPENDENCY_ERROR=!errorlevel!"
popd
if not "!DEPENDENCY_ERROR!"=="0" goto DEPENDENCY_ERROR

for /f "usebackq delims=" %%T in (`powershell -NoProfile -Command "$bytes=New-Object byte[] 32; $rng=[Security.Cryptography.RandomNumberGenerator]::Create(); try { $rng.GetBytes($bytes) } finally { $rng.Dispose() }; ([BitConverter]::ToString($bytes)).Replace('-','').ToLowerInvariant()"`) do set "SENTINEL_TOKEN=%%T"
if not defined SENTINEL_TOKEN (
  echo [!] Generation du jeton impossible. >> "%LOG_FILE%"
  goto NODE_ERROR
)

set "SENTINEL_OPEN_BROWSER=1"
set "SENTINEL_PORT=3847"
set "SENTINEL_URL=http://127.0.0.1:3847/?token=!SENTINEL_TOKEN!"

echo [*] Lancement du serveur sur 127.0.0.1... >> "%LOG_FILE%"
echo.
echo   [OK] Sentinel va ouvrir l'interface une fois le serveur pret.
echo   URL de secours : !SENTINEL_URL!
echo.
echo   /!\ NE FERMEZ PAS CETTE FENETRE /!\
echo   Utilisez Ctrl+C pour arreter volontairement le serveur.
echo.

"%NODE_EXE%" "%WEB_DIR%\server.js" 2>> "%LOG_FILE%"
set "NODE_EXIT=!errorlevel!"
if "!NODE_EXIT!"=="0" (
  echo.
  echo [OK] Serveur Sentinel arrete proprement. >> "%LOG_FILE%"
  echo [OK] Serveur arrete.
  endlocal
  exit /b 0
)

echo.
echo [!] Le serveur s'est arrete avec le code !NODE_EXIT!. >> "%LOG_FILE%"
echo [!] ERREUR : arret inattendu du serveur (code !NODE_EXIT!).
echo [!] Details : %LOG_FILE%
echo.
pause
endlocal
exit /b 1

:DEPENDENCY_ERROR
echo.
echo [!] Express ou ws est introuvable/incompatible.
echo [!] Executez "npm install" dans le dossier web ou extrayez le package complet.
echo [!] Details : %LOG_FILE%
echo.
pause
endlocal
exit /b 1

:NODE_ERROR
echo.
echo [!] Impossible de telecharger ou de verifier Node.js.
echo [!] Details : %LOG_FILE%
echo.
pause
endlocal
exit /b 1
