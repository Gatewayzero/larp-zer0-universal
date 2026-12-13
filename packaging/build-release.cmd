@echo off
rem Builds the two release binaries that go into the package.
rem
rem The --remap-path-prefix flags are not optional: without them rustc bakes the builder's
rem home directory into every panic location ("C:\Users\<name>\..."), and the released binary
rem carries that name and directory layout. `tools\leakcheck.py` fails on it.
setlocal
set "HOME_WIN=%USERPROFILE%"
set "HOME_POSIX=%USERPROFILE:\=/%"
set "RUSTFLAGS=--remap-path-prefix=%HOME_WIN%=/build --remap-path-prefix=%HOME_POSIX%=/build"
echo RUSTFLAGS=%RUSTFLAGS%
cargo build --release -p larp -p larp-launcher || exit /b 1
echo.
echo Built:
echo   target\release\larp.exe
echo   target\release\larp-launcher.exe
echo.
echo Check before packaging (must print "0 with findings"):
echo   python tools\leakcheck.py target\release\larp.exe target\release\larp-launcher.exe
endlocal
