@echo off
REM Build burn-rate in release mode and copy the executable next to this script.
setlocal

cd /d "%~dp0"

echo Building burn-rate (release)...
cargo build --release
if errorlevel 1 (
    echo Build failed.
    exit /b 1
)

echo Copying executable to %~dp0...
copy /Y "target\release\burn-rate.exe" "%~dp0burn-rate.exe"
if errorlevel 1 (
    echo Failed to copy executable.
    exit /b 1
)

echo Done: %~dp0burn-rate.exe
endlocal