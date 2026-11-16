---
id: HU-4.02
titulo: Editar un archivo de otro equipo
fase: 4
epica: E4.1 Cambiar a distancia
tamano: L
estado: pendiente
depende_de: [HU-4.01, HU-3.07]
vistas: [V-01, V-09]
avisos: [A-33]
---

# HU-4.02 — Editar un archivo de otro equipo

**Como** usuario de una carpeta compartida de otro equipo, **quiero** abrir un documento que está en otro equipo, editarlo con su programa y que el cambio se guarde allí, **para** trabajar con archivos remotos como con los míos.

## Cómo se comprueba en la app

- [ ] "Abrir para editar" descarga el archivo y lo abre con su programa.
- [ ] Al guardar, el otro equipo muestra una versión nueva en menos de 5 segundos, con mi equipo como autor.
- [ ] En el otro equipo, el archivo en disco tiene mi cambio y la versión anterior se puede recuperar.
- [ ] El archivo muestra "con cambios pendientes" mientras se envía y "al día" al terminar.
- [ ] Al cerrar el archivo con el cambio ya entregado, la copia de trabajo desaparece de mi equipo: no queda ocupando espacio.
- [ ] Para fotos, vídeos y demás archivos no editables solo se ofrece "Abrir", no "Abrir para editar".

## Referencias

- ARQ 7.3, 8.3, 6.16 · D-20, D-29, D-51
- Pantallas (INTERFAZ.md): V-01, V-09
- Avisos (INTERFAZ.md, sección 6): A-33
- Depende de: HU-4.01, HU-3.07

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
