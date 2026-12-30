@echo off
rem The speed and picture fixes alone: no achievements, no outfits menu, no race boost, no story watcher.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0play.ps1" -NoExtras %*
if errorlevel 1 pause
