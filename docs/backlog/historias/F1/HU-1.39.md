---
id: HU-1.39
titulo: Freno de seguridad ante cambios masivos
fase: 1
epica: E1.8 Actividad y protecciones
tamano: M
estado: hecha
depende_de: [HU-1.27, HU-1.36]
vistas: [V-10, V-07]
avisos: [A-16]
---

# HU-1.39 — Freno de seguridad ante cambios masivos

**Como** dueño de una carpeta compartida, **quiero** que la app me avise cuando se borran o modifican muchos archivos de golpe y me deje recuperar lo borrado, **para** protegerme de un virus o de un error.

## Cómo se comprueba en la app

- [ ] Borro 150 archivos desde el Explorador en un minuto: aparece el aviso del freno con el recuento y la lista.
- [ ] "Restaurar lo eliminado" recupera de la papelera los textos y documentos de menos de 50 MB, y lista los que no se pudieron recuperar (fotos y archivos grandes).
- [ ] "Entendido" da los cambios por buenos y quita el aviso.
- [ ] Añadir 500 archivos nuevos no dispara el freno.
- [ ] El número (100 por defecto, en 5 minutos) se cambia en Ajustes de la app y el cambio se aplica sin reiniciar.
- [ ] Con el número a 0, el freno queda desactivado y Ajustes lo indica.

## Referencias

- ARQ 6.7 · D-08, D-44 · SEC-14, DUD-35
- Pantallas (INTERFAZ.md): V-10, V-07
- Avisos (INTERFAZ.md, sección 6): A-16
- Depende de: HU-1.27, HU-1.36

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-25, set P (`D-91`): cuenta aparte lo del disco y lo que se borra en la app; límites lentos incluidos. La notificación de Windows, en el set R. Código: `core/src/freno.rs`, `core/src/cola/freno.rs`, `app/src/nucleo/freno.rs`.
