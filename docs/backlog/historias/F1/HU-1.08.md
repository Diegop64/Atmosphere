---
id: HU-1.08
titulo: Análisis al compartir: antivirus del sistema
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: S
estado: hecha
depende_de: [HU-1.07, TT-0.09]
vistas: [V-06]
avisos: []
---

# HU-1.08 — Análisis al compartir: antivirus del sistema

**Como** usuario de la app, **quiero** que el análisis incluya el resultado de Microsoft Defender, **para** saber si la carpeta contiene algo detectado como malicioso.

## Cómo se comprueba en la app

- [x] En Windows, el análisis muestra "sin detecciones" o la lista de archivos detectados. — Batería, paso 5.
- [x] Con el archivo de prueba EICAR en la carpeta, aparece como detección. — Batería, paso 5: `Virus:DOS/EICAR_Test_File` con su ruta, en 1,0 s.
- [x] Si Defender no está disponible, se indica y el resto del análisis continúa. — Tests de TT-0.09 (`platform::defender`); el recorrido no depende del antivirus.

## Referencias

- ARQ 6.11 · D-26
- Pantallas (INTERFAZ.md): V-06
- Depende de: HU-1.07, TT-0.09

## Notas de desarrollo

- 2026-12-13, set D: código hecho; **falta comprobarlo en el PC**.
  - Al empezar el análisis se lanza `MpCmdRun.exe` en modo solo informar sobre la carpeta (`platform::defender::analizar_carpeta_cancelable`), sin ventana de consola y en otro hilo. La línea del antivirus dice «Analizando…», «Sin amenazas», las amenazas con sus archivos (botón **Abrir Seguridad de Windows**) o «No se ha podido analizar: motivo» (nunca «sin amenazas» si no se pudo).
  - «Siguiente» no espera a Defender (`D-77`): sigue en segundo plano y su resultado pasa a la carpeta creada: panel de detalles, Ajustes de la carpeta y una tarea en V-12. Cancelar el asistente o cerrar la app cierra `MpCmdRun.exe`.
  - Tests: `cancelar_cierra_el_programa` y los de TT-0.09 en `platform/src/defender.rs`. Integración (`D-74`): `app\tests\fase1_set_d.rs`, paso 5, con el archivo EICAR de verdad (si la protección en tiempo real lo quita al escribirlo, el paso se salta y lo dice). Defender no disponible: lo cubren los tests de TT-0.09.
- 2026-12-14, cierre del set D. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d` (informe `pruebas-2026-12-14_094908`): 226 de 226, la batería `fase1_set_d` con los 16 pasos y ninguno saltado (Defender detectó el EICAR). El usuario no pudo revisar la ventana a fondo y pasó al set E. Después del informe se cambió la lista del explorador para desplegar carpetas con la flecha (solo interfaz).
