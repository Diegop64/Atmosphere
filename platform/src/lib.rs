//! Lo específico de cada sistema operativo: almacén de claves, vigilancia de carpetas,
//! operaciones de disco, antivirus del sistema y rutas.
//!
//! Por ahora contiene las pruebas de concepto de la fase 0:
//!
//! - [`claves`]: claves P-256 en el TPM y en el almacén del sistema, clave en memoria y clave
//!   de administración con Windows Hello (TT-0.06, set E).
//! - [`defender`]: análisis con Microsoft Defender (TT-0.09, set B).
//! - [`sustitucion`]: sustituir un archivo de forma atómica (TT-0.03, set C).
//! - [`vigilancia`]: vigilar una carpeta bajo avalancha y reescanear (TT-0.04, set C).
//! - [`usn`]: leer el diario USN de NTFS para saber qué cambió con la app cerrada
//!   (TT-0.04, set C).
//!
//! Desde la fase 1:
//!
//! - [`claves::identidad`]: la clave de identidad del equipo detrás del rasgo común del
//!   núcleo (set A).
//! - [`volumen`]: cifrado de disco (BitLocker, sin administrador) y espacio libre (set A).
//! - [`sistema`]: rutas de programas y carpetas del sistema preguntadas a Windows, nunca por
//!   el `PATH` ni por variables de entorno (set A2, HU-1.54).
//! - [`abrir`]: abrir un archivo con su programa y enseñarlo en el explorador de archivos del
//!   sistema (set Q, HU-1.53).
//! - [`discos`]: reconocer un disco y una carpeta aunque cambien de sitio, y enterarse de que
//!   se quiere expulsar (set P, HU-1.41).
//! - [`instancia`]: una sola Atmosphere a la vez (set S, HU-1.48).
//! - [`arranque`]: abrir la app al iniciar sesión (set S, HU-1.48).
//!
//! Las llamadas directas a Windows usan `windows-sys` y van en módulos aparte con `unsafe`
//! permitido solo allí (D-56).

pub mod abrir;
pub mod arranque;
pub mod carpetas;
pub mod claves;
pub mod defender;
pub mod discos;
pub mod enlace;
pub mod instancia;
pub mod notificaciones;
pub mod organizar;
pub mod papelera;
pub mod sistema;
pub mod sustitucion;
pub mod usn;
pub mod vigilancia;
pub mod volumen;
