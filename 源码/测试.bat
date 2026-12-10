@echo off
chcp 936 >nul
setlocal enabledelayedexpansion
title 传输助手 自检与启动

rem ==== 1. 屏幕信息：物理宽高,缩放百分比,逻辑可用宽 ====
set "SI="
for /f "delims=" %%a in ('powershell -NoProfile -Command "Add-Type -AssemblyName System.Windows.Forms;Add-Type -AssemblyName System.Drawing;$b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;$g=[System.Drawing.Graphics]::FromHwnd([IntPtr]::Zero);$s=[math]::Round($g.DpiX/96*100);$w=[math]::Round($b.Width/($g.DpiX/96));$b.Width.ToString()+'x'+$b.Height.ToString()+','+$s+','+$w"') do set "SI=%%a"

for /f "tokens=1,2,3 delims=," %%x in ("!SI!") do (
  set "PHYS=%%x"
  set "SCALE=%%y"
  set "LOGW=%%z"
)

if "!LOGW!"=="" (
  echo [警告] 取不到屏幕信息，按标准档处理
  set "LOGW=1920"
  set "PHYS=未知"
  set "SCALE=未知"
)

if !LOGW! LSS 2000 (
  set "DEN=紧凑 compact"
) else if !LOGW! GTR 2560 (
  set "DEN=宽松 wide"
) else (
  set "DEN=标准 normal"
)

echo ==========================================
echo   物理分辨率 : !PHYS!
echo   系统缩放   : !SCALE!
echo   逻辑可用宽 : !LOGW! px
echo   命中档位   : !DEN!
echo ==========================================
echo   本程序整体偏小，阈值已下移：
echo     紧凑 -^> 逻辑宽 2000 以下（1080p 开 100%% / 2K 开 150%%）
echo     标准 -^> 2000 到 2560（2K 开 125%%）
echo     宽松 -^> 2560 以上（2K 开 100%% / 4K）
echo ==========================================
echo.

rem ==== 2. 找 exe：先看 输出\程序名\ ，再退回打包裸 exe ====
set "APP="
for /d %%d in ("%~dp0..\输出\*") do (
  for %%f in ("%%~d\*.exe") do if not defined APP set "APP=%%~f"
)
if not defined APP (
  for %%f in ("%~dp0src-tauri\target\release\*.exe") do if not defined APP set "APP=%%~f"
)

if not defined APP (
  echo [错误] 两处都没找到 exe：
  echo   %~dp0..\输出\程序名\
  echo   %~dp0src-tauri\target\release\
  echo 先跑 node scripts\package.mjs，或 pnpm tauri build。
  pause
  exit /b 1
)

rem ==== 3. 启动，不阻塞窗口 ====
echo 启动：!APP!
start "" "!APP!"
