@echo off
rem Double-click to open CourtHand (put a Word document in, get the court-formatted Word document out).
powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%~dp0CourtHand.ps1"
