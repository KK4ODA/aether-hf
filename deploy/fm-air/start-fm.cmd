@echo off
rem Aether FM, Phase E. Run start-fm.cmd home or start-fm.cmd mountain.
cd /d "%~dp0"
if "%1"=="" (
  echo Say which station: start-fm.cmd home, or start-fm.cmd mountain
  pause
  exit /b 1
)
if not exist "station.toml" copy "station-%1.toml" "station.toml" >nul
start "" "http://127.0.0.1:8525/"
aetherd.exe --air fm --config station.toml
pause
