@echo off
rem Atajo para lanzar las pruebas sin cambiar la configuracion de PowerShell.
rem Ejemplos:  pruebas            (rapidas)
rem            pruebas -Modo Completas
rem            pruebas -Modo Completas -Fase 0 -Set c
rem            pruebas -Completas             (todas las baterias)
rem            pruebas -Completas 1a,1a2,1b   (solo esas)
rem            pruebas -Suave -Completas 1    (despacio, sin ahogar el equipo)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\pruebas.ps1" %*
exit /b %ERRORLEVEL%
