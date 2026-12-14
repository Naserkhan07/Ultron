@echo off
rem Opens Ultron in its own window (the Rust agent in ultron-agent\).
rem The window starts the agent if it is not already running.
cd /d "%~dp0ultron-agent"
start "" "launcher\target\release\ultron.exe" --port 8090
