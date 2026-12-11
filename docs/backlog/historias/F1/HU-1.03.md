---
id: HU-1.03
titulo: Ver el estado de la app y del equipo
fase: 1
epica: E1.1 Esqueleto de la app
tamano: S
estado: hecha
depende_de: [HU-1.02]
vistas: [V-13]
avisos: [A-10]
---

# HU-1.03 — Ver el estado de la app y del equipo

**Como** usuario de la app, **quiero** una pantalla con la versión de la app, el equipo y los avisos de seguridad, **para** saber de un vistazo si algo necesita mi atención.

## Cómo se comprueba en la app

- [x] Ajustes muestra la versión de la app y del esquema de datos.
- [x] Si el disco del sistema o el de una carpeta compartida no está cifrado (BitLocker), aparece una franja de aviso visible que explica cómo activarlo.
- [ ] Con los discos cifrados, el aviso no aparece. — **Sin comprobar a mano:** el `C:` del PC no está cifrado (batería, paso 13). Lo cubren el test de cada valor de la propiedad (`volumen::tests::solo_los_valores_conocidos_se_interpretan`) y la rama «cifrado» de la batería, que se ejecutará sola en un equipo con BitLocker.
- [x] El aviso se puede posponer, pero vuelve a aparecer al reiniciar mientras siga sin cifrar.

## Referencias

- ARQ 9.6 · D-16
- Pantallas (INTERFAZ.md): V-13
- Avisos (INTERFAZ.md, sección 6): A-10
- Depende de: HU-1.02

## Notas de desarrollo

- 2026-12-10, set A: código hecho. **Cerrada el 2026-12-11** (ver la última nota).
  - **El aviso de disco sin cifrar pasa a la fase 1** (`D-73`, decidido por el usuario; resolución de PA-03). BitLocker se lee **sin administrador** con la propiedad del shell `System.Volume.BitLockerProtection` (la que usa el Explorador). Solo se interpretan 1, 3 y 5 (cifrado) y 2 (sin cifrar); lo demás es «No se puede comprobar», sin avisos falsos (`platform::volumen`).
  - En la fase 1 aún no hay carpetas compartidas: se comprueba el disco del sistema (`%SystemDrive%`). El set B añadirá el de cada carpeta compartida.
  - La franja A-10 tiene «Cómo activarlo», que abre el panel de BitLocker o, en Windows Home, el cifrado de dispositivo de Configuración, sin abrir páginas web. También tiene «Recordármelo más tarde», que vale para la sesión: el aviso vuelve al reiniciar.
  - Ajustes y estado muestra Estado (resumen, cifrado, espacio libre y los huecos de los sets siguientes), Este equipo (nombre editable, huella, identificador, dónde está la clave, clave de administración, modo, versión de la app y del esquema) y General (interruptores visibles, que se activan en los sets S y T).
  - Código: `platform/src/volumen.rs`, `app/src/lib.rs` (`avisos`, `ajustes`, `ayuda_cifrado`), `app/ui/main.js`. Tests: `platform/src/volumen.rs` (cada valor de la propiedad) y `core/tests/equipo.rs` (`hu103_…`).
  - Integración (`D-74`): `app\tests\fase1_set_a.rs`, pasos 8, 10, 11 y 13: el disco del sistema de verdad, versiones, nombre y A-10 (aparece, se pospone y vuelve al reiniciar si el disco no está cifrado).
- 2026-12-11, cierre del set A. En el PC con Windows: `.\pruebas -Modo Completas -Fase 1 -Set a` (informe `pruebas-2026-12-11_090148`) con 176 de 176 tests. La batería `fase1_set_a` hizo los 15 pasos con el TPM de verdad (huella de prueba `E6F5-2AD1-E7D3-1417`, borrada al terminar). El usuario comprobó la ventana a mano.
  - En el PC, `C:` está **sin cifrar**: el aviso A-10 apareció, se pospuso y volvió al reiniciar (batería, paso 13).
