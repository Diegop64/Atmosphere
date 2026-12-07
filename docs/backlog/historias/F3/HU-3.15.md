---
id: HU-3.15
titulo: Los dos equipos dejan constancia
fase: 3
epica: E3.3 Confianza y registro
tamano: M
estado: pendiente
depende_de: [HU-3.07, HU-1.36]
vistas: [V-05]
avisos: []
---

# HU-3.15 — Los dos equipos dejan constancia

**Como** usuario de la app, **quiero** que cuando un equipo descarga algo de otro quede registrado en los dos, **para** que cada uno sea responsable de lo que hace y nadie pueda negarlo.

## Cómo se comprueba en la app

- [ ] Tras una descarga, la actividad del anfitrión y la del miembro muestran la misma operación.
- [ ] Cada uno tiene el justificante firmado por el otro, visible en el detalle de la entrada.
- [ ] Recorrer 5 000 fotos genera entradas agrupadas, no 5 000.
- [ ] Una descarga independiente aparece como exportación.
- [ ] Los justificantes se firman con la clave de operación y llevan su certificado (`D-67`); hay cuatro tipos: resultado, sincronizado, descargado y exportado.

## Referencias

- Set I: D-67 · PROTOCOLO 5.4
- ARQ 9.5 · D-29 · ESC-19
- Pantallas (INTERFAZ.md): V-05
- Depende de: HU-3.07, HU-1.36

## Notas de desarrollo

- 2026-11-28, set I: D-67 (set H).
