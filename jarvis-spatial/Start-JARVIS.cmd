@echo off
cd /d "%~dp0"
echo JARVIS Spatial -- experimental hand control
echo Use Tinker Vision to enable/disable. ESC/F9: emergency stop.
echo Control starts DISABLED. Keep a physical mouse available.
"%~dp0target\release\jarvis-spatial.exe" --config "%~dp0config.ini"
echo Client stopped.
pause
