@echo off
rem Runs cargo for this project:  .\dev build --release -p melofy-desktop
rem
rem Uses the portable Rust and gcc in .toolchain if they are there (not part of the repository),
rem otherwise the ones installed on this computer. See docs/DEVELOPMENT.md.
setlocal
if exist "%~dp0.toolchain\cargo\bin\cargo.exe" (
  set "RUSTUP_HOME=%~dp0.toolchain\rustup"
  set "CARGO_HOME=%~dp0.toolchain\cargo"
  set "PATH=%~dp0.toolchain\cargo\bin;%~dp0.toolchain\gcc\mingw64\bin;%PATH%"
)
if not defined MELOFY_MEDIA set "MELOFY_MEDIA=%~dp0media"
pushd "%~dp0"
cargo %*
set "RESULT=%ERRORLEVEL%"
popd
exit /b %RESULT%
