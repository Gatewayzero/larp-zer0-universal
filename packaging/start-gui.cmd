@echo off
rem larp-zer0-universal - start-gui.cmd
rem The GUI launcher: pick the graphics options there and press Play.
rem It sets its own paths; the environment below is only the package default.
setlocal EnableDelayedExpansion
set "PKG=%~dp0"
if "%PKG:~-1%"=="\" set "PKG=%PKG:~0,-1%"
if not exist "%PKG%\bin\larp-launcher.exe" (
    echo ERROR: bin\larp-launcher.exe is not in this package folder.
    echo Use start.cmd instead.
    pause
    exit /b 1
)
if not defined LARP_CACHE_DIR set "LARP_CACHE_DIR=%PKG%\cache"
if not defined LARP_DATA_DIR set "LARP_DATA_DIR=%PKG%\data"
if not defined LARP_DLSS_PATH if exist "%PKG%\bin\dlss\nvngx_dlss.dll" set "LARP_DLSS_PATH=%PKG%\bin\dlss"
if not defined LARP_FSR_PATH if exist "%PKG%\bin\fsr" set "LARP_FSR_PATH=%PKG%\bin\fsr"
if not defined LARP_XESS_PATH if exist "%PKG%\bin\xess\libxess_fg.dll" set "LARP_XESS_PATH=%PKG%\bin\xess"

rem config\user.env: the layer switches, as start.cmd reads them (one NAME=value a line,
rem comments start with ; or #, UTF-8 or ANSI). The launcher's own settings win over these.
if exist "%PKG%\config\user.env" (
    for /f "usebackq tokens=1,* delims==" %%A in (`findstr /v /r /c:"^;" /c:"^#" /c:"^[ 	]*$" "%PKG%\config\user.env"`) do set "%%~A=%%~B"
)

"%PKG%\bin\larp-launcher.exe"
set "RC=%ERRORLEVEL%"
if not defined NO_PAUSE if not "%RC%"=="0" pause
exit /b %RC%
