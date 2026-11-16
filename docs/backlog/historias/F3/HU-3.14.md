---
id: HU-3.14
titulo: Descargar una carpeta para trabajar por mi cuenta
fase: 3
epica: E3.2 Descargar
tamano: M
estado: pendiente
depende_de: [HU-3.08, HU-1.33]
vistas: [V-12, V-14]
avisos: [A-03, A-14, A-34]
---

# HU-3.14 — Descargar una carpeta para trabajar por mi cuenta

**Como** usuario de una carpeta compartida de otro equipo, **quiero** llevarme una copia suelta de una carpeta de otro equipo, **para** hacer cambios libremente, fuera del control de versiones.

## Cómo se comprueba en la app

- [ ] Elijo una carpeta remota y un destino: se muestra el tamaño y, al terminar, la copia es idéntica (mismas huellas).
- [ ] La copia no contiene ningún archivo añadido por la app.
- [ ] Modificar la copia no genera ningún cambio pendiente.
- [ ] Puedo pedir la carpeta tal como estaba en una fecha pasada.
- [ ] Si el original cambia durante la descarga, la copia corresponde a un solo momento.

## Referencias

- ARQ 8.5 · D-25
- Pantallas (INTERFAZ.md): V-12, V-14
- Avisos (INTERFAZ.md, sección 6): A-03, A-14, A-34
- Depende de: HU-3.08, HU-1.33

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
