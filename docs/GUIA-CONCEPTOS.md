# Atmosphere — Guía para entender el diseño

| | |
|---|---|
| **Para qué sirve** | Explicar con ejemplos las ideas del diseño que cuestan más de ver. No decide nada: lo que manda es [ARQUITECTURA.md](ARQUITECTURA.md). |
| **Corresponde a** | Arquitectura v0.11. En pantalla, un "espacio" se llama "carpeta compartida". |
| **Fecha** | 2026-11-14 (apartado 10 y cambios de D-58/D-59: 2026-11-17) |

Cada apartado termina con la sección de la arquitectura donde está la versión formal.

**Contenido**

1. La idea general en un ejemplo
2. Cómo se guardan las versiones (el apartado largo)
3. Cómo se enteran los demás equipos de un cambio
4. Qué es un cambio "pendiente"
5. Qué pasa cuando dos equipos tocan lo mismo
6. Por qué se empareja tecleando un código
7. Qué se puede perder y qué no
8. Qué es el freno de seguridad
9. Qué pasa al cerrar la ventana
10. En qué se parece y en qué no a Git

---

## 1. La idea general en un ejemplo

Tres ordenadores en casa: PC1, PC2 y PC3.

En PC1 hay una carpeta `F:\Proyectos` que se comparte con PC2 y PC3.

```
PC1  (anfitrión de "Proyectos")        PC2 y PC3  (miembros)
┌──────────────────────────────┐       ┌──────────────────────────────┐
│ F:\Proyectos\                │       │ Lista de lo que hay en        │
│   informe.md      ← archivos │       │ "Proyectos": nombres,         │
│   plano.psd         reales   │       │ tamaños, fechas.              │
│                              │       │                               │
│ Historial de versiones       │       │ Los archivos NO están aquí.   │
│ Registro de quién hizo qué   │       │ Se descargan al abrirlos.     │
└──────────────────────────────┘       └──────────────────────────────┘
```

Tres ideas que salen de aquí y que explican casi todo lo demás:

- **Los archivos están en un solo sitio.** PC2 y PC3 no tienen copia; tienen el índice. Por eso se ahorra espacio, y por eso con PC1 apagado no se puede abrir nada que no se hubiera descargado antes.
- **PC1 manda sobre su carpeta.** PC2 no cambia un archivo de PC1: le *pide* a PC1 que lo cambie. PC1 comprueba permisos, guarda la versión anterior y aplica el cambio. Un solo equipo decide, así que nunca hay dos "verdades" distintas.
- **Cada equipo puede ser las dos cosas a la vez.** PC2 puede ser miembro de `Proyectos` y, a la vez, anfitrión de una carpeta suya que comparte con PC1.

> Arquitectura: secciones 2, 3 y 5.

---

## 2. Cómo se guardan las versiones

### 2.1 El problema

Se quiere poder volver a cualquier versión anterior de un archivo. La forma obvia es guardar una copia entera cada vez que cambia. Con un archivo de 100 MB que se guarda veinte veces, eso son 2 GB para un archivo que apenas cambió.

Hay tres maneras de resolverlo.

### 2.2 Las tres opciones

Ejemplo: un archivo con cuatro partes, `A B C D`. Se edita la tercera parte, que pasa a ser `C'`. Después se edita la primera, que pasa a ser `A'`.

**Opción 1: copias completas**

```
v1:  A  B  C  D
v2:  A  B  C' D
v3:  A' B  C' D        Guardado: 12 partes
```

Simple y robusto, pero ocupa el tamaño del archivo por cada versión.

**Opción 2: parches encadenados**

```
v3:  A' B  C' D                    ← completa (la actual)
v2:  "respecto a v3, la parte 1 era A"
v1:  "respecto a v2, la parte 3 era C"        Guardado: 4 partes + 2 parches
```

Ocupa muy poco. El inconveniente es la cadena: para obtener v1 hay que partir de v3, aplicar el parche de v2 y luego el de v1. Con cien versiones, cien parches. Y si uno se daña, se pierden todas las versiones que hay detrás de él.

**Opción 3: bloques compartidos (la elegida)**

Cada parte se guarda una sola vez en un almacén, identificada por su hash. Una versión es solo una lista de qué bloques la forman.

```
Almacén de bloques:   A   B   C   D   C'   A'          ← 6 bloques

v1 = [ A,  B, C,  D ]
v2 = [ A,  B, C', D ]
v3 = [ A', B, C', D ]
```

Ocupa casi lo mismo que los parches (6 partes frente a 12), pero **cada versión se reconstruye por sí sola**: se leen sus bloques en orden y ya está. No hay cadena. Si un bloque se daña, solo afecta a las versiones que lo usan, y se detecta porque el hash no coincide.

Además, si dos archivos distintos comparten contenido, o hay una copia del mismo archivo en otra carpeta, también comparten bloques.

### 2.3 El detalle que lo hace funcionar: dónde se corta

Si los bloques se cortaran cada X bytes fijos, bastaría insertar una letra al principio del archivo para estropearlo todo: el contenido se desplaza una posición y **todos** los bloques cambian.

```
Cortes fijos cada 4 letras:

antes:    [HOLA][MUND][O QU][E TA][L   ]
se inserta "¡" al principio
después:  [¡HOL][AMUN][DO Q][UE T][AL  ]     ← ningún bloque coincide con los de antes
```

La solución es que **el propio contenido decida dónde se corta**. Se va recorriendo el archivo y se corta cuando los últimos bytes cumplen cierta condición (en la práctica, cuando una suma calculada sobre una ventana deslizante da un valor concreto). Como el corte depende de lo que hay escrito y no de la posición, los cortes "viajan" con el texto.

```
Cortes decididos por el contenido (por ejemplo, tras cada espacio):

antes:    [HOLA ][MUNDO ][QUE ][TAL]
se inserta "¡" al principio
después:  [¡HOLA ][MUNDO ][QUE ][TAL]        ← solo cambia el primer bloque
```

Esta técnica se llama *content-defined chunking*; el algoritmo concreto que se propone es FastCDC. Los bloques salen de tamaño variable, alrededor de un tamaño medio de 16 KB (fijado en la fase 0, TT-0.05) midiendo con archivos reales.

### 2.4 "Pero Git guarda las diferencias"

> La comparación completa con Git está en el apartado 10.

Es una idea extendida y solo es cierta a medias. Git hace dos cosas:

1. **Al confirmar un cambio, guarda el archivo entero**, comprimido, dentro de `.git`. No guarda un parche. Si se cambia una línea de un archivo de 1 MB, Git guarda otro archivo de 1 MB comprimido.
2. **Más tarde, al "empaquetar"** (lo hace solo de vez en cuando), busca archivos parecidos y sustituye algunos por diferencias respecto a otros. Ahí es donde ahorra espacio.

Y cuando Git muestra un diff, no lo lee de ningún sitio: lo calcula en ese momento comparando dos versiones completas.

Atmosphere hace lo mismo en lo que importa, por otro camino: ahorra espacio compartiendo bloques, y calcula el diff al momento cuando se pide.

Otra cosa en la que coinciden: **Git también tiene cada archivo dos veces.** Una en la carpeta de trabajo, legible, y otra comprimida dentro de `.git`. Esto lleva al punto siguiente.

### 2.5 Por qué hace falta una copia de la versión actual

Supongamos que el historial solo guardara las versiones *anteriores* y que la actual estuviera únicamente en la carpeta.

```
1. informe.md está en F:\Proyectos. Es la versión 5.
   En el historial están las versiones 1 a 4.

2. Se abre informe.md con el Bloc de notas, se borra la mitad y se guarda.
   El Bloc de notas sobrescribe el archivo. La versión 5 ya no existe en ningún sitio.

3. Atmosphere detecta el cambio un segundo después.
   Tiene la versión 6 delante. Quiere archivar la 5... y no hay de dónde sacarla.
```

Atmosphere no puede interceptar al Bloc de notas: se entera cuando el cambio ya está hecho. La única forma de conservar la versión 5 es **haberla guardado antes**, cuando se creó. Por eso el almacén contiene también los bloques de la versión actual.

**Esta copia se hace solo con los archivos de texto y código** (decisión D-58). Ahí cuesta poco: va comprimida y ocupa en torno a una quinta parte del original (medido en la fase 0).

Con los documentos (Word, Excel, PDF) no se hace, porque ya vienen comprimidos y la copia ocuparía lo mismo que el archivo: una carpeta de 50 GB pasaría a 100 GB, justo lo contrario de lo que busca Atmosphere. Para ellos se usa otro recurso, explicado en 2.7.

Si el cambio se hace desde la propia app (o lo envía otro equipo), este problema no existe: la app tiene el archivo anterior delante antes de sustituirlo.

### 2.6 El umbral de archivo grande

Para un documento de 1 GB, esa copia anticipada sí pesa. Por eso solo se hace por debajo de un tamaño (50 MB, fijado en la fase 0).

| | Por debajo del umbral | Por encima del umbral |
|---|---|---|
| Copia anticipada en el almacén | Sí | No |
| Versiones al cambiarlo **desde la app** o desde otro equipo | Sí | Sí |
| Versiones al cambiarlo **directamente en el Explorador** | Sí | No: lo anterior se pierde, queda solo el registro |

Es un intercambio consciente: los archivos grandes no ocupan el doble, a cambio de que solo están protegidos si se modifican a través de Atmosphere.

### 2.7 Dónde no ahorra: Office, PDF y todo lo que ya viene comprimido

Un `.docx` no es texto: es un archivo `.zip` con ficheros XML dentro. La compresión tiene una propiedad incómoda para esto: **cambiar un poco la entrada cambia casi toda la salida**.

```
Texto plano:      se cambia una palabra  →  cambian unos pocos bytes  →  cambia 1 bloque
Archivo .docx:    se cambia una palabra  →  el XML comprimido sale distinto casi entero
                                         →  cambian casi todos los bloques
```

Así que cada versión de un `.docx` ocupa cerca de su tamaño completo (medido en la fase 0: el 100 %). No es un defecto de este diseño: a Git le pasa exactamente lo mismo, y por eso se desaconseja meter documentos de Office en repositorios.

Lo mismo ocurre con `.xlsx`, `.pptx`, PDF comprimidos, `.zip`, fotos, vídeo y audio.

Cifras **orientativas** para hacerse una idea. Lo medido en la fase 0 (TT-0.05, TT-0.11): 19 versiones de un texto de 40 MB con cambios de pocas líneas ocupan 2,7 MB; un PSD o una base de datos con un cambio pequeño, un 0,1-0,5 % por versión; y una versión de Word o PowerPoint guardada otra vez por el mismo programa, solo un 2-9 %.

| Archivo | Tamaño | 20 versiones con copias completas | 20 versiones con bloques |
|---|---|---|---|
| Código o texto | 200 KB | 4 MB | Bastante menos de 1 MB |
| CSV grande | 100 MB | 2 GB | Poco más que una copia comprimida |
| Documento Word | 5 MB | 100 MB | Cerca de 50 MB: solo se guardan las 10 últimas |
| Foto | 8 MB | No se versiona | No se versiona |

En la práctica: los documentos de Office suelen ser pequeños, así que el coste es asumible. Si algún día se versionan muchos documentos grandes, existe una mejora (abrir el `.zip` y trocear lo de dentro) apuntada en la sección 15 de la arquitectura.

**Qué se hace entonces con los documentos (D-58 y D-59):**

- **No se copian por adelantado.** La carpeta compartida ocupa lo que ocupan sus archivos.
- **Si el cambio se hace desde Atmosphere o llega de otro equipo**, la versión anterior se guarda en ese momento: la app la tiene delante antes de sustituirla.
- **Si se edita con Word directamente en el equipo que guarda la carpeta**, se usa un *enlace duro*: un segundo nombre para el mismo archivo, dentro del historial, que no ocupa espacio.

```
Antes de editar:     informe.docx ──┐
                                    ├──► contenido A      (un solo archivo, dos nombres)
                     historial   ───┘

Word guarda escribiendo un archivo NUEVO y poniéndolo en el sitio del antiguo:

                     informe.docx ─────► contenido B      (lo nuevo)
                     historial   ──────► contenido A      (la versión anterior, conservada sin copiarla)
```

  Si un programa escribe encima del mismo archivo en lugar de crear uno nuevo, el enlace cambia con él y la versión anterior se pierde; Atmosphere lo detecta y lo deja anotado. Comprobado en la fase 0: Word y Excel crean un archivo nuevo (según Microsoft); PDF Gear y el Bloc de notas escriben encima.
- **Se guardan las 10 últimas versiones de cada documento** (el número se cambia en la configuración). Los textos conservan todas.

### 2.8 Resumen del apartado

- Una versión es una lista de bloques; los bloques se guardan una vez.
- Los cortes los decide el contenido, para que insertar algo no lo descoloque todo.
- La versión actual de los archivos de texto también está en el almacén, porque si no los cambios hechos en el Explorador no se podrían versionar. Los documentos no se duplican: usan un enlace que no ocupa espacio.
- Por encima de 50 MB no hay copia anticipada.
- En formatos ya comprimidos el ahorro es bajo; por eso de cada documento se guardan las 10 últimas versiones.
- Los diffs no se guardan: se calculan al pedirlos.

> Arquitectura: secciones 6.1, 6.1.1, 6.4 y 6.5. Decisiones D-21, D-22, D-24, D-58 y D-59.

---

## 3. Cómo se enteran los demás equipos de un cambio

PC1 lleva un **contador** por carpeta compartida. Cada cambio, del tipo que sea, lo sube en uno. Y cada archivo recuerda en qué número del contador cambió por última vez.

```
Contador de "Proyectos" en PC1: 40

  informe.md    cambió por última vez en el 38
  plano.psd     cambió por última vez en el 12
  notas.txt     cambió por última vez en el 40
```

PC2 recuerda hasta qué número está al día. Supongamos que es el 37 y que ha estado apagado.

```
PC2 → PC1:  "Voy por el 37."
PC1 → PC2:  "Desde entonces han cambiado informe.md (38) y notas.txt (40).
             Así están ahora."
PC2:         actualiza esas dos entradas y apunta "voy por el 40".
```

Lo importante es lo que **no** se envía: PC1 no manda la lista de todo lo que pasó. Si `informe.md` cambió diez veces mientras PC2 estaba apagado, PC2 recibe una sola entrada con el estado final. A eso se le llama sincronizar *estado* en vez de sincronizar *historia*, y es más robusto porque no hay pasos intermedios que se puedan perder o desordenar.

Ventajas que salen solas:

- **Si se corta la conexión a mitad**, PC2 se queda en el último número que apuntó y continúa desde ahí.
- **Si recibe algo dos veces**, no pasa nada: ya iba por ese número.
- **No hay que guardar una cola** de "cosas por enviar a PC2". Lo pendiente es simplemente la diferencia entre 40 y 37.

Esto solo mueve el **índice** (nombres, tamaños, versiones). El contenido de los archivos no viaja hasta que alguien lo abre.

**La "época".** Un caso raro: PC1 se estropea y se restaura con una copia de hace una semana, donde el contador iba por 30. PC2 dice "voy por el 40" y PC1 no tiene nada que darle... pero los cambios nuevos que PC1 haga a partir de ahora usarán los números 31, 32, 33, que PC2 cree que ya tiene. Para evitarlo, cada "vida" del contador lleva un identificador. Si no coincide, PC2 tira su índice y lo pide entero.

> Arquitectura: sección 7.2.

---

## 4. Qué es un cambio "pendiente"

Hay dos tipos y funcionan distinto.

**Pendiente de recibir** (de PC1 hacia los demás). Es lo del apartado anterior: PC2 va por el 37 y PC1 por el 40. No hay nada guardado en ninguna cola; es una resta.

**Pendiente de entregar** (de un miembro hacia PC1). Aquí sí hay algo guardado.

```
1. Desde PC2 se abre presupuesto.xlsx, que vive en PC1. Se descarga y se edita.
2. Al guardar, PC1 está apagado.
3. PC2 guarda en su "bandeja de salida":
      - qué archivo es
      - sobre qué versión se trabajó (la 7)
      - el contenido nuevo
      - la firma de PC2
4. Cuando PC1 se enciende, PC2 se lo envía.
5. PC1 lo aplica como versión 8 y contesta "hecho".
6. Solo entonces PC2 lo quita de la bandeja.
```

Dos detalles:

- **Hasta el paso 5, ese cambio solo existe en PC2.** Si el disco de PC2 falla antes, se pierde. La interfaz lo marca como "aún no entregado" para que se sepa.
- **Cada petición lleva un identificador único.** Si PC2 la envía, PC1 la aplica, pero la respuesta "hecho" se pierde por un corte, PC2 la volverá a enviar. PC1 reconoce el identificador y contesta "ya lo hice" sin aplicarla dos veces.

> Arquitectura: sección 7.3.

---

## 5. Qué pasa cuando dos equipos tocan lo mismo

Como todo pasa por PC1, detectar un conflicto es una sola pregunta: **¿la versión sobre la que trabajaste sigue siendo la actual?**

```
informe.md está en la versión 7.

PC2 la descarga y la edita sin conexión.
PC3 la descarga, la edita y la envía.      → PC1 crea la versión 8.
PC2 se conecta y envía su cambio:
     "Esto es un cambio sobre la versión 7."
PC1: "La actual es la 8. Conflicto."
```

PC1 no elige un ganador ni mezcla nada. Guarda las dos:

```
informe.md                                ← versión 8, la de PC3
informe (conflicto PC2 2026-11-14).md     ← lo que envió PC2
```

Y avisa a PC2. Para archivos de texto, el visor permite comparar las tres (la 7 original, la de PC3 y la de PC2) y juntarlas a mano.

Reglas para los casos mezclados:

- **Uno borra y otro modifica:** gana la modificación. Nunca se borra algo que cambió sin que quien borraba lo viera.
- **Renombrar o mover** no entra en conflicto con editar: son cosas distintas.

La regla de fondo es que **ningún conflicto destruye contenido**.

> Arquitectura: sección 7.4.

---

## 6. Por qué se empareja tecleando un código

Emparejar es el único momento en que dos equipos que no se conocen tienen que fiarse. El riesgo es que un tercero en la red se ponga en medio y se haga pasar por cada uno ante el otro.

**Forma habitual: comparar.** Los dos equipos muestran un número y se confirma que es el mismo. Tiene dos problemas: la gente pulsa "sí" sin mirar, y si el número es corto y el protocolo no está bien hecho, quien está en medio puede probar combinaciones hasta que coincida.

**Forma elegida: teclear.** PC1 muestra un código y se escribe a mano en PC2.

```
PC1 muestra:   4827 1953
En PC2 se teclea:   4827 1953
```

El código **nunca viaja por la red**. Los dos equipos lo usan como ingrediente de una operación matemática (un intercambio PAKE) que solo da el mismo resultado si los dos partieron del mismo código. Quien esté en medio no lo conoce, y solo tiene un intento de adivinarlo: si falla, el emparejamiento se cancela.

Una vez emparejados, cada equipo guarda la clave pública del otro y ya no hacen falta códigos nunca más. No hay contraseñas en ningún momento.

> Arquitectura: sección 9.2.

---

## 7. Qué se puede perder y qué no

Es la misma tabla que enseña la app en Ayuda › Qué se puede perder y qué no. La app solo muestra lo que ya ocurre en la fase actual; una prueba (`hu152_…`) comprueba que las dos dicen lo mismo.

| Situación | ¿Se pierde algo? | Fase |
|---|---|---|
| Cambias un texto o un documento de menos de 50 MB, desde cualquier programa | No. Lo anterior queda en el historial (de los documentos, las 10 últimas versiones). | 1 |
| Lo cambias varias veces con Atmosphere cerrada | **Sí.** Las versiones intermedias. Al abrirla se guarda cómo ha quedado. | 1 |
| Cambias o eliminas desde otro programa un archivo de más de 50 MB | **Sí.** Lo que había antes. Queda anotado en la actividad. | 1 |
| Cambias una foto o un vídeo desde otro programa | **Sí.** Lo que había antes. Queda anotado en la actividad. | 1 |
| Sustituyes una foto o un vídeo desde Atmosphere | No. Lo anterior va a la papelera. | 1 |
| Eliminas algo desde Atmosphere | No. Va a la papelera. | 1 |
| Eliminas un texto o un documento en el Explorador | No. Va también a la papelera de Atmosphere. | 1 |
| Eliminas una foto o un vídeo en el Explorador | **Sí.** Atmosphere no puede recuperarlo. Búscalo en la papelera de Windows. | 1 |
| Se estropea el disco donde está la carpeta | **Sí.** Los archivos y todo su historial. Solo lo evita una copia de seguridad en otro disco. | 1 |
| Un virus cifra los archivos de este equipo | **Sí.** También el historial. Solo lo evita una copia de seguridad en otro disco. | 1 |
| Cambias o eliminas algo desde otro de tus equipos | No. Lo anterior queda en el historial o en la papelera. | 4 |
| Dos equipos cambian lo mismo | No. Se guardan las dos versiones. | 4 |
| Se estropea el disco de otro equipo con cambios sin entregar | **Sí.** Esos cambios. | 4 |
| Un virus cifra los archivos de otro de tus equipos | No. Lo de este equipo tiene sus versiones anteriores, y el freno de seguridad lo detiene. | 4 |

La conclusión práctica: **Atmosphere protege de errores y de cambios no deseados, no de la rotura de un disco.** La copia de seguridad externa del equipo anfitrión no es opcional.

> Arquitectura: secciones 6.5, 6.6, 9.1 y hallazgo H-03.

---

## 8. Qué es el freno de seguridad

Un programa malicioso de tipo *ransomware* cifra todos los archivos que encuentra para pedir un rescate. Desde fuera, eso se ve como **muchísimos archivos modificados o borrados en muy poco tiempo**. Un error humano grave (borrar la carpeta equivocada) se ve igual.

El freno vigila eso: si en 5 minutos se borran o modifican más de **100** archivos de una carpeta compartida, Atmosphere avisa.

```
Uso normal:      guardas un documento, renombras tres fotos…        → no pasa nada
Algo raro:       150 archivos borrados en un minuto                 → salta el freno
```

Qué ofrece cuando salta:

- **En tu propio equipo:** te enseña qué ha cambiado y te deja **restaurar lo eliminado** de una vez.
- **Si los cambios vienen de otro equipo** (fase 4): además deja de aceptar más cambios de ese equipo hasta que lo revises, y permite **deshacerlos todos**, también las modificaciones.

Tres cosas que conviene saber:

- **Añadir archivos no cuenta.** Copiar 500 fotos nuevas no lo dispara.
- **El número se puede cambiar** en los ajustes de la app. Si alguna vez reorganizas mucho, lo subes; con 0 se desactiva.
- **Aunque no saltara, no se pierde nada:** las versiones anteriores de los textos y documentos siguen guardadas. El freno sirve para enterarse pronto y recuperar de una vez, no archivo por archivo.

> Arquitectura: sección 6.7. Decisiones D-08 y D-44.

---

## 9. Qué pasa al cerrar la ventana

Cerrar la ventana **no** cierra Atmosphere: se queda trabajando, con un icono junto al reloj. Hace falta por dos motivos.

```
Con Atmosphere en marcha:   guardas informe.md cinco veces     → cinco versiones
Con Atmosphere cerrada:     guardas informe.md cinco veces     → al abrirla, una sola versión (el último estado)
```

Y un equipo con Atmosphere cerrada no ofrece sus carpetas compartidas a los demás: los otros equipos lo ven como apagado.

De fábrica no se cierra nunca sola. Si prefieres que no se quede abierta sin motivo, se activa en Ajustes y estado › General:

| Tiempo sin nada que hacer | Qué ocurre |
|---|---|
| 5 minutos | Aviso: "se cerrará en 15 minutos", con **Seguir abierta** y **Cerrar ahora** |
| 20 minutos | Se cierra sola |

"Sin nada que hacer" quiere decir: ventana cerrada, ninguna transferencia, ningún archivo cambiando y ningún otro equipo conectado. Mientras otro equipo esté usando una carpeta de este, no se cierra.

Los dos tiempos se pueden cambiar. **"No cerrar nunca"** es lo recomendable, sobre todo en el equipo que guarda las carpetas que usan los demás.

> Arquitectura: sección 6.13. Decisiones D-48 y D-97.

---

## 10. En qué se parece y en qué no a Git

La diferencia de fondo: **Git es una herramienta para que programadores guarden cuándo quieren un proyecto entero; Atmosphere es una carpeta compartida en casa que guarda sola, archivo a archivo, sin que nadie tenga que pensar en ello.**

| | Git | Atmosphere |
|---|---|---|
| **Cuándo se crea una versión** | Cuando se hace commit; lo de en medio no queda | Sola, cada vez que se guarda un archivo (agrupando los guardados seguidos de 10 minutos, D-36) |
| **Qué es una versión** | Una foto de todo el proyecto a la vez | El historial de cada archivo por separado. Devolver una carpeta entera a una fecha está previsto para más adelante |
| **Cómo guarda** | El archivo entero comprimido; más tarde, al empaquetar, busca diferencias entre archivos parecidos | Bloques cortados por el contenido y compartidos entre versiones y archivos; cada versión se reconstruye sola (apartado 2) |
| **Copia de trabajo** | Todo duplicado: la carpeta más `.git` | Solo se duplican los textos (~20 % de su tamaño). Documentos y fotos, no (D-58) |
| **Archivos grandes, fotos, vídeo** | Los lleva mal: todo queda para siempre en cada copia del repositorio | Fotos y vídeo no se versionan; de cada documento, las 10 últimas versiones (D-59) |
| **Dónde están los archivos** | Cada clon tiene todo el proyecto y toda su historia | Un solo equipo guarda la carpeta y su historial; los demás exploran y descargan lo que necesitan |
| **Cambios desde otro equipo** | Commit en local, `push` y `pull`, fusiones | Propuestas que el equipo que guarda la carpeta aplica (apartados 4 y 5) |
| **Ramas** | Sí | No |
| **Red y seguridad** | No las trae: depende de GitHub, SSH… | Son parte de la app: emparejamiento con código, TLS, solo la red de casa (apartado 6) |
| **Para quién** | Programadores, con comandos | Cualquiera de la familia, con algo parecido al Explorador |

**En qué coinciden:** los dos comprimen y evitan guardar dos veces lo mismo (cada uno a su manera), calculan los diffs al momento en lugar de guardarlos, y guardan una copia de lo actual para poder recuperar lo anterior (apartado 2.5).

**Lo que Git hace mejor:** decidir tú qué momentos importan. Atmosphere no tiene commits a mano a propósito: un «Guardar versión» obligaría a copiar el documento al historial, es decir, a tenerlo dos veces (descartado en D-58).

> Arquitectura: secciones 6.1, 6.1.1 y 7. Decisiones D-21, D-24, D-36, D-58 y D-59.
