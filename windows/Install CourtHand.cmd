@echo off
rem Double-click once to set up CourtHand for your Windows user (no administrator rights needed).
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Install-CourtHand.ps1" %*
echo.
pause
