@echo off
rem Mock scarpa-speech CLI for UI capture helpers (SCARPA_SPEECH_EXE).
rem State markers/flags live in SCARPA_MOCK_STATE when set, else beside this script.
set "D=%~dp0"
set "S=%SCARPA_MOCK_STATE%"
if "%S%"=="" set "S=%D%"
if "%1"=="models" if "%2"=="list" goto list
if "%1"=="models" if "%2"=="status" goto status
if "%1"=="models" if "%2"=="download" goto download
if "%1"=="models" if "%2"=="cancel" goto cancel
if "%1"=="models" if "%2"=="remove" goto remove
if "%1"=="models" if "%2"=="set-active" goto setactive
if "%1"=="info" goto info
echo scarpa-speech: unsupported command %* 1>&2
exit /b 2
:list
if exist "%S%\removed.flag" goto list_removed
if exist "%S%\installed.flag" goto list_installed
if exist "%S%\active.flag" goto list_active
type "%D%models.json"
exit /b 0
:list_active
type "%D%models-active.json"
exit /b 0
:list_installed
type "%D%models-installed.json"
exit /b 0
:list_removed
type "%D%models-removed.json"
exit /b 0
:status
type "%D%status.json"
exit /b 0
:info
type "%D%info.json"
exit /b 0
:setactive
echo %3> "%S%\set-active.id"
echo x> "%S%\active.flag"
exit /b 0
:remove
echo %3> "%S%\remove.id"
echo x> "%S%\removed.flag"
exit /b 0
:cancel
echo %3> "%S%\cancel.id"
exit /b 0
:download
echo %3> "%S%\download.id"
type "%D%progress.jsonl"
if exist "%S%\slow.flag" goto slow
echo x> "%S%\installed.flag"
exit /b 0
:slow
ping -n 8 127.0.0.1 >nul
exit /b 0

