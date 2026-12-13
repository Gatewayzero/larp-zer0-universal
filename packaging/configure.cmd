@echo off
rem larp-zer0-universal - configure.cmd
rem Stores the path of the title's executable in game-exe.txt next to this file.
rem Double-click: asks for the path.
rem With a path:  configure.cmd -Exe "D:\Games\<Title>\<title>.exe"
rem No PowerShell on purpose: setup is one path, and an antivirus program that
rem strips .ps1 files out of a downloaded archive cannot break it.
setlocal EnableDelayedExpansion
set "PKG=%~dp0"
if "%PKG:~-1%"=="\" set "PKG=%PKG:~0,-1%"
set "FILE=%PKG%\game-exe.txt"
if /i "%~1"=="-Exe" (set "EXE=%~2") else (goto :ask)
if defined EXE goto :check

:ask
chcp 65001 >nul 2>&1
echo larp-zer0-universal - setup
echo Package folder: %PKG%
echo.
echo Enter the full path of the title's executable - the .exe inside your
echo own copy of the game. In Explorer: hold Shift, right-click the file,
echo "Copy as path", then paste it here.
echo Press Enter with nothing to cancel.
echo.
set "EXE="
set /p "EXE=Title .exe: "
if not defined EXE (
    echo.
    echo Nothing entered. Nothing was changed.
    echo.
    pause
    exit /b 2
)

:check
set "EXE=%EXE:"=%"
for /f "tokens=* delims= " %%I in ("!EXE!") do set "EXE=%%~I"
if not defined EXE (
    echo Empty path. Nothing was changed.
    pause
    exit /b 2
)
if not exist "!EXE!" (
    echo.
    echo Not found: "!EXE!"
    echo Check the path, or let the game folder be found with configure.cmd again.
    echo.
    pause
    exit /b 3
)
if /i not "!EXE:~-4!"==".exe" (
    echo.
    echo That is not an .exe file: "!EXE!"
    echo.
    pause
    exit /b 3
)
> "!FILE!" echo !EXE!
echo.
echo Saved to %FILE%
echo        !EXE!
echo.
echo Next step: start.cmd for the game, or start-gui.cmd for the launcher.
echo.
pause
exit /b 0
