<#
  Prueba manual de la batería fase0_set_c (TT-0.03), automática: crea un .docx en la carpeta
  de pruebas, lo deja abierto en Word (sin mostrar la ventana), intenta sustituirlo y
  comprueba que falla con "EN USO" sin tocar el archivo. Después cierra Word y lo borra.

  La lanza scripts\pruebas.ps1 en un proceso aparte y con tiempo máximo: si Word se queda
  esperando un diálogo que no se ve, el script principal la corta, cierra ese Word y lo
  cuenta como fallo. Cada paso se apunta en el archivo -Registro, para saber dónde se paró.

  Sale con 0 si va bien, 2 si no hay Word (se salta) y otro código si falla.
#>
param(
    [string]$Carpeta = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) "atm-pruebas\temporales"),
    [string]$Registro = ""
)

$raiz = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
function Paso([string]$t) {
    $linea = "[$(Get-Date -Format 'HH:mm:ss')] $t"
    Write-Host $linea
    if ($Registro) { Add-Content -Path $Registro -Value $linea -Encoding UTF8 }
}

New-Item -ItemType Directory -Force -Path $Carpeta | Out-Null
$docx = Join-Path $Carpeta "bloqueo-word-$PID.docx"
$programa = Join-Path $raiz "target\release\examples\sustituir.exe"
$word = $null
$doc = $null
$codigo = 1
try {
    if (-not (Test-Path $programa)) {
        Paso "No está compilado $programa"
        exit 1
    }
    Paso "Pidiendo Word a Windows…"
    try {
        $word = New-Object -ComObject Word.Application
    } catch {
        Paso "No hay Microsoft Word en este equipo: la prueba se salta."
        exit 2
    }
    Paso "Word abierto (versión $($word.Version))."
    $word.Visible = $false
    $word.DisplayAlerts = 0
    Paso "Creando el documento…"
    $doc = $word.Documents.Add()
    $doc.Content.Text = "Documento de prueba de Atmosphere (TT-0.03): Word lo tiene abierto."
    Paso "Guardando $docx …"
    # 16 = wdFormatDocumentDefault (.docx). Tras guardar, Word lo deja abierto y bloqueado.
    $doc.SaveAs2($docx, 16)
    Paso "Guardado; Word lo tiene abierto. Intentando sustituirlo…"
    & $programa abierto $docx 2>&1 | ForEach-Object { Paso "  $_" }
    $codigo = $LASTEXITCODE
} catch {
    Paso "La prueba no pudo prepararse: $($_.Exception.Message)"
    $codigo = 1
} finally {
    Paso "Cerrando Word…"
    # 0 = wdDoNotSaveChanges
    if ($doc) { try { $doc.Close(0) } catch {} }
    if ($word) {
        try { $word.Quit(0) } catch {}
        [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($word)
    }
    [GC]::Collect()
    [GC]::WaitForPendingFinalizers()
    Start-Sleep -Milliseconds 500
    Remove-Item -Force -ErrorAction SilentlyContinue $docx
    Paso "Terminado (código $codigo)."
}
exit $codigo
