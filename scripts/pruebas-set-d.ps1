<#
  Atajo: todas las pruebas del set D de la fase 0. Equivale a
    .\scripts\pruebas.ps1 -Modo Completas -Fase 0 -Set d

  La medición con archivos reales usa atm-pruebas\permanentes (solo la lee). Para medir
  otra carpeta en su lugar (tampoco se modifica), antes:
    $env:ATM_SET_D_CARPETA = "D:\ruta\de\la\carpeta"
  Para medir en otro disco (por ejemplo, uno mecánico), añadir -Carpeta E:\atm-pruebas.
#>
& (Join-Path $PSScriptRoot "pruebas.ps1") -Modo Completas -Fase 0 -Set d @args
exit $LASTEXITCODE
