@echo off
rem Atajo para lanzar las pruebas sin cambiar la configuracion de PowerShell.
rem Ejemplos:  pruebas            (rapidas)
rem            pruebas -Modo Completas
rem            pruebas -Modo Completas -Fase 0 -Set c
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\pruebas.ps1" %*
exit /b %ERRORLEVEL%
