# TT-0.09 — Análisis de una carpeta con Microsoft Defender

**Estado:** la detección funciona en Windows (2026-11-16): Defender encuentra el EICAR y el programa lee la amenaza y el archivo. Faltan el resto de pruebas de la tabla.

**Equipo de la prueba:** PC de Windows de Diego, plataforma de Defender 4.18.26100.4-0 (`C:\ProgramData\Microsoft\Windows Defender\Platform\4.18.26100.4-0\MpCmdRun.exe`). _(rellenar: modelo y versión de Windows)_.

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
| `estado` (modo, tiempo real, antivirus registrados) | _(rellenar)_ |
| Carpeta limpia | _(rellenar: resultado, código, segundos, nº de archivos)_ |
| EICAR con tiempo real activo | _(rellenar: ¿se borró al escribirlo?)_ |
| EICAR con tiempo real desactivado | Detectado: código 2, `Virus:DOS/EICAR_Test_File` en `%TEMP%\atmosphere-prueba-eicar\eicar.com`, análisis de 0,03 s. Con `-DisableRemediation` el archivo **sigue en la carpeta** tras el análisis: Defender solo informa, como se quería. _(confirmar que el tiempo real estaba desactivado: el archivo sobrevivió 3 s tras escribirlo)_ |
| EICAR con `--remediar` | _(rellenar: ¿lo pone en cuarentena?)_ |
| Sin Defender disponible (otro antivirus o directiva) | _(rellenar, o "sin equipo para probarlo: cubierto por los tests `sin_defender_…` y `cualquier_otro_codigo_…`")_ |
| Sin permisos de administrador | _(rellenar)_ |
| ¿La salida real coincide con el formato que espera el programa? | Sí, exactamente: `Threat : …` y `file : …` dentro del bloque `LIST OF DETECTED THREATS`, en texto normal (no UTF-16). El programa extrae amenaza y ruta sin errores. |

## Limitaciones encontradas

- El formato de la salida de `MpCmdRun.exe` no es una interfaz estable. Con la versión 4.18.26100.4 coincide con el que espera el programa; si cambiara, el programa sigue diciendo "detecciones" porque lo decide el código de salida, solo perdería el detalle.
- El análisis bloquea hasta que termina y no tiene tope de tiempo. En la app irá en segundo plano y cancelable (HU-1.08).
- macOS no tiene una forma pública de pedir un análisis (ARQ 6.11); allí este paso no existe.

## Qué cambia en el diseño

Pendiente de la ejecución en Windows. Si se confirma, nada; si `MpCmdRun` no se puede lanzar sin administrador o no funciona, se aplica el plan B del plan de la fase: el análisis al compartir se queda sin este paso en Windows.

## Pendiente

- Ejecutar los pasos 3, 4 y 6 en Windows (y el 5 si hay un equipo con otro antivirus) y rellenar la tabla.
