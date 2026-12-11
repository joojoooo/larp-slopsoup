@echo off
setlocal
"%~dp0bin\larp.exe" play %*
set "larp_exit=%ERRORLEVEL%"
if not "%larp_exit%"=="0" pause
exit /b %larp_exit%
