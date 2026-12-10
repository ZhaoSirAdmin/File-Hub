@echo off
rem 双击本文件：不出窗口，直接起程序（开发期用，不进交付包）
rem 第 1 遍：最小化重启自己，原窗口立刻关
if /i "%~1"=="run" goto launch
start "" /min cmd /c ""%~f0" run"
exit /b

:launch
cd /d "%~dp0"
set "APP="

rem 依次找：输出\程序名\ 里的成品、打包裸 exe
for /d %%d in ("..\输出\*") do (
  for %%f in ("%%~d\*.exe") do if not defined APP set "APP=%%~f"
)
if not defined APP (
  for %%f in ("src-tauri\target\release\*.exe") do if not defined APP set "APP=%%~f"
)

if not defined APP (
  mshta "javascript:alert('没有找到成品 exe，请先打包');close()"
  exit /b 1
)

start "" "%APP%"
exit /b
