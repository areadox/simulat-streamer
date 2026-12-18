@echo off
chcp 65001 >nul
rem Chat Collection OBS-Plugin installieren (OBS 33+, neuer Plugin-Ort in ProgramData)
net session >nul 2>&1
if errorlevel 1 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
set "ZIEL=%ProgramData%\obs-studio\plugins\chat-collection"
set "OBS=%ProgramFiles%\obs-studio"
if not exist "%OBS%\bin\64bit\obs64.exe" set "OBS="
set "OBSVER=0"
if defined OBS for /f %%v in ('powershell -NoProfile -Command "(Get-Item '%ProgramFiles%\obs-studio\bin\64bit\obs64.exe').VersionInfo.FileMajorPart"') do set "OBSVER=%%v"
if defined OBS if %OBSVER% GTR 0 if %OBSVER% LSS 33 (
  echo Gefunden: OBS %OBSVER%. Dieses Plugin braucht OBS 33 oder neuer.
  echo Bitte zuerst OBS aktualisieren: https://obsproject.com
  pause
  exit /b 1
)
tasklist /fi "imagename eq obs64.exe" | find /i "obs64.exe" >nul
if not errorlevel 1 (
  echo Bitte zuerst OBS schliessen und dann erneut starten.
  pause
  exit /b 1
)
rem Alte Installation am veralteten Ort (OBS-Programmordner) entfernen
if defined OBS if exist "%OBS%\obs-plugins\64bit\chat-collection.dll" del /f /q "%OBS%\obs-plugins\64bit\chat-collection.dll"
if defined OBS if exist "%OBS%\data\obs-plugins\chat-collection" rmdir /s /q "%OBS%\data\obs-plugins\chat-collection"

if exist "%ZIEL%" rmdir /s /q "%ZIEL%"
xcopy /E /I /Y "%~dp0plugins\chat-collection" "%ZIEL%" >nul
if errorlevel 1 (
  echo Kopieren fehlgeschlagen.
  pause
  exit /b 1
)
echo.
echo Fertig. Chat Collection ist installiert in:
echo   %ZIEL%
echo Deine Daten liegen in: %APPDATA%\ChatCollection\daten
echo.
pause
