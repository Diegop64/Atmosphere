<#
  Atajo: todas las pruebas del set C de la fase 0. Equivale a
    .\scripts\pruebas.ps1 -Modo Completas -Fase 0 -Set c
#>
& (Join-Path $PSScriptRoot "pruebas.ps1") -Modo Completas -Fase 0 -Set c @args
exit $LASTEXITCODE
