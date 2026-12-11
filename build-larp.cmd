@echo off
setlocal
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0build-larp.ps1" %*
set "build_exit=%ERRORLEVEL%"
if "%~1"=="" (
    echo.
    pause
)
exit /b %build_exit%
