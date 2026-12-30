@echo off
chcp 65001 >nul
if "%~1"=="" (
  start "" "%~dp0.venv\Scripts\pythonw.exe" "%~dp0run_panel.pyw"
) else (
  "%~dp0.venv\Scripts\python.exe" -m haylaytcs %*
)
