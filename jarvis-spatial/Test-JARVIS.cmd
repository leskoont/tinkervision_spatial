@echo off
cd /d "%~dp0"
echo JARVIS Spatial -- dry run: no mouse input will be sent.
"%~dp0target\release\jarvis-spatial.exe" --config "%~dp0config.ini" --dry-run
pause
