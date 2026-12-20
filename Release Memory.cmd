@echo off
rem Double-click to publish Memory: phone update, Android app, PC app and iPhone build.
title Release Memory
cd /d "%~dp0"
echo Publishing Memory. This takes a few minutes...
echo.
call npm run release
echo.
if errorlevel 1 (echo Something went wrong. Copy the text above and send it to Claude.) else (echo Done. Phones and PCs pick it up by themselves.)
pause
