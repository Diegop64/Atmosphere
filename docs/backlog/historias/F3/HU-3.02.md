---
id: HU-3.02
titulo: Explorar una carpeta compartida de otro equipo
fase: 3
epica: E3.1 Compartir y explorar
tamano: L
estado: pendiente
depende_de: [HU-3.01]
vistas: [V-01, V-02]
avisos: []
---

# HU-3.02 — Explorar una carpeta compartida de otro equipo

**Como** usuario de una carpeta compartida de otro equipo, **quiero** navegar por una carpeta compartida que vive en otro equipo como si fuera mía, **para** ver qué hay sin copiarlo.

## Cómo se comprueba en la app

- [ ] La carpeta compartida de otro equipo se navega igual que una propia, con un distintivo que indica en qué equipo vive.
- [ ] Cada archivo muestra el estado "solo en el otro equipo".
- [ ] Una carpeta compartida de 100 000 archivos se sincroniza por primera vez en menos de 15 segundos por cable.
- [ ] No se ha descargado contenido: el espacio en disco del miembro apenas crece.
- [ ] Cada pasada de sincronización termina con un punto de control de su revisión exacta, y el miembro comprueba la huella del catálogo sobre su copia antes de publicarla (P-2, RP-06).

## Referencias

- Set I: P-2, P-3 · PROTOCOLO 4.2, 5.3, 6.3
- ARQ 7.2, 8.1 · D-05, D-27, D-39 · INV-05, INV-08
- Pantallas (INTERFAZ.md): V-01, V-02
- Depende de: HU-3.01

## Notas de desarrollo

- 2026-11-28, set I: Protocolo v1.1 (set H).
