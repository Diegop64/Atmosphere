# Atmosphere — Arquitectura · Topologías: P2P, nodo 24/7 e iPhone

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · secciones 5. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

## 5. Topologías: P2P y nodo 24/7

El usuario elige el modo al configurar la red. **No son dos aplicaciones ni dos protocolos**: es la misma aplicación con roles distintos por espacio.

| Rol (por espacio) | Qué hace | Disponible |
|---|---|---|
| **Anfitrión** | Guarda el contenido y es la autoridad | Fase 1 |
| **Miembro** | Explora, descarga y propone cambios | Fases 3-4 |
| **Espejo** | Guarda una copia completa de un espacio ajeno; sirve lecturas cuando el anfitrión está apagado | Pendiente |
| **Buzón** | Guarda propuestas pendientes para entregarlas al anfitrión cuando vuelva | Pendiente |

### Modo P2P (el que se desarrolla primero)

Solo existen anfitriones y miembros. Un espacio está disponible mientras su anfitrión esté encendido.

```
   PC1 (anfitrión de A y B)          PC2 (miembro de A y B)
        │  espacio A ──────────────────►│
        │  espacio B ──────────────────►│
        │              └───────────────►PC3 (miembro de B)
```

### Modo con nodo 24/7 — PENDIENTE

Un equipo siempre encendido (mini PC, NAS, Raspberry) ejecuta la misma aplicación sin interfaz. Hay tres formas de usarlo, de menor a mayor complejidad:

1. **Nodo como anfitrión.** Los espacios viven en el nodo y todos los PCs son miembros. No requiere nada nuevo en el protocolo: es un anfitrión que no se apaga. Para pasar un espacio de un PC al nodo hace falta el **traspaso de anfitrión** (sección 5.1).
2. **Nodo como espejo.** El anfitrión sigue siendo el PC, y el nodo mantiene una copia completa. Da lecturas con el anfitrión apagado y, de paso, redundancia.
3. **Nodo como buzón.** Guarda las propuestas de los miembros hasta que el anfitrión vuelve.

**Qué se hace ya para que encaje después:**

- Los roles son un campo por espacio y dispositivo, no una suposición del código.
- El protocolo anuncia qué roles soporta cada extremo (negociación de capacidades).
- El catálogo lleva `epoch`, que es lo que permite traspasar un espacio o restaurarlo sin corromper las réplicas.
- Las propuestas van firmadas por su autor, así que un buzón o un espejo puede transportarlas sin poder falsificarlas.
- La base de datos de cada espacio es un archivo independiente, de modo que mover un espacio de equipo es mover una carpeta, un almacén y un archivo.

**El nodo ve los archivos en claro (`D-17`).** Un nodo anfitrión o espejo funciona como un equipo más: guarda el árbol legible. Sus riesgos y las medidas que los acompañan están en 5.2.

### 5.1 Traspaso de anfitrión — PENDIENTE

Mover un espacio de un anfitrión a otro: copiar contenido, almacén y catálogo, verificar por hash, generar una época nueva, y anunciar a los miembros el nuevo anfitrión con un mensaje firmado por el antiguo. Los miembros con la época antigua hacen una resincronización completa.

### 5.2 Riesgos de seguridad del nodo 24/7 — a resolver antes de la fase 6

Un nodo que ve los archivos en claro cambia el perfil de riesgo de la red. Estas son las vulnerabilidades que introduce y cómo se tratan.

| Riesgo | Por qué aparece | Medida |
|---|---|---|
| **Concentración** | El nodo reúne los espacios de varios equipos. Comprometerlo expone todo lo que aloja o refleja, no un solo PC. | Se elige **por espacio** si va al nodo. Los espacios sensibles pueden quedarse fuera. El nodo no recibe ni el nombre de los espacios que no tiene asignados. |
| **Exposición permanente** | Está siempre encendido y escuchando; un PC solo lo está mientras se usa. | Un único puerto abierto, solo hacia la LAN, que no responde nada a dispositivos no emparejados (INV-06). Equipo dedicado, sin otros servicios. |
| **Desatendido** | Nadie lo mira: una intrusión o un fallo puede pasar semanas sin verse, y las actualizaciones se retrasan. | El nodo informa de su estado a los demás equipos, que avisan si deja de verse, si su versión está anticuada o si su log no cuadra. Actualizaciones de seguridad automáticas del sistema. |
| **Robo físico** | Es pequeño y está en un sitio fijo. | Cifrado de disco obligatorio. Ver el dilema del arranque más abajo. |
| **Administración remota** | Sin pantalla, se gestiona desde otro equipo: es un canal nuevo que atacar. | Solo desde dispositivos emparejados con un permiso de administración aparte, por el mismo canal cifrado. Las acciones destructivas (purgar, revocar, traspasar) requieren confirmación en el equipo que administra y quedan en el log. |
| **Anfitrión deshonesto** | Si el nodo es anfitrión, es la autoridad: comprometido, puede alterar o borrar archivos y reescribir su propio log. | No puede falsificar cambios de otros equipos, porque van firmados por su autor. Para el resto: cada miembro guarda el último `seq` y hash de log que vio (**testigo**) y detecta si el nodo reescribe el pasado. |
| **Ransomware en el nodo** | Cifra de una vez árbol e historial de todo lo que aloja. | Copia de seguridad externa y desconectada, obligatoria para usar el modo nodo. Es el único remedio real. |
| **Hardware y sistema débiles** | Suelen ser NAS o mini PCs con software de fábrica y servicios expuestos. | Requisitos mínimos documentados: sistema mantenido, usuario propio sin privilegios de administrador, cortafuegos, nada más instalado. |

**El dilema del arranque.** Un disco cifrado necesita una clave para arrancar:

- **Desbloqueo automático** (TPM): el nodo vuelve solo tras un corte de luz, pero quien se lleve el equipo entero se lleva también la forma de abrirlo.
- **Desbloqueo manual** (frase al arrancar, o enviada desde otro equipo emparejado): resiste el robo, pero tras un corte de luz el nodo no vuelve hasta que alguien lo desbloquea.

Propuesta para casa: desbloqueo desde otro equipo emparejado. Se decide en la fase 6.

**Lo que el diseño actual ya aporta:** propuestas firmadas por su autor, logs encadenados, permisos por espacio y época para detectar un catálogo que retrocede. **Lo que hay que añadir en la fase 6:** el testigo en los miembros, el informe de estado del nodo, el permiso de administración y la asignación de espacios al nodo.

**Rol de buzón.** No necesita ver nada: el contenido de las propuestas que transporta se puede cifrar para la clave del anfitrión de destino. Un buzón es ciego sin coste.

**Nodo ciego para anfitrión o espejo** (cifrado de extremo a extremo por espacio) queda como posible mejora (sección 15).

### 5.3 Requisitos adicionales del modo nodo — a validar antes de la fase 6

Recogen lo que las revisiones añadieron a 5.1 y 5.2 (SEC-26, SEC-27, SEC-28, ESC-22).

**Traspaso de anfitrión.**
- Registro de traspaso `{espacio, época anterior, época nueva, generación, anfitrión antiguo, anfitrión nuevo, punto de control final}` firmado por el antiguo y aceptado con firma del nuevo.
- Un miembro solo lo sigue si ya está emparejado con el nuevo anfitrión **y** el usuario lo confirma con desbloqueo local. Nunca es automático.
- La generación solo crece. El anfitrión antiguo marca el espacio como traspasado y se niega a servirlo; si un miembro lo ve servir después, es una alarma.

**Espejo.** Solo puede servir un catálogo cuyo hash figure en un punto de control firmado por el anfitrión (7.2). El miembro lo verifica y comprueba que no retrocede. La interfaz indica "visto por última vez en el anfitrión: fecha". Un espejo necesita replicar **historia** (versiones, manifiestos, bloques, log), no solo estado; por eso esas tablas son de solo añadir desde la fase 1.

**Buzón.** Es ciego al contenido, pero ve metadatos de tráfico (quién envía a quién y cuánto). Usa una clave de cifrado del anfitrión distinta de la de firma, con un esquema estándar de sobre de clave pública; la firma del autor va dentro del sobre, y solo el acuse firmado del anfitrión saca la propuesta de la bandeja (INV-10).

**Nodo.**
- El código de emparejamiento del nodo se muestra solo en su consola o pantalla local, nunca por red.
- Desbloqueo del disco: sellado en el TPM y, además, respuesta de un equipo emparejado de la casa. Quien se lleve la caja pierde el segundo factor.
- Las acciones destructivas exigen confirmación en un segundo dispositivo o presencia física.
- En un nodo anfitrión no hay cambios de origen `disco` ni `interfaz`: toda versión legítima viene firmada por un miembro, y cualquier otra es una alarma.
- Hardware mínimo propuesto: 4 núcleos ARM64, 4 GB de RAM, datos en SSD o HDD por USB 3 (nunca tarjeta SD). Objetivos de rendimiento: la mitad que en escritorio.

### 5.4 iPhone — fase 7

- El iPhone es solo miembro (`H-24`).
- **Catálogo perezoso** (ESC-21): con espacios grandes no guarda la réplica completa; pide los hijos de la carpeta que se visita y mantiene al día solo las visitadas y las fijadas. Requiere un campo `children_seq` por carpeta, que se incluye en el esquema desde la fase 1, y una capacidad reservada en la negociación desde la fase 2. Réplica completa hasta 100 000 entradas; por encima, perezosa.
- Las fotos pendientes de enviar se referencian en la fototeca en lugar de copiarse, verificando el hash al enviar.
- A comprobar en la prueba de concepto de la fase 0 (SEC-36): clave en el Secure Enclave utilizable desde la app y su extensión, exclusión de todo el contenedor de datos de la copia en iCloud, y comportamiento con el permiso de red local denegado.
