# TT-0.09 — Análisis de una carpeta con Microsoft Defender

**Estado:** funciona. Hecha (2026-11-16). Comprobado en Windows el 2026-11-16: carpeta limpia sin detecciones, EICAR detectado con amenaza y archivo, sin permisos de administrador.

**Equipo de la prueba:** PC de sobremesa con placa Gigabyte B650 EAGLE AX, Windows 11 Pro N (10.0.26200). Microsoft Defender 4.18.26100.4 en modo Normal, único antivirus registrado.

## Qué se ha hecho

- `platform/src/defender.rs`: lanza `MpCmdRun.exe -Scan -ScanType 3 -File <carpeta> -DisableRemediation` y traduce el resultado a una de tres respuestas: **sin detecciones**, **detecciones** (con amenaza y archivo) o **no se pudo analizar** (con el motivo).
- Busca `MpCmdRun.exe` en la plataforma actualizada de Defender (`%ProgramData%\Microsoft\Windows Defender\Platform\<versión más alta>\`) y, si no, en `%ProgramFiles%\Windows Defender\`.
- `-DisableRemediation`: Defender **solo informa**, no pone en cuarentena ni borra. Encaja con D-26 ("se informa y el usuario decide"). Efectos secundarios documentados por Microsoft: ignora las exclusiones configuradas y analiza dentro de comprimidos. El programa tiene `--remediar` para comparar.
- Lee el estado de Defender con `Get-MpComputerStatus` (modo, antivirus activo, tiempo real, versión) y los antivirus registrados en el Centro de seguridad de Windows.
- Regla de seguridad: un código de salida distinto de 0 o 2, o un fallo al lanzar, es **"no se pudo analizar"**, nunca "sin detecciones". Hay un test que lo comprueba.
- El archivo EICAR está guardado cifrado (XOR) en el código: si el texto estuviera tal cual, Defender pondría en cuarentena el propio código fuente o el ejecutable.
- 10 tests de la lógica (interpretar códigos y salida, ausencia de Defender, UTF-16, estado, EICAR). Corren en cualquier sistema.

## Cómo ejecutarlo (en el PC de Windows)

```
cargo run -p atmosphere-platform --example defender -- estado
cargo run -p atmosphere-platform --example defender -- analizar C:\ruta\a\una\carpeta
cargo run -p atmosphere-platform --example defender -- eicar
cargo run -p atmosphere-platform --example defender -- eicar --remediar
```

Termina con código 0 (sin detecciones), 2 (detecciones) o 1 (no se pudo analizar), y muestra la salida completa de `MpCmdRun.exe`.

**Verificación del set B:**

3. `analizar` sobre una carpeta limpia → "sin detecciones". Anotar la duración.
4. `eicar` → crea `%TEMP%\atmosphere-prueba-eicar\eicar.com` y dice si Defender lo borró al escribirlo. Lo más probable con la protección en tiempo real activa es que lo borre en el momento: anotarlo. Para probar la detección por análisis, desactivar el tiempo real, ejecutar `eicar` (debe decir "DETECCIONES" con `Virus:DOS/EICAR_Test_File`) y volver a activarlo.
5. **Sin Defender disponible:** el programa debe decir "no se pudo analizar", nunca "sin detecciones". Ocurre con otro antivirus instalado (Defender en modo pasivo o desactivado) o con Defender deshabilitado por directiva; si hay un equipo así, ejecutar `estado` y `analizar` en él. Si no lo hay, el caso queda cubierto por dos tests: `sin_defender_es_no_analizado_nunca_limpio` (no hay `MpCmdRun.exe`, o no se puede lanzar) y `cualquier_otro_codigo_es_no_analizado_nunca_limpio` (Defender responde con error, como el `0x800106BA` de servicio parado). Desactivar solo la protección en tiempo real no sirve de prueba: el análisis funciona igual y dice "sin detecciones", que en ese caso es lo correcto.
6. Ejecutar `analizar` desde una consola **sin** permisos de administrador: anotar si funciona.

## Resultados

| Prueba | Resultado en Windows |
|---|---|
| `estado` (modo, tiempo real, antivirus registrados) | Modo Normal, antivirus activo, tiempo real activo, versión 4.18.26100.4, único antivirus registrado: Windows Defender. `MpCmdRun.exe` encontrado en `C:\ProgramData\Microsoft\Windows Defender\Platform\4.18.26100.4-0\`. |
| Carpeta limpia | Sin detecciones (código 0) en `F:\Atmosphere\docs`, 156 archivos, 0,07 s. |
| EICAR con tiempo real activo | **Defender no lo borró** (configurado para detectar sin eliminar automáticamente): el archivo seguía ahí 3 s después de escribirlo, y también tras el análisis. El análisis sí lo detecta (código 2, `Virus:DOS/EICAR_Test_File`, archivo correcto, 0,03 s). Ver limitaciones. |
| EICAR con tiempo real desactivado | Primera ejecución (estado del tiempo real sin anotar): mismo resultado, detectado y el archivo se queda. No hace falta repetirla: con el tiempo real activo el análisis se comporta igual. |
| EICAR con `--remediar` | No probado. No bloquea: la app usará el modo solo informar. |
| Sin Defender disponible (otro antivirus o directiva) | Sin equipo para probarlo. Cubierto por los tests `sin_defender_es_no_analizado_nunca_limpio` y `cualquier_otro_codigo_es_no_analizado_nunca_limpio` (paso 5 del plan). |
| Sin permisos de administrador | Funciona: todas las pruebas se lanzaron desde una PowerShell sin administrador. |
| ¿La salida real coincide con el formato que espera el programa? | Sí, exactamente: `Threat : …` y `file : …` dentro del bloque `LIST OF DETECTED THREATS`, en texto normal (no UTF-16). El programa extrae amenaza y ruta sin errores. |

## Limitaciones encontradas

- El formato de la salida de `MpCmdRun.exe` no es una interfaz estable. Con la versión 4.18.26100.4 coincide con el que espera el programa; si cambiara, el programa sigue diciendo "detecciones" porque lo decide el código de salida, solo perdería el detalle.
- El análisis bloquea hasta que termina y no tiene tope de tiempo. En la app irá en segundo plano y cancelable (HU-1.08).
- macOS no tiene una forma pública de pedir un análisis (ARQ 6.11); allí este paso no existe.

- **Con la protección en tiempo real activa, Defender no eliminó el EICAR recién escrito** en `%TEMP%`, ni a los 3 s ni después del análisis. Motivo: en este equipo Defender está configurado para detectar las amenazas pero no eliminarlas automáticamente. El análisis lo detecta igual. No afecta a Atmosphere: no depende de lo que haga el tiempo real, sino del análisis bajo demanda, y en modo solo informar el resultado es el mismo con cualquier configuración. Además, `-DisableRemediation` ignora las exclusiones, así que al compartir se analiza todo.
- En PowerShell 5.1, redirigir la salida de `cargo` con `2>&1` muestra un falso `NativeCommandError` aunque termine bien. Es cosa de PowerShell, no del programa.

## Qué cambia en el diseño

Nada. El paso del antivirus de ARQ 6.11 se puede hacer tal como está escrito: en modo solo informar, sin administrador, y con "no se pudo analizar" si Defender no está.

## Pendiente

- Opcional: probar en un equipo con otro antivirus (paso 5) y el modo `--remediar`.
