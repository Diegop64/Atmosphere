<#
.SYNOPSIS
  Lanza las pruebas de Atmosphere y termina con un informe de lo que fue bien y de lo que
  falló (con el detalle para localizar cada fallo).

.DESCRIPTION
  Dos modos:
    Rapidas    fmt, clippy, todos los tests normales (cargo test), cargo deny y cargo audit.
               Tarda poco y se lanza siempre entero: los tests rápidos no se filtran por
               fase, porque su gracia es comprobar que nada de lo anterior se ha roto.
    Completas  Lo mismo y, además, las baterías largas: los archivos
               <módulo>\tests\fase<N>_set_<letra>.rs, con tests marcados #[ignore].
               -Fase y -Set eligen qué baterías; -Filtro, qué tests dentro de ellas.

  -Completas es el atajo: sin nada detrás, todas las baterías; con una lista, solo esas.
  Cada elemento de la lista es <fase><set> («1a», «1a2», «1b») o solo la fase («0», que
  son todas las de la fase 0). Separados por comas o espacios; un nombre que no
  corresponde a ninguna batería para el script antes de empezar.
               Después, las pruebas manuales de esas baterías, si las hay
               (scripts\manuales\<batería>.ps1; por ejemplo, la de Word del set C).

  Extensas: los tests con "extensa" en el nombre (por ejemplo, el millón de entradas del
  registro del set I) tardan mucho y solo se lanzan con -Extensas.

  Administrador: los tests que lo necesitan llevan "admin" en el nombre. Sin permisos de
  administrador se saltan y, al final, el script ofrece lanzarlos en una ventana elevada
  (Windows pide confirmación). Con permisos, se lanzan con los demás.

  Suave: con -Suave tarda más, pero el equipo se puede seguir usando. Todo lo que lanza va
  con prioridad baja y solo en una parte de los procesadores (la cuarta parte, 2 como
  mínimo; con -Nucleos se elige otra cantidad), compila menos cosas a la vez según la
  memoria libre y lanza menos tests rápidos a la vez. No cambia qué se prueba ni con
  cuántos archivos.

  Al terminar escribe el informe en pantalla y en target\pruebas-<fecha>.informe.txt. La
  salida completa queda en target\pruebas-<fecha>.log.

.EXAMPLE
  .\scripts\pruebas.ps1                                  # rápidas
  .\scripts\pruebas.ps1 -Completas                       # TODO: todas las baterías
  .\scripts\pruebas.ps1 -Completas 1a,1a2,1b             # las de los sets A, A2 y B de la fase 1
  .\scripts\pruebas.ps1 -Completas 0                     # todas las de la fase 0
  .\scripts\pruebas.ps1 -Completas 1i -Extensas          # con la prueba extensa (el millón de entradas)
  .\scripts\pruebas.ps1 -Suave -Completas 1             # despacio, sin ahogar el equipo
  .\scripts\pruebas.ps1 -Suave -SoloLargas -Completas 1d,1e   # solo esas baterías, despacio
  .\scripts\pruebas.ps1 -Modo Completas                  # TODO: todas las fases
  .\scripts\pruebas.ps1 -Modo Completas -Fase 0          # todo, baterías de la fase 0
  .\scripts\pruebas.ps1 -Modo Completas -Fase 0 -Set c   # todo, batería del set C
  .\scripts\pruebas.ps1 -Modo Completas -SoloLargas -Filtro tt004_diario_usn
  .\scripts\pruebas.ps1 -Modo Completas -SinManuales     # sin preguntas (sin Word)

.NOTES
  Si sale "la ejecución de scripts está deshabilitada":
    powershell -ExecutionPolicy Bypass -File .\scripts\pruebas.ps1 [opciones]
#>
[CmdletBinding(PositionalBinding = $false)]
param(
    # Atajo de -Modo Completas. Detrás, opcionalmente, la lista de baterías (ver arriba).
    [switch]$Completas,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Lista = @(),
    [ValidateSet("Rapidas", "Completas")]
    [string]$Modo = "Rapidas",
    # Fase de las baterías largas (0, 1, 2…). Sin indicar: todas.
    [int]$Fase = -1,
    # Set de las baterías largas (a, b, c…). Sin indicar: todos.
    [string]$Set = "",
    # Solo los tests largos cuyo nombre contenga este texto.
    [string]$Filtro = "",
    # Sin fmt, clippy, tests normales, deny ni audit: solo las baterías largas.
    [switch]$SoloLargas,
    # Sin las pruebas manuales (las que necesitan algo del equipo, como Word).
    [switch]$SinManuales,
    # También las pruebas extensas (tests con «extensa» en el nombre): tardan mucho y solo
    # se lanzan a propósito.
    [switch]$Extensas,
    # Con prioridad baja y en pocos procesadores (ver arriba).
    [switch]$Suave,
    # Procesadores que usa -Suave. Sin indicar: la cuarta parte.
    [ValidateRange(0, 64)]
    [int]$Nucleos = 0,
    # Solo los tests largos que necesitan administrador. Lo usa el propio script al
    # relanzarse elevado.
    [switch]$SoloAdmin,
    # Dónde dejar el informe (lo usa el propio script al relanzarse elevado).
    [string]$Informe = "",
    # Tiempo máximo, en segundos, de cada prueba manual (las que usan Word, etc.).
    [int]$TiempoManual = 90,
    # Carpeta donde los tests crean sus archivos temporales. Por defecto,
    # atm-pruebas\temporales\ (la elige el propio código de los tests: atmosphere_core::pruebas).
    # atm-pruebas\permanentes\ (archivos de muestra que se quedan) no se toca nunca.
    [string]$Carpeta = ""
)

$ErrorActionPreference = "Continue"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$raiz = Split-Path -Parent $PSScriptRoot
Set-Location $raiz
New-Item -ItemType Directory -Force -Path "target" | Out-Null
$fecha = Get-Date -Format "yyyy-MM-dd_HHmmss"
$sufijo = if ($SoloAdmin) { "-admin" } else { "" }
$log = Join-Path $raiz "target\pruebas-$fecha$sufijo.log"
if (-not $Informe) { $Informe = Join-Path $raiz "target\pruebas-$fecha$sufijo.informe.txt" }
$utf8 = New-Object System.Text.UTF8Encoding($false)
$registro = New-Object System.IO.StreamWriter($log, $true, $utf8)
$registro.AutoFlush = $true
$resultados = New-Object System.Collections.Generic.List[object]
# Salida del paso en curso, para sacar el detalle si falla.
$script:salida = New-Object System.Collections.Generic.List[string]

function Anotar([string]$texto) {
    $registro.WriteLine($texto)
    $script:salida.Add($texto)
}

# Atmosphere sigue abierta junto al reloj al cerrar la ventana (set S), y Windows no deja
# sustituir un programa en marcha: la compilación fallaría a medias.
$abiertas = @(Get-Process -Name "atmosphere" -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith((Join-Path $raiz "target"), [StringComparison]::OrdinalIgnoreCase) })
if ($abiertas.Count -gt 0) {
    $aviso = "Atmosphere está abierta desde $($abiertas[0].Path). Ciérrala del todo (icono junto al reloj > Salir) y vuelve a lanzar las pruebas."
    Write-Host $aviso -ForegroundColor Yellow
    Anotar $aviso
    $registro.Close()
    exit 1
}

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
         ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

# ---------------------------------------------------------------------------------------
# -Suave: lo que se lanza desde aquí hereda la prioridad y los procesadores de este proceso.
# ---------------------------------------------------------------------------------------

$textoSuave = ""
if ($Nucleos -gt 0) { $Suave = $true }
if ($Suave) {
    $hay = [Environment]::ProcessorCount
    $usa = if ($Nucleos -gt 0) { $Nucleos } else { [math]::Max(2, [math]::Floor($hay / 4)) }
    $usa = [int][math]::Min($usa, $hay)
    # Cada compilación de la app puede pedir varios GB al enlazar: una por cada 4 GB libres.
    $libres = 0
    try { $libres = (Get-CimInstance Win32_OperatingSystem -ErrorAction Stop).FreePhysicalMemory / 1MB } catch { }
    $aLaVez = $usa
    if ($libres -gt 0) { $aLaVez = [int][math]::Max(1, [math]::Min($usa, [math]::Floor($libres / 4))) }
    $este = Get-Process -Id $PID
    $prioridad = "normal"
    $donde = "todos los procesadores"
    try { $este.PriorityClass = "BelowNormal"; $prioridad = "baja" } catch { }
    if ($hay -lt 63) {
        # Los últimos: los primeros son los que más usan Windows y los demás programas.
        try {
            $mascara = (([long]1 -shl $usa) - 1) -shl ($hay - $usa)
            $este.ProcessorAffinity = [IntPtr]$mascara
            $donde = "$usa de $hay procesadores"
        } catch { }
    }
    $env:CARGO_BUILD_JOBS = "$aLaVez"
    $env:RUST_TEST_THREADS = "$usa"
    $textoSuave = "suave: prioridad $prioridad, $donde, $aLaVez compilaciones a la vez"
}

# ---------------------------------------------------------------------------------------
# Lectura de la salida: cuántos tests pasaron y, si algo falló, las líneas que lo explican.
# ---------------------------------------------------------------------------------------

# Totales de toda la ejecución: cada test cuenta uno, sea rápido o largo.
$script:totalPasan = 0
$script:totalFallan = 0

function Contar-Tests([string[]]$lineas) {
    $p = 0; $f = 0; $i = 0
    foreach ($l in $lineas) {
        if ($l -match 'test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored') {
            $p += [int]$Matches[1]; $f += [int]$Matches[2]; $i += [int]$Matches[3]
        }
    }
    $script:totalPasan += $p
    $script:totalFallan += $f
    if ($p + $f + $i -eq 0) { return "" }
    $t = "$p tests pasan"
    if ($f) { $t += ", $f fallan" }
    if ($i) { $t += " ($i largos no incluidos aquí)" }
    return $t
}

function Detalle-Fallo([string[]]$lineas) {
    $d = New-Object System.Collections.Generic.List[string]

    # 1. Tests que fallaron, con su mensaje (bloques "---- nombre stdout ----").
    $fallidos = $lineas | Where-Object { $_ -match '^test (\S+) \.\.\. FAILED' } |
        ForEach-Object { ($_ -split ' ')[1] }
    if ($fallidos) {
        $d.Add("Tests que fallan: " + (($fallidos | Select-Object -Unique) -join ", "))
        $dentro = $false; $n = 0
        foreach ($l in $lineas) {
            if ($l -match '^---- (\S+) stdout ----') { $dentro = $true; $n = 0; $d.Add(""); $d.Add($l); continue }
            if ($dentro) {
                if ($l -match '^failures:$' -or $l -match '^---- ') { $dentro = $false; continue }
                if ($n -lt 25 -and $l.Trim() -ne "") { $d.Add("    $l"); $n++ }
            }
        }
    }

    # 1b. Con --nocapture, "FAILED" cae en otra línea: se localizan por el pánico.
    if (-not $fallidos) {
        for ($k = 0; $k -lt $lineas.Count; $k++) {
            if ($lineas[$k] -match "^thread '([^']+)' .*panicked at (.+)") {
                $fallidos = @($fallidos) + $Matches[1]
                $d.Add("")
                $d.Add("Falla $($Matches[1]) en $($Matches[2])")
                # Lo que imprimió justo antes y el mensaje del fallo.
                if ($k -gt 0 -and $lineas[$k - 1].Trim() -ne "") { $d.Add("    " + $lineas[$k - 1]) }
                for ($j = $k + 1; $j -lt $lineas.Count -and $j -le $k + 4; $j++) {
                    if ($lineas[$j] -match '^note: run with' -or $lineas[$j].Trim() -eq "") { break }
                    $d.Add("    " + $lineas[$j])
                }
            }
        }
    }

    # 2. Errores de compilación, clippy o cargo deny ("error..." y sus líneas de contexto).
    if (-not $fallidos) {
        $n = 0; $bloque = 0
        for ($k = 0; $k -lt $lineas.Count -and $bloque -lt 8; $k++) {
            $l = $lineas[$k]
            if ($l -match '^error(\[|:)' -and $l -notmatch '^error: could not compile' -and
                $l -notmatch '^error: test failed') {
                $bloque++
                $d.Add("")
                $d.Add($l)
                for ($j = $k + 1; $j -lt $lineas.Count -and $j -le $k + 12; $j++) {
                    if ($lineas[$j].Trim() -eq "") { break }
                    $d.Add("    " + $lineas[$j])
                }
            }
        }
    }

    # 3. cargo fmt: qué archivos no tienen el formato correcto.
    $fmt = $lineas | Where-Object { $_ -match '^Diff in (.+?):(\d+)' } | ForEach-Object { $_ }
    if ($fmt) {
        $d.Add("Formato incorrecto (arreglar con: cargo fmt --all):")
        $fmt | Select-Object -First 15 | ForEach-Object { $d.Add("    $_") }
    }

    # 4. cargo audit: vulnerabilidades.
    $audit = $lineas | Where-Object { $_ -match '^(Crate|Version|Title|ID|Solution|URL):' }
    if ($audit) {
        $d.Add("Vulnerabilidades encontradas:")
        $audit | Select-Object -First 30 | ForEach-Object { $d.Add("    $_") }
    }

    # 5. Programas de prueba que terminan con "RESULTADO: …".
    $lineas | Where-Object { $_ -match '^RESULTADO:' } | ForEach-Object { $d.Add($_) }

    # Si no se reconoce nada, las últimas líneas.
    if ($d.Count -eq 0) {
        $d.Add("(Últimas líneas de la salida)")
        $lineas | Where-Object { $_.Trim() -ne "" } | Select-Object -Last 15 |
            ForEach-Object { $d.Add("    $_") }
    }
    return ,$d
}

function Guardar([string]$nombre, [string]$estado, [double]$segundos, [string]$bien, $detalle) {
    $resultados.Add([pscustomobject]@{
        Paso = $nombre; Resultado = $estado; Segundos = $segundos; Bien = $bien; Detalle = $detalle
    })
}

function Paso([string]$nombre, [string]$programa, [string[]]$argumentos) {
    $linea = "`n==================== $nombre ====================`n> $programa $($argumentos -join ' ')"
    Write-Host $linea -ForegroundColor Cyan
    $registro.WriteLine($linea)
    $script:salida = New-Object System.Collections.Generic.List[string]
    $t = Get-Date
    # 2>&1 junta la salida de error; "$_" la convierte en texto para que PowerShell no la
    # pinte como un fallo suyo. El resultado lo da el código de salida.
    & $programa @argumentos 2>&1 | ForEach-Object {
        $t2 = "$_"
        # PowerShell 5 convierte las líneas vacías de la salida de error en este texto.
        if ($t2 -eq "System.Management.Automation.RemoteException") { $t2 = "" }
        Write-Host $t2
        Anotar $t2
    }
    $codigo = $LASTEXITCODE
    $segundos = [math]::Round(((Get-Date) - $t).TotalSeconds, 1)
    $lineas = $script:salida.ToArray()
    if ($codigo -eq 0) {
        Guardar $nombre "OK" $segundos (Contar-Tests $lineas) $null
    } else {
        Guardar $nombre "FALLO ($codigo)" $segundos (Contar-Tests $lineas) (Detalle-Fallo $lineas)
    }
}

if ($Carpeta) {
    New-Item -ItemType Directory -Force -Path $Carpeta | Out-Null
    $env:ATM_CARPETA_PRUEBAS = $Carpeta
} else {
    $Carpeta = Join-Path $raiz "atm-pruebas\temporales"
    New-Item -ItemType Directory -Force -Path $Carpeta | Out-Null
}
# Vacía la carpeta de temporales: restos de tests cortados de golpe (Ctrl+C, cierre de la
# ventana). Solo atm-pruebas\temporales del proyecto, nunca una elegida con -Carpeta, por
# si tiene otras cosas, y nunca atm-pruebas\permanentes.
function Vaciar-Pruebas {
    if ($env:ATM_CARPETA_PRUEBAS) { return }
    if ((Split-Path -Leaf $Carpeta) -ne "temporales") { return }
    $dentro = Get-ChildItem $Carpeta -Force -ErrorAction SilentlyContinue
    foreach ($e in $dentro) {
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $e.FullName
    }
}
Vaciar-Pruebas

# ---------------------------------------------------------------------------------------
# -Completas [lista]: qué baterías.
# ---------------------------------------------------------------------------------------

# Todas las baterías largas del espacio de trabajo: <módulo>\tests\fase<N>_set_<x>.rs.
function Todas-Las-Baterias {
    Get-ChildItem -Path $raiz -Directory |
        Where-Object { Test-Path (Join-Path $_.FullName "Cargo.toml") } |
        ForEach-Object {
            $modulo = $_
            $tests = Join-Path $modulo.FullName "tests"
            if (Test-Path $tests) {
                Get-ChildItem -Path $tests -Filter "fase*_set_*.rs" -File | ForEach-Object {
                    $m = Select-String -Path (Join-Path $modulo.FullName "Cargo.toml") `
                         -Pattern '^name\s*=\s*"([^"]+)"' | Select-Object -First 1
                    if ($_.BaseName -match '^fase(\d+)_set_([a-z0-9]+)$') {
                        [pscustomobject]@{
                            Paquete = $m.Matches[0].Groups[1].Value
                            Bateria = $_.BaseName
                            Fase = $Matches[1]
                            Set = $Matches[2]
                        }
                    }
                }
            }
        } | Sort-Object Bateria
}

# La lista llega como un solo texto («1a,1a2,1b») desde pruebas.cmd, o como varios si se
# separa con espacios o se llama al script desde PowerShell: se junta y se vuelve a partir.
$pedidas = @(($Lista -join " ") -split '[,;\s()]+' | Where-Object { $_ -ne "" } |
             ForEach-Object { $_.ToLower() })
if ($pedidas.Count -and -not $Completas -and $Modo -ne "Completas") {
    Write-Host "No se entiende: $($pedidas -join ' '). Para elegir baterías: -Completas 1a,1a2,1b" -ForegroundColor Red
    exit 2
}
if ($Completas) { $Modo = "Completas" }
$elegidas = $null
if ($pedidas.Count) {
    if ($Fase -ge 0 -or $Set) {
        Write-Host "Usa la lista de -Completas o -Fase/-Set, no las dos cosas." -ForegroundColor Red
        exit 2
    }
    $todas = @(Todas-Las-Baterias)
    $elegidas = New-Object System.Collections.Generic.List[object]
    $malas = @()
    foreach ($p in $pedidas) {
        if ($p -notmatch '^(\d+)([a-z]\d*)?$') { $malas += $p; continue }
        $f = $Matches[1]; $x = $Matches[2]
        $estas = @($todas | Where-Object { $_.Fase -eq $f -and (-not $x -or $_.Set -eq $x) })
        if (-not $estas.Count) { $malas += $p; continue }
        foreach ($b in $estas) {
            if (-not ($elegidas | Where-Object { $_.Bateria -eq $b.Bateria })) { $elegidas.Add($b) }
        }
    }
    if ($malas.Count) {
        Write-Host "No hay ninguna batería para: $($malas -join ', ')" -ForegroundColor Red
        Write-Host "Las que hay: $((@($todas | ForEach-Object { "$($_.Fase)$($_.Set)" })) -join ', ')"
        exit 2
    }
}
$descripcion = if ($elegidas) {
    "baterías: " + ((@($elegidas | ForEach-Object { "$($_.Fase)$($_.Set)" })) -join ", ")
} else {
    "fase: $(if ($Fase -ge 0) { $Fase } else { 'todas' }) - set: $(if ($Set) { $Set } else { 'todos' })"
}

$cabecera = "Pruebas de Atmosphere - $fecha - modo: $Modo - $descripcion - administrador: $admin"
if ($textoSuave) { $cabecera += " - $textoSuave" }
Write-Host $cabecera
$registro.WriteLine($cabecera)

if ($SoloAdmin) { $SoloLargas = $true; $SinManuales = $true; $Modo = "Completas" }
# Con -Filtro se quiere repetir algo concreto: sin preguntas manuales.
if ($Filtro) { $SinManuales = $true }

if (-not $SoloLargas) {
    Paso "Formato"        "cargo" @("fmt", "--all", "--check")
    Paso "Clippy"         "cargo" @("clippy", "--workspace", "--all-targets", "--", "-D", "warnings")
    Paso "Tests rápidos"  "cargo" @("test", "--workspace")
    Paso "cargo deny"     "cargo" @("deny", "check")
    # Igual que la integración continua: los avisos (sin mantenimiento, etc.) también fallan.
    Paso "cargo audit"    "cargo" @("audit", "--deny", "warnings")
}

if ($Modo -eq "Completas") {
    $patron = "fase" + $(if ($Fase -ge 0) { "$Fase" } else { "*" }) + "_set_" +
              $(if ($Set) { $Set.ToLower() } else { "*" }) + ".rs"
    if ($elegidas) {
        $baterias = @($elegidas | Sort-Object Bateria)
        $patron = $descripcion
    } else {
        $baterias = @(Todas-Las-Baterias | Where-Object { "$($_.Bateria).rs" -like $patron })
    }
    if (-not $baterias.Count) {
        Write-Host "`nNo hay baterías largas que cumplan '$patron'." -ForegroundColor Yellow
        Guardar "Baterías largas" "SALTADA" 0 "no hay ninguna que cumpla '$patron'" $null
    }

    $hayAdmin = $false
    foreach ($b in $baterias) {
        $base = @("test", "--release", "-p", $b.Paquete, "--test", $b.Bateria)
        $extra = @("--")
        if ($SoloAdmin) {
            $extra += "admin"
        } elseif ($Filtro) {
            $extra += $Filtro
        }
        $extra += @("--ignored", "--nocapture", "--test-threads=1")
        if (-not $Extensas) { $extra += @("--skip", "extensa") }
        if (-not $admin -and -not $SoloAdmin) {
            $extra += @("--skip", "admin")
            # ¿Tiene esta batería tests de administrador? (ya está compilada: es rápido)
            $lista = & cargo @($base + @("--", "--ignored", "--list")) 2>$null
            if ($lista | Where-Object { "$_" -match 'admin.*: test$' -and (-not $Filtro -or "$_" -match [regex]::Escape($Filtro)) }) {
                $hayAdmin = $true
            }
        }
        $nombre = if ($SoloAdmin) { "Batería $($b.Bateria) (administrador)" } else { "Batería $($b.Bateria)" }
        Paso $nombre "cargo" ($base + $extra)
    }

    if (-not $SinManuales) {
        $conManual = @($baterias | Where-Object { Test-Path (Join-Path $PSScriptRoot "manuales\$($_.Bateria).ps1") })
        $manuales = @($conManual | ForEach-Object { Join-Path $PSScriptRoot "manuales\$($_.Bateria).ps1" })
        foreach ($paquete in @($conManual | ForEach-Object { $_.Paquete } | Select-Object -Unique)) {
            # Los programas de prueba, compilados antes: el tiempo máximo de cada prueba
            # manual no debe incluir una compilación.
            Paso "Compilar programas de prueba ($paquete)" "cargo" @("build", "--release", "-p", $paquete, "--examples")
        }
        foreach ($manual in $manuales) {
            $bat = [System.IO.Path]::GetFileNameWithoutExtension($manual)
            $nombre = "Manual $bat"
            $linea = "`n==================== $nombre (máximo $TiempoManual s) ===================="
            Write-Host $linea -ForegroundColor Cyan
            $registro.WriteLine($linea)
            $pasos = Join-Path $raiz "target\pruebas-$fecha-$bat.pasos.txt"
            Remove-Item -Force -ErrorAction SilentlyContinue $pasos
            # Los Word que ya estaban abiertos no se tocan nunca; solo los que abra la prueba.
            $wordAntes = @(Get-Process WINWORD -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
            $t = Get-Date
            $p = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList @(
                "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$manual`"",
                "-Carpeta", "`"$Carpeta`"", "-Registro", "`"$pasos`"")
            $null = $p.Handle   # sin esto, PowerShell 5 no siempre da el código de salida
            $vistas = 0
            $lista = New-Object System.Collections.Generic.List[string]
            function Mostrar-Pasos {
                if (Test-Path $pasos) {
                    $todas = @(Get-Content $pasos -Encoding UTF8)
                    for ($k = $script:vistas; $k -lt $todas.Count; $k++) {
                        Write-Host $todas[$k]
                        $registro.WriteLine($todas[$k])
                        $lista.Add($todas[$k])
                    }
                    $script:vistas = $todas.Count
                }
            }
            $agotado = $false
            while (-not $p.HasExited) {
                Start-Sleep -Milliseconds 500
                Mostrar-Pasos
                if (((Get-Date) - $t).TotalSeconds -gt $TiempoManual) { $agotado = $true; break }
            }
            Mostrar-Pasos
            $segundos = [math]::Round(((Get-Date) - $t).TotalSeconds, 1)
            if ($agotado) {
                Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
                Get-Process WINWORD -ErrorAction SilentlyContinue |
                    Where-Object { $wordAntes -notcontains $_.Id } |
                    Stop-Process -Force -ErrorAction SilentlyContinue
                $ultimo = if ($lista.Count) { $lista[$lista.Count - 1] } else { "(ninguno)" }
                # No es un fallo de Atmosphere sino del programa del equipo (Word, etc.), que no
                # respondió: se salta, con el motivo. Un resultado incorrecto sí es FALLO.
                $detalle = @(
                    "No terminó en $TiempoManual s; se ha cortado y se ha cerrado el programa que abrió.",
                    "Último paso: $ultimo",
                    "Causa probable: el programa espera un diálogo que no se ve (primer uso, inicio de",
                    "sesión, etiqueta de confidencialidad, guardar en OneDrive…). El bloqueo de archivos",
                    "lo sigue comprobando el test rápido que lo simula.")
                Guardar $nombre "SALTADA" $segundos "el programa no respondió en $TiempoManual s" ([string[]]$detalle)
            } else {
                switch ($p.ExitCode) {
                    0 { Guardar $nombre "OK" $segundos "" $null }
                    2 { Guardar $nombre "SALTADA" $segundos "falta algo en este equipo (ver registro)" $null }
                    default { Guardar $nombre "FALLO ($($p.ExitCode))" $segundos "" (Detalle-Fallo $lista.ToArray()) }
                }
            }
        }
    }

    if ($hayAdmin) {
        Write-Host "`nHay pruebas que necesitan permisos de administrador y se han saltado." -ForegroundColor Yellow
        $r = Read-Host "¿Lanzarlas ahora en una ventana de administrador? Windows pedirá confirmación (s/n)"
        $nombre = "Tests de administrador (otra ventana)"
        if ($r -match '^[sS]') {
            $informeAdmin = Join-Path $raiz "target\pruebas-$fecha-admin.informe.txt"
            $args2 = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$PSCommandPath`"",
                       "-SoloAdmin", "-Informe", "`"$informeAdmin`"")
            if ($env:ATM_CARPETA_PRUEBAS) { $args2 += @("-Carpeta", "`"$Carpeta`"") }
            if ($Extensas) { $args2 += "-Extensas" }
            if ($Suave) { $args2 += @("-Suave", "-Nucleos", "$usa") }
            if ($elegidas) {
                $args2 += @("-Completas", ((@($elegidas | ForEach-Object { "$($_.Fase)$($_.Set)" })) -join ","))
            } else {
                if ($Fase -ge 0) { $args2 += @("-Fase", "$Fase") }
                if ($Set) { $args2 += @("-Set", $Set) }
            }
            $t = Get-Date
            try {
                $p = Start-Process powershell -Verb RunAs -ArgumentList $args2 -Wait -PassThru
                $segundos = [math]::Round(((Get-Date) - $t).TotalSeconds, 1)
                $texto = if (Test-Path $informeAdmin) { Get-Content $informeAdmin -Encoding UTF8 } else { @("(la ventana no dejó informe)") }
                # Sus tests también cuentan en el total.
                foreach ($l in $texto) {
                    if ($l -match '^TOTAL: \d+ tests ejecutados - (\d+) pasan, (\d+) fallan') {
                        $script:totalPasan += [int]$Matches[1]
                        $script:totalFallan += [int]$Matches[2]
                    }
                }
                if ($p.ExitCode -eq 0) {
                    Guardar $nombre "OK" $segundos "informe: $informeAdmin" $null
                } else {
                    Guardar $nombre "FALLO ($($p.ExitCode))" $segundos "" ([string[]]$texto)
                }
            } catch {
                Guardar $nombre "SALTADA" 0 "no se concedió el permiso de administrador" $null
            }
        } else {
            Guardar $nombre "SALTADA" 0 "no se quiso lanzarlas" $null
        }
    }
}

# ---------------------------------------------------------------------------------------
# Informe final
# ---------------------------------------------------------------------------------------

$texto = New-Object System.Collections.Generic.List[string]
$texto.Add("INFORME DE PRUEBAS - $fecha - modo $Modo - administrador: $admin")
if ($textoSuave) { $texto.Add("Modo $textoSuave (los tiempos no se comparan con una pasada normal)") }
$filtros = @()
if ($SoloLargas) { $filtros += "solo largas" }
if ($Fase -ge 0) { $filtros += "fase $Fase" }
if ($Set) { $filtros += "set $Set" }
if ($elegidas) { $filtros += $descripcion }
if ($Filtro) { $filtros += "filtro '$Filtro'" }
if ($filtros.Count) { $texto.Add("OJO: ejecución parcial (" + ($filtros -join ", ") + ")") }
$texto.Add("")
$texto.Add("TOTAL: $($script:totalPasan + $script:totalFallan) tests ejecutados - $($script:totalPasan) pasan, $($script:totalFallan) fallan")
$texto.Add("")
$ok = @($resultados | Where-Object { $_.Resultado -eq "OK" })
$mal = @($resultados | Where-Object { $_.Resultado -like "FALLO*" })
$salt = @($resultados | Where-Object { $_.Resultado -eq "SALTADA" })

$texto.Add("BIEN ($($ok.Count))")
foreach ($r in $ok) {
    $extra = if ($r.Bien) { " - $($r.Bien)" } else { "" }
    $texto.Add("  [OK]  $($r.Paso) ($($r.Segundos) s)$extra")
}
if ($salt.Count) {
    $texto.Add("")
    $texto.Add("SALTADAS ($($salt.Count))")
    foreach ($r in $salt) {
        $texto.Add("  [--]  $($r.Paso) - $($r.Bien)")
        foreach ($l in $r.Detalle) { $texto.Add("      $l") }
    }
}
$texto.Add("")
$texto.Add("MAL ($($mal.Count))")
if (-not $mal.Count) { $texto.Add("  Nada.") }
foreach ($r in $mal) {
    $texto.Add("")
    $extra = if ($r.Bien) { " - $($r.Bien)" } else { "" }
    $texto.Add("  [FALLO]  $($r.Paso) ($($r.Segundos) s)$extra")
    foreach ($l in $r.Detalle) { $texto.Add("      $l") }
}
$texto.Add("")
$texto.Add("Salida completa: $log")

Write-Host "`n==================== INFORME ====================" -ForegroundColor Cyan
foreach ($l in $texto) {
    $color = if ($l -match '^\s*\[FALLO\]|^MAL \([1-9]|^TOTAL: .* [1-9]\d* fallan') { "Red" } elseif ($l -match '^TOTAL:') { "Green" } elseif ($l -match '^OJO') { "Yellow" } elseif ($l -match '^\s*\[FALLO\]') { "Red" } elseif ($l -match '^\s*\[OK\]') { "Green" } elseif ($l -match '^\s*\[--\]') { "Yellow" } else { "Gray" }
    Write-Host $l -ForegroundColor $color
}
[System.IO.File]::WriteAllLines($Informe, $texto, $utf8)
$registro.WriteLine("")
foreach ($l in $texto) { $registro.WriteLine($l) }
$registro.Close()
Write-Host "Informe guardado en: $Informe"
Vaciar-Pruebas
$restos = Get-ChildItem $Carpeta -Force -ErrorAction SilentlyContinue | Select-Object -First 1
if ($restos) {
    Write-Host "No se pudieron borrar algunos archivos de prueba de $Carpeta (¿algún programa los tiene abiertos?)." -ForegroundColor Yellow
}

if ($SoloAdmin) { Read-Host "`nPulsa Enter para cerrar esta ventana" | Out-Null }
if ($mal.Count -gt 0) { exit 1 } else { exit 0 }
