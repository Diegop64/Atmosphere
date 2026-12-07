# TT-0.08 — Prueba de concepto: TLS mutuo con identidad fijada y flujos multiplexados

**Estado:** hecha (2026-11-19): conexión TLS 1.3 con identidad fijada y varios flujos; todas las verificaciones pasan en Linux. Windows: tests rápidos y batería del set F correctos. Entre el PC (Windows) y un Mac M1 por Wi-Fi: verificaciones 1, 2 y 6 correctas (2026-11-19). **Sin medir por cable** (no había cable; el usuario da por buena la medida por Wi-Fi). **Hallazgo para D-42**: con la conexión llena, los mensajes de control tardan ~200 ms (ver al final).

## Qué se ha hecho

En `net/src/`:

| Pieza | Archivo | Qué hace |
|---|---|---|
| Identidad | `identidad.rs` | Rasgo `FirmanteIdentidad` (clave pública y firma P-256 `r ‖ s`, como el TPM del set E). ID del equipo = SHA-256 de la clave pública sin comprimir (65 bytes). Versión en memoria para pruebas |
| Certificados | `identidad.rs` | La identidad firma un certificado de conexión de **24 h** para una clave en memoria (SEC-10). Cadena `[conexión, identidad]`. Con el TPM son dos firmas al día, no una por saludo |
| TLS | `tls.rs` | Verificador propio, igual en los dos sentidos |
| Flujos | `canal.rs` | Yamux sobre la conexión TLS: un flujo de control y uno por transferencia |
| Medida | `velocidad.rs` | Transferencia con SHA-256 a los dos lados y eco para la latencia |

**Lo que comprueba el verificador (SEC-10):**

| Exigencia | Cómo |
|---|---|
| (a) Identidad fijada | El ID sale de la clave del certificado de identidad, no de lo que diga el otro. Fuera de la lista: rechazo en el saludo |
| (b) Firma del saludo | `verify_tls13_signature` de rustls con la clave del certificado de conexión; con `webpki`, que ese certificado lo firmó la identidad, está en fecha y sirve para ese uso |
| (c) Solo TLS 1.3 | rustls compilado **sin** TLS 1.2 |
| (d) Un algoritmo por versión | Cifrado AES-128-GCM-SHA256, grupo X25519, firma ECDSA P-256 SHA-256. Nada más se ofrece ni se acepta |
| Sin reanudación | Servidor sin almacén de sesiones ni tiques; cliente con la reanudación desactivada |
| Nada identificativo fuera | Sin SNI y sin ALPN |
| Saludo con límite | 5 s; una conexión muda se corta sin bloquear a las demás |

Dependencias nuevas: `rustls` 0.23 (con `ring`), `tokio-rustls`, `rcgen` 0.14, `yamux` 0.13.10, `curve25519-dalek` 5 (de TT-0.07). Se añade la licencia **ISC** a `deny.toml` (ring, rustls-webpki, untrusted). `cargo deny check` y `cargo audit --deny warnings` pasan. Entran 36 paquetes compilados; otros 15 (`x509-parser` y los suyos) aparecen en `Cargo.lock` por una peculiaridad de Cargo con las dependencias opcionales de `rcgen`, pero no se compilan.

## Cómo se ejecuta

**Tests rápidos** (`tests/conexion.rs`):

| Qué comprueba | Test |
|---|---|
| **Verificación 1**: se conectan y se envían un mensaje | `con_la_clave_correcta_se_conectan_y_se_envian_un_mensaje` |
| **Verificación 2**: otra clave, rechazada en el saludo y sin recibir datos (Cubre: SEC-10 a) | `un_equipo_con_otra_clave_es_rechazado_en_el_saludo_y_no_recibe_datos` y `un_servidor_con_otra_clave_es_rechazado_por_el_cliente` |
| **Verificación 3**: un flujo de 200 mensajes y dos archivos (6 y 5 MB, en disco) a la vez; llegan completos | `varios_flujos_a_la_vez_llegan_completos` |
| Certificado copiado de un par sin su clave, con identidad fijada y al emparejar (Cubre: SEC-10 b) | `el_certificado_copiado_de_un_par_sin_su_clave_se_rechaza` |
| Certificado propio con la identidad de otro: `BadSignature` (Cubre: SEC-10 a, b) | `un_certificado_no_firmado_por_la_identidad_fijada_se_rechaza` |
| Cadenas de 1 y 3 eslabones; caducado y futuro | 2 tests |
| TLS 1.3, AES-128-GCM, X25519, sin ALPN (Cubre: SEC-10 c, d; SEC-21) | `se_negocia_tls13_con_un_solo_cifrado_y_un_solo_grupo` |
| Cliente con otro cifrado u otro grupo: no conecta (Cubre: SEC-10 d) | `un_cliente_con_otro_cifrado_u_otro_grupo_no_conecta` |
| Cliente que guarda sesiones: la segunda conexión es completa (Cubre: SEC-10) | `no_hay_reanudacion_aunque_el_cliente_la_pida` |
| Quitar un par lo deja fuera de la siguiente conexión | `quitar_un_par_lo_deja_fuera_de_la_siguiente_conexion` |
| Saludo mudo cortado; no bloquea a otro | `un_saludo_que_no_llega_se_corta_y_no_bloquea_a_los_demas` |
| Valor exportado igual en las dos puntas y distinto en cada conexión | `cada_conexion_exporta_un_valor_distinto_e_igual_en_los_dos_lados` |
| Mensaje que anuncia 4 GB: rechazado sin reservarlos | `un_mensaje_que_anuncia_demasiados_bytes_se_rechaza_sin_reservarlos` |

**Batería** (`.\pruebas -Modo Completas -Fase 0 -Set f`, cifras en `target\tt007-tt008-set-f.md`): caudal y latencia con 1, 2 y 4 flujos; 1 GB leído del disco; coste de 300 saludos.

**Entre dos equipos** (programa `net\examples\canal.rs`): ver "Medida entre el PC y el Mac".

## Resultados (Linux, dentro del propio equipo, 2 núcleos, 2026-11-19)

| Prueba | Total MB/s | Cada flujo MB/s | Eco del control: mediana / p95 / máx (ms) |
|---|---|---|---|
| Solo mensajes de control | — | — | 0,10 / 0,17 / 0,19 |
| 1 × 1000 MB + control | 635 | 635 | 0,25 / 0,37 / 0,50 |
| 2 × 500 MB + control | 820 | 410, 411 | 0,65 / 1,07 / 1,30 |
| 4 × 250 MB + control | 858 | 217-257 | 0,96 / 2,09 / 2,56 |

- 1 GB **leído del disco**: 536 MB/s, SHA-256 igual al llegar.
- Saludo TLS completo: mediana 0,50 ms (300 saludos, ninguno reanudado).
- Aquí el límite es la CPU (cifrado y SHA-256 a los dos lados). Un enlace de 1 Gbit/s son ~118 MB/s útiles: el cifrado no será el cuello de botella.
- **D-42 ("revisar si las transferencias simultáneas se estorban"):** con cuatro transferencias llenando la conexión, un mensaje de control tarda como mucho 2,6 ms. Los flujos se reparten el caudal por igual. Falta confirmarlo por Wi-Fi.

## Medida entre el PC y el Mac (verificaciones 1, 2 y 6)

PC con Windows (cable al router) y Mac M1 (Wi-Fi), red doméstica, 2026-11-19. El programa del Mac se compiló en el PC con `cargo zigbuild --target aarch64-apple-darwin` (el Mac no tiene Xcode); funcionó a la primera.

| Sentido | Prueba | Velocidad | Llegó igual | Eco del control: mediana / p95 / máx |
|---|---|---|---|---|
| Mac → PC | 1 flujo × 1000 MB | 13,5 MB/s (108 Mbit/s) | Sí (SHA-256) | — |
| Mac → PC | 2 flujos × 500 MB | 14,6 MB/s (7,4 + 7,3) | Sí | **205 / 268 / 358 ms** |
| Mac → PC | Archivo de 200 MB del disco | 14,5 MB/s (116 Mbit/s) | Sí | 23 / 115 / 142 ms |
| PC → Mac | 2 flujos × 500 MB | 19,7 MB/s (9,9 + 10,0) | Sí | **196 / 254 / 324 ms** |

- **Saludo TLS** por Wi-Fi: 5-34 ms.
- **Verificación 1:** mensaje de ida y vuelta, bien.
- **Verificación 2:** un tercer proceso con otra clave (que sí conoce el ID del PC) es rechazado en el saludo (`ApplicationVerificationFailure` en el PC) y no recibe ningún dato. Con el mismo nombre de equipo pero otra clave, igual: lo que cuenta es la clave, no el nombre.
- **Por cable: sin medir** (no había cable entre los equipos). Dentro del propio equipo el cifrado da 535-860 MB/s, así que no limitará una red de 1 Gbit/s (~118 MB/s).
- El archivo de 1 GB se probó en la batería (desde disco, en el mismo equipo); entre equipos, 1000 MB generados en memoria y 200 MB desde disco (el Mac va justo de espacio).

## Hallazgo: los mensajes de control esperan detrás de las transferencias (D-42)

Con la conexión Wi-Fi llena por dos transferencias, un mensaje de control tarda ~200 ms en ir y volver (con una sola transferencia, 23 ms de mediana). A la vez, un `ping` entre los mismos equipos daba 3 ms (con algún pico de 68 ms). La red no tiene la cola: la tenemos nosotros. Yamux deja que cada flujo adelante datos hasta llenar su ventana; esos datos esperan en la conexión del equipo que envía, y el mensaje de control, que va por la misma conexión TCP, entra en la cola detrás de ellos. Con dos flujos hay el doble de datos por delante.

No se pierde nada ni falla nada, pero con archivos grandes en marcha la navegación remota y los avisos irían con ~0,2 s de retraso. **Cambia una suposición de D-42** ("revisar si las transferencias simultáneas se estorban"): sí se estorban, en la latencia del control. Opciones para la fase 2 (decisión de los autores):

1. Limitar lo que cada transferencia puede adelantar (ventanas de Yamux más pequeñas y, en la conexión, `TCP_NOTSENT_LOWAT` o un búfer de envío pequeño). Sencillo; puede bajar algo el caudal en redes rápidas.
2. Dar prioridad al flujo de control dentro de nuestro programa (enviar sus tramas antes que las de datos). Yamux no lo trae; habría que añadirlo o cambiar de multiplexor.
3. Una segunda conexión TLS solo para el control. Resuelve la cola en nuestro equipo; en la red siguen compartiendo el Wi-Fi.
4. QUIC (flujos independientes de verdad). Cambio grande; descartado en D-42 por otras razones.

**Decidido (2026-11-20, `D-61`): la 3, dos conexiones por pareja** (una para el control y otra para los datos). En la fase 2 se medirá otra vez con este mismo programa; objetivo, eco del control por debajo de ~50 ms con la red llena.

## Qué cambia en el diseño

- **`D-42` ajustado por `D-61` (decidido el 2026-11-20):** con una sola conexión, los mensajes de control esperaban ~200 ms detrás de las transferencias. El control va en su propia conexión TLS y los datos, multiplexados, en otra (ARQ 7.6). Se vuelve a medir en la fase 2 con este mismo programa; objetivo, eco del control por debajo de 50 ms con la red llena (HU-2.14).
- **`D-64` (set H):** la identidad fijada en el saludo TLS que se probó aquí la ve cualquiera que se conecte al puerto (RP-01). El certificado TLS pasa a ser efímero y la identidad se demuestra dentro del canal (`AUTH` + `IDENTIDAD`); el verificador de `net/src/tls.rs` se rehace en la fase 2 (HU-2.14). TLS 1.3, sin reanudación ni datos tempranos, y el reparto del caudal entre flujos no cambian.
- **Rendimiento:** el cifrado da 535-860 MB/s en un núcleo, así que no limita una red Gigabit; queda como dato en la tabla de límites (FASES-DESARROLLO.md). Por cable no se ha medido.

