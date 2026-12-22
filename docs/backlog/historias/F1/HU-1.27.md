---
id: HU-1.27
titulo: Borrar desde el Explorador
fase: 1
epica: E1.5 Borrar y recuperar
tamano: S
estado: hecha
depende_de: [HU-1.26]
vistas: [V-04]
avisos: [A-15]
---

# HU-1.27 — Borrar desde el Explorador

**Como** dueño de una carpeta compartida, **quiero** saber qué pasa con lo que borro fuera de la app, **para** no llevarme sorpresas.

## Cómo se comprueba en la app

- [ ] Borro un texto de menos de 50 MB desde el Explorador: aparece en la Papelera de Atmosphere y se puede restaurar idéntico.
- [ ] Borro una foto desde el Explorador: aparece en la Papelera marcada como "contenido no conservado" y no se puede restaurar desde Atmosphere.
- [ ] En ese caso se indica que puede estar en la papelera de Windows.

## Referencias

- ARQ 6.5 · D-22 · DUD-05
- Pantallas (INTERFAZ.md): V-04
- Avisos (INTERFAZ.md, sección 6): A-15
- Depende de: HU-1.26

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-19, set K (`D-85`): lo borrado en el Explorador va a la papelera enseguida, en el grupo de cambios de disco, con «(fuera de Atmosphere)» en el registro. Un texto se restaura idéntico. Una foto queda «No: está en la Papelera de Windows», sin «Restaurar», con el aviso A-15 (notificación agrupada y aviso en la actividad). Si algo vuelve con su identificador (sacado de la papelera del sistema o movido de vuelta), sale de la papelera de Atmosphere con su historial.
  - Código: `core::reconciliar` (`Decision::Ausente`, `CambioDisco::Borrado`, `movido_de` también en la papelera) y `core::cola::papelera::borrado_fuera`.
  - Pruebas: `core/tests/papelera.rs` (`hu127_…`, lo que vuelve), `core/tests/reconciliar.rs` (`nuevos_ignorados_y_borrados`, `hu122_lo_que_no_estaba_aparece_en_otro_sitio`) y la batería `fase1_set_k` (pasos 13, 14 y 16).
