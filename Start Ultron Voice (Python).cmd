@echo off
rem The original Open Ultron Python desktop app (tray icon + floating orb + wake word).
cd /d "%~dp0"
rem uv must be on PATH: the app starts its API with it. Added for this PC (pip-installed uv).
set "PATH=C:\Users\Maqsusi\AppData\Local\Python\pythoncore-3.15-64\Scripts;%PATH%"
start "" ".venv\Scripts\pythonw.exe" -m ultron.ultron_desktop
