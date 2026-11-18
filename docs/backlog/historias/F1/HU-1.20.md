---
id: HU-1.20
titulo: Archivos grandes: aviso y protección
fase: 1
epica: E1.3 Versiones
tamano: M
estado: pendiente
depende_de: [HU-1.12]
vistas: [V-01, V-07]
avisos: [A-01, A-02]
---

# HU-1.20 — Archivos grandes: aviso y protección

**Como** dueño de una carpeta compartida, **quiero** que la app me avise de cómo protege un archivo de más de 50 MB, **para** saber que solo guarda sus versiones si lo cambio desde la app.

## Cómo se comprueba en la app

- [ ] Al aparecer en la carpeta compartida un archivo de más de 50 MB, se muestra una vez el aviso de archivo grande.
- [ ] Ese archivo no hace crecer el historial al indexarse.
- [ ] Modificarlo desde el Explorador registra el cambio en la actividad como "contenido anterior no conservado".
- [ ] Cambiar el umbral en Ajustes de la carpeta se refleja en los archivos nuevos.

## Referencias

- ARQ 6.1, 6.12 · D-21, D-22, D-43, D-58
- Pantallas (INTERFAZ.md): V-01, V-07
- Avisos (INTERFAZ.md, sección 6): A-01, A-02
- Depende de: HU-1.12

## Notas de desarrollo

- 2026-11-16, D-58/D-59: el aviso de «solo se guardan versiones si lo cambias desde la app» deja de ser exclusivo de los archivos grandes: revisar el texto del aviso para que cubra también los documentos editados con un programa que escribe encima.
