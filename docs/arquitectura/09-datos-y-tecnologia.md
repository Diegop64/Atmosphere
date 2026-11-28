# Atmosphere — Arquitectura · Modelo de datos (resumen) y tecnología

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · secciones 10 y 11. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

## 10. Modelo de datos

El esquema completo, con tipos, restricciones, índices y consultas de referencia, está en **[MODELO-DATOS.md](../MODELO-DATOS.md)**, que es el documento que manda sobre los datos. Resumen:

| Base | Dónde | Contiene |
|---|---|---|
| `space.sqlite` | En el volumen del espacio, una por espacio | Catálogo, historia de entradas, versiones, almacén de bloques, propuestas aplicadas, aprobaciones, log y puntos de control |
| `device.sqlite` | En la carpeta de datos del equipo, una por equipo | Identidad, pares y permisos firmados, bandeja de salida, enviados, transferencias, log del dispositivo |
| `replicas/<espacio>.sqlite` | En la carpeta de datos del miembro, una por espacio remoto | Entradas activas del espacio remoto y su testigo |

Ajustes de SQLite (ESC-20): modo WAL; escritura totalmente confirmada (`synchronous=FULL`) al aplicar propuestas de miembros e intenciones, y normal para lotes de cambios detectados en disco; ninguna lectura de más de 5 segundos; vigilancia del tamaño del WAL.

---

## 11. Tecnología

El requisito de Windows, macOS e iPhone con un solo núcleo condiciona la elección.

| Pieza | Propuesta | Qué aporta |
|---|---|---|
| Núcleo | **Rust** | Seguridad de memoria en un programa que acepta conexiones de red; un mismo núcleo compilado para Windows, macOS e iOS; sin entorno de ejecución que instalar. |
| Interfaz | **Tauri 2** con interfaz web | Una interfaz para escritorio y móvil; instaladores pequeños. |
| Base de datos | **SQLite** en modo WAL | Sin servidor, transaccional, un archivo por espacio. |
| Transporte | TLS 1.3 mutuo (`rustls`) sobre TCP, con multiplexación (`yamux`) (`D-42`) | Cifrado y autenticación con claves fijadas; varios flujos por conexión. |
| Mensajes | CBOR (determinista para lo firmado) | Formato compacto, estándar, con bytes reproducibles para firmar. |
| Hash | **BLAKE3** | Muy rápido en archivos grandes y verificable por bloques. |
| Almacén de versiones | Troceado **FastCDC** y compresión **zstd** | Guardar solo lo que cambia entre versiones, sin cadenas de parches. |
| Vigilancia de carpetas | `notify` | Avisos de cambios en Windows y macOS. |
| Descubrimiento | mDNS (`mdns-sd`) | Encontrar equipos en la LAN sin configuración. |
| Diferencias | `similar` en el núcleo; visor lado a lado en la interfaz | Diff de texto línea a línea. |
| Tipo de archivo | `infer` | Detección por contenido, no por extensión. |

**Alternativa:** Go con Wails. Curva de aprendizaje más suave y Syncthing como referencia en el mismo lenguaje, pero el camino a iOS es peor (interfaz aparte en Swift).

El lenguaje está decidido: Rust con Tauri 2 (`D-10`). Go con Wails queda como alternativa solo si la fase 0 descubre un bloqueo. Las versiones concretas de cada librería y su soporte real en cada plataforma se verifican en la fase 0, antes de comprometerse.

**Estructura del código (independiente del lenguaje):**

```
core/        motor del anfitrión: cola de operaciones, catálogo, almacén, reconciliador
sync/        sincronización de estado, bandeja de salida, transferencias
net/         identidad, emparejamiento, transporte, descubrimiento
platform/    lo específico de cada sistema: almacén de claves, vigilancia, rutas
app/         interfaz
daemon/      ejecución sin interfaz (para el nodo 24/7)
```

El núcleo no depende de la interfaz ni de la red: se puede probar entero con dispositivos simulados en memoria.
