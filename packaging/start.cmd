@echo off
rem larp-zer0-universal - start.cmd
rem Run configure.cmd once first (it stores the title's .exe in game-exe.txt).
rem
rem   start.cmd              start the game
rem   start.cmd -Check       bind the title only, do not start (dry run)
rem   start.cmd -Measure     start with a frame log in logs\frames.csv
rem   start.cmd -PrintEnv    show the resolved paths, start nothing
rem
rem Paths stay inside this folder: cache\ and data\ are created on demand, so the
rem package is portable. Anything already set in your environment wins.
setlocal EnableDelayedExpansion
set "PKG=%~dp0"
if "%PKG:~-1%"=="\" set "PKG=%PKG:~0,-1%"
set "LARPBIN=%PKG%\bin\larp.exe"
set "CFG=%PKG%\game-exe.txt"
set "DOEXEC=--execute"
set "MEASURE="
set "PRINTENV="
for %%A in (%*) do (
    if /i "%%~A"=="-Check" set "DOEXEC="
    if /i "%%~A"=="-Measure" set "MEASURE=1"
    if /i "%%~A"=="-PrintEnv" set "PRINTENV=1"
)
if not exist "!LARPBIN!" (
    echo.
    echo ERROR: bin\larp.exe is not in this package folder:
    echo   !LARPBIN!
    echo The archive is incomplete. Extract it again with "Extract all".
    echo.
    pause
    exit /b 1
)
if not exist "!CFG!" (
    echo.
    echo ERROR: game-exe.txt is missing - run configure.cmd first.
    echo.
    pause
    exit /b 1
)
set "EXE="
for /f "usebackq delims=" %%L in ("!CFG!") do set "EXE=%%L"
if not defined EXE (
    echo ERROR: game-exe.txt is empty - run configure.cmd again.
    pause
    exit /b 1
)
if not exist "!EXE!" (
    echo.
    echo ERROR: the title's executable is not there any more:
    echo   !EXE!
    echo Run configure.cmd again.
    echo.
    pause
    exit /b 1
)
for %%D in ("!EXE!") do set "GAMEDIR=%%~dpD"
if not defined LARP_GAME_DIR set "LARP_GAME_DIR=!GAMEDIR:~0,-1!"
if not defined LARP_CACHE_DIR set "LARP_CACHE_DIR=%PKG%\cache"
if not defined LARP_DATA_DIR set "LARP_DATA_DIR=%PKG%\data"
if not defined LARP_SHADER_REPLACE if exist "%PKG%\bin\shader-replace" set "LARP_SHADER_REPLACE=%PKG%\bin\shader-replace"
if not defined LARP_DLSS_PATH if exist "%PKG%\bin\dlss\nvngx_dlss.dll" set "LARP_DLSS_PATH=%PKG%\bin\dlss"
if not defined LARP_FSR_PATH if exist "%PKG%\bin\fsr" set "LARP_FSR_PATH=%PKG%\bin\fsr"
rem XeSS frame generation needs its DLLs; without this path the layer logs
rem "LARP_XESS_PATH unset" and falls back to FSR frame generation.
if not defined LARP_XESS_PATH if exist "%PKG%\bin\xess\libxess_fg.dll" set "LARP_XESS_PATH=%PKG%\bin\xess"
if not defined LARP_SDL_PATH if exist "%PKG%\bin\dlss\SDL3.dll" set "LARP_SDL_PATH=%PKG%\bin\dlss"
if defined MEASURE (
    if not exist "%PKG%\logs" mkdir "%PKG%\logs" >nul 2>&1
    if not defined LARP_FRAME_LOG set "LARP_FRAME_LOG=%PKG%\logs\frames.csv"
)

rem --- config\user.env: layer switches, read last so they win over the lines above --------
rem One NAME=value per line, comment lines start with ; or #. Any switch the layer reads can
rem stand here (LARP_PIPELINE_HOLD=drawn, LARP_STORAGE..., the upscaler's path variables).
rem Save the file as UTF-8 or ANSI: cmd cannot read a UTF-16 file.
set "USERENV="
if exist "%PKG%\config\user.env" (
    for /f "usebackq tokens=1,* delims==" %%A in (`findstr /v /r /c:"^;" /c:"^#" /c:"^[ 	]*$" "%PKG%\config\user.env"`) do (
        set "USERENV=1"
        set "%%~A=%%~B"
    )
)

if defined PRINTENV (
    echo larp-zer0-universal - resolved paths
    echo   package        %PKG%
    echo   title exe      !EXE!
    echo   LARP_GAME_DIR  !LARP_GAME_DIR!
    echo   LARP_CACHE_DIR !LARP_CACHE_DIR!
    echo   LARP_DATA_DIR  !LARP_DATA_DIR!
    echo   shader replace !LARP_SHADER_REPLACE!
    echo   DLSS           !LARP_DLSS_PATH!
    echo   FSR            !LARP_FSR_PATH!
    echo   XeSS           !LARP_XESS_PATH!
    echo   frame log      !LARP_FRAME_LOG!
    echo   user.env       !USERENV!  config\user.env read last, wins
    echo   pipeline hold  !LARP_PIPELINE_HOLD!
    exit /b 0
)

echo Package:  %PKG%
echo Title:    !EXE!
echo Data:     !LARP_DATA_DIR!
echo.
"!LARPBIN!" run "!EXE!" !DOEXEC!
set "RC=%ERRORLEVEL%"
echo.
echo larp.exe ended with code %RC%
if not defined NO_PAUSE pause
exit /b %RC%
