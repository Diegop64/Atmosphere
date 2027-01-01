---
id: HU-1.52
titulo: Ayuda dentro de la app
fase: 1
epica: E1.1 Esqueleto de la app
tamano: S
estado: hecha
depende_de: [HU-1.46]
vistas: [V-15]
avisos: []
---

# HU-1.52 — Ayuda dentro de la app

**Como** usuario de la app, **quiero** una guía rápida y una explicación clara de qué se puede perder y qué no, **para** entender cómo me protege la app sin leer documentación técnica.

## Cómo se comprueba en la app

- [ ] El menú Ayuda abre la guía rápida y la página "Qué se puede perder y qué no".
- [ ] Esa página coincide con la tabla del apartado 7 de GUIA-CONCEPTOS.md, con las palabras de la interfaz.
- [ ] Explica qué es el freno de seguridad y qué pasa con fotos y archivos grandes.

## Referencias

- INTERFAZ 2.2 · GUIA 7, 8
- Pantallas (INTERFAZ.md): V-15
- Depende de: HU-1.46

## Notas de desarrollo

- 2027-01-01, set T (`D-97`): la vista Ayuda, en `app/ui/main.js` (`abrirAyuda`). Solo las filas de la tabla que ya se cumplen en la fase 1; `app/tests/ayuda.rs` las compara con GUIA-CONCEPTOS, que ahora lleva la fase de cada fila. «Atajos de teclado» (`F1`) es de HU-1.50, set U.
