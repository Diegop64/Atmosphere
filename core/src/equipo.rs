//! Este equipo: carpeta de datos, `device.sqlite`, identidad, asistente del primer arranque y
//! ajustes de la ventana (HU-1.01, HU-1.02, HU-1.03; INTERFAZ V-11 y V-13; ARQ 9.2 y 9.6).
//!
//! La clave privada de identidad **no pasa por aquí**: vive en el chip o en el almacén del
//! sistema (`atmosphere-platform`). Este módulo guarda solo lo público: el ID, la clave
//! pública, dónde está la privada, el nombre y el modo. La clave de administración se crea
//! al emparejar por primera vez (`D-71`): hasta entonces `admin_public_key` es `NULL`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::{self, DbError, DbKind};
use crate::identidad::{self, FirmanteIdentidad, TAM_PUBLICA};

/// Variable de entorno que cambia el nombre de la clave de identidad, con las mismas
/// condiciones que [`VARIABLE_CARPETA`]: la batería del set S abre la app de verdad con una
/// identidad de prueba.
pub const VARIABLE_CLAVE: &str = "ATMOSPHERE_CLAVE";
/// Nombre de la base de este equipo dentro de la carpeta de datos.
pub const ARCHIVO_DEVICE: &str = "device.sqlite";
/// Variable de entorno que cambia la carpeta de datos. Solo en depuración y pruebas
/// ([`ACEPTA_VARIABLE_CARPETA`]).
pub const VARIABLE_CARPETA: &str = "ATMOSPHERE_DATOS";
/// Longitud máxima del nombre del equipo, en caracteres.
pub const MAX_NOMBRE: usize = 64;

const AJUSTE_PASO: &str = "asistente_paso";
const AJUSTE_VENTANA: &str = "ventana";
/// El número del freno (`D-44`) y desde cuándo está activado (ms).
const AJUSTE_FRENO: &str = "brake_count";
const AJUSTE_FRENO_DESDE: &str = "brake_since";
/// Seguir en segundo plano al cerrar la ventana (`D-48`) y si ya se ha explicado (A-20).
const AJUSTE_SEGUIR: &str = "run_in_background";
const AJUSTE_SEGUIR_DICHO: &str = "run_in_background_told";
const AJUSTE_INACTIVA: &str = "idle_close";
const AJUSTE_INACTIVA_AVISAR: &str = "idle_warn_min";
const AJUSTE_INACTIVA_CERRAR: &str = "idle_close_min";
const AJUSTE_INACTIVA_CERRADA: &str = "idle_closed_at";

/// Lo más que se puede esperar para cerrarse sola: un día.
pub const MAX_MINUTOS_INACTIVA: u32 = 24 * 60;

/// El cierre por inactividad (HU-1.49, `D-48`, `D-97`). De fábrica, apagado, con 5 y 20
/// minutos ya puestos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TiemposInactividad {
    /// `false`: no cerrar nunca.
    pub activo: bool,
    /// Minutos inactiva para avisar.
    pub avisar: u32,
    /// Minutos inactiva para cerrarse.
    pub cerrar: u32,
}

impl Default for TiemposInactividad {
    fn default() -> Self {
        Self {
            activo: false,
            avisar: 5,
            cerrar: 20,
        }
    }
}

impl TiemposInactividad {
    /// Si los minutos tienen sentido: el aviso, antes que el cierre.
    pub fn validos(&self) -> bool {
        self.avisar >= 1 && self.avisar < self.cerrar && self.cerrar <= MAX_MINUTOS_INACTIVA
    }
}

/// Errores de este módulo.
#[derive(Debug, thiserror::Error)]
pub enum ErrorEquipo {
    /// No se puede abrir o migrar `device.sqlite`.
    #[error(transparent)]
    Db(#[from] DbError),
    /// Error de SQLite al leer o escribir.
    #[error("error de SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Error al crear la carpeta de datos.
    #[error("no se puede preparar la carpeta de datos: {0}")]
    Io(#[from] std::io::Error),
    /// No se sabe dónde guardar los datos (falta `LOCALAPPDATA` o `HOME`).
    #[error("no se sabe dónde guardar los datos de Atmosphere: falta la variable {0}")]
    SinCarpetaDeDatos(&'static str),
    /// El nombre del equipo no vale.
    #[error("{0}")]
    NombreNoValido(String),
    /// El modo pedido aún no existe (el nodo llega en la fase 6).
    #[error("ese modo todavía no está disponible")]
    ModoNoDisponible,
    /// Ya hay otra identidad guardada para este equipo.
    #[error("este equipo ya tiene otra identidad (huella {0}); no se sustituye")]
    IdentidadDistinta(String),
    /// La clave del chip no es la que dice `device.sqlite`.
    #[error(
        "la clave de identidad del chip no coincide con la guardada (huella guardada {guardada}, \
         en el chip {chip})"
    )]
    ClaveNoCoincide {
        /// Huella que hay en `device.sqlite`.
        guardada: String,
        /// Huella de la clave que hay en el chip o el almacén.
        chip: String,
    },
    /// La clave firmó algo que no se verifica con su propia clave pública.
    #[error("la clave de identidad no firma correctamente: {0}")]
    FirmaNoValida(String),
    /// El registro de una carpeta no es el que este equipo firmó (set I).
    #[error("{0}")]
    RegistroDistinto(String),
}

/// Dónde vive la clave privada de identidad (columna `identity.key_storage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlmacenIdentidad {
    /// Chip de seguridad: TPM 2.0 o Secure Enclave.
    Hardware,
    /// Almacén seguro del sistema, sin chip (plan B de ARQ 9.2; solo Windows, `D-72`).
    Sistema,
}

impl AlmacenIdentidad {
    fn columna(self) -> &'static str {
        match self {
            AlmacenIdentidad::Hardware => "hardware",
            AlmacenIdentidad::Sistema => "sistema",
        }
    }

    fn de_columna(s: &str) -> Self {
        if s == "hardware" {
            AlmacenIdentidad::Hardware
        } else {
            AlmacenIdentidad::Sistema
        }
    }

    /// Texto para la interfaz (V-11-E03, V-13-E08).
    pub fn describir(self) -> &'static str {
        match self {
            AlmacenIdentidad::Hardware => "Protegida por el chip de seguridad del equipo",
            AlmacenIdentidad::Sistema => {
                "Guardada en el almacén seguro del sistema (este equipo no tiene chip de \
                 seguridad compatible)"
            }
        }
    }
}

/// Modo de funcionamiento (V-11-E04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    /// «Entre mis equipos»: cada carpeta vive en el equipo donde se crea.
    EntreMisEquipos,
    /// «Con un equipo siempre encendido» (fase 6, todavía no disponible).
    ConNodo,
}

impl Modo {
    fn columna(self) -> &'static str {
        match self {
            Modo::EntreMisEquipos => "p2p",
            Modo::ConNodo => "nodo",
        }
    }

    fn de_columna(s: &str) -> Self {
        if s == "nodo" {
            Modo::ConNodo
        } else {
            Modo::EntreMisEquipos
        }
    }

    /// Texto para la interfaz.
    pub fn describir(self) -> &'static str {
        match self {
            Modo::EntreMisEquipos => "Entre mis equipos",
            Modo::ConNodo => "Con un equipo siempre encendido",
        }
    }
}

/// Paso del asistente del primer arranque (V-11). Se guarda al avanzar: si se cierra la app
/// a mitad, al volver continúa en el mismo paso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Paso {
    /// V-11.a
    Bienvenida,
    /// V-11.b: nombre y creación de la identidad.
    EsteEquipo,
    /// V-11.c
    Modo,
    /// V-11.d
    Comprobaciones,
    /// V-11.f
    Listo,
    /// El asistente ya terminó: se abre la ventana principal.
    Terminado,
}

impl Paso {
    /// Nombre corto, el que se guarda y el que usa la interfaz.
    pub fn nombre(self) -> &'static str {
        match self {
            Paso::Bienvenida => "bienvenida",
            Paso::EsteEquipo => "este_equipo",
            Paso::Modo => "modo",
            Paso::Comprobaciones => "comprobaciones",
            Paso::Listo => "listo",
            Paso::Terminado => "terminado",
        }
    }

    /// El paso de un nombre; `None` si no existe.
    pub fn de_nombre(s: &str) -> Option<Self> {
        Some(match s {
            "bienvenida" => Paso::Bienvenida,
            "este_equipo" => Paso::EsteEquipo,
            "modo" => Paso::Modo,
            "comprobaciones" => Paso::Comprobaciones,
            "listo" => Paso::Listo,
            "terminado" => Paso::Terminado,
            _ => return None,
        })
    }
}

/// La identidad guardada de este equipo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identidad {
    /// SHA-256 de la clave pública.
    pub device_id: [u8; 32],
    /// Clave pública sin comprimir.
    pub publica: [u8; TAM_PUBLICA],
    /// Dónde vive la privada.
    pub almacen: AlmacenIdentidad,
    /// Nombre que este equipo propone a los demás.
    pub nombre: String,
    /// Modo de funcionamiento.
    pub modo: Modo,
    /// Si ya existe la clave de administración (se crea al emparejar, `D-71`).
    pub tiene_clave_admin: bool,
    /// Segundos desde 1970.
    pub creada: i64,
}

impl Identidad {
    /// Huella corta (`ABCD-EF01-2345-6789`).
    pub fn huella(&self) -> String {
        identidad::huella_corta(&self.device_id)
    }
}

/// Tamaño de la ventana principal guardado entre sesiones (HU-1.01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ventana {
    /// Ancho en píxeles lógicos.
    pub ancho: u32,
    /// Alto en píxeles lógicos.
    pub alto: u32,
    /// Si estaba maximizada.
    pub maximizada: bool,
}

impl Ventana {
    /// Tamaño mínimo que se acepta al restaurar (por debajo, se ignora lo guardado).
    pub const MINIMO: (u32, u32) = (640, 400);
    /// Tamaño máximo razonable (un valor mayor es un dato roto).
    pub const MAXIMO: u32 = 16_384;

    fn valida(&self) -> bool {
        (Self::MINIMO.0..=Self::MAXIMO).contains(&self.ancho)
            && (Self::MINIMO.1..=Self::MAXIMO).contains(&self.alto)
    }
}

/// Si este ejecutable hace caso de `ATMOSPHERE_DATOS`: solo las compilaciones de depuración y
/// de pruebas (HU-1.54). El de producción (`--release`) usa siempre la carpeta del sistema.
pub const ACEPTA_VARIABLE_CARPETA: bool = cfg!(debug_assertions);

/// Carpeta de datos de la app (ARQ 6.1), leyendo el entorno del proceso. Ver
/// [`carpeta_de_datos_con`].
pub fn carpeta_de_datos(base_del_sistema: Option<&Path>) -> Result<PathBuf, ErrorEquipo> {
    carpeta_de_datos_con(base_del_sistema, |v| std::env::var_os(v))
}

/// Carpeta de datos de la app (ARQ 6.1): `<base>\Atmosphere`, donde `base` es la carpeta
/// local de aplicaciones que da el sistema (en Windows, `atmosphere_platform::sistema`, por la
/// API y no por `%LOCALAPPDATA%`). Sin ella, se recurre al entorno: `%LOCALAPPDATA%` en
/// Windows, `~/Library/Application Support` en macOS, `~/.local/share` en los demás.
///
/// `ATMOSPHERE_DATOS` la sustituye **solo en depuración y pruebas**
/// ([`ACEPTA_VARIABLE_CARPETA`], HU-1.54). `entorno` lee las variables; se pasa para poder
/// probarlo sin tocar el entorno del proceso.
pub fn carpeta_de_datos_con(
    base_del_sistema: Option<&Path>,
    entorno: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Result<PathBuf, ErrorEquipo> {
    let leer = |v: &str| entorno(v).filter(|p| !p.is_empty());
    if ACEPTA_VARIABLE_CARPETA {
        if let Some(p) = leer(VARIABLE_CARPETA) {
            return Ok(PathBuf::from(p));
        }
    }
    if let Some(base) = base_del_sistema {
        return Ok(base.join("Atmosphere"));
    }
    if cfg!(windows) {
        let base = leer("LOCALAPPDATA").ok_or(ErrorEquipo::SinCarpetaDeDatos("LOCALAPPDATA"))?;
        return Ok(PathBuf::from(base).join("Atmosphere"));
    }
    let home = PathBuf::from(leer("HOME").ok_or(ErrorEquipo::SinCarpetaDeDatos("HOME"))?);
    if cfg!(target_os = "macos") {
        Ok(home.join("Library/Application Support/Atmosphere"))
    } else {
        Ok(home.join(".local/share/Atmosphere"))
    }
}

/// Crea la carpeta de datos si no existe. En macOS y Linux la deja con permisos `0700` (solo
/// el usuario, ARQ 9.6); en Windows, `%LOCALAPPDATA%` ya es solo del usuario (y del sistema y
/// los administradores) y la carpeta hereda esos permisos.
pub fn preparar_carpeta(carpeta: &Path) -> Result<(), ErrorEquipo> {
    std::fs::create_dir_all(carpeta)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(carpeta, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Nombre que propone el asistente: el del equipo en el sistema (V-11-E02).
pub fn nombre_propuesto() -> String {
    let crudo = ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| "Mi equipo".to_string());
    validar_nombre(&crudo).unwrap_or_else(|_| "Mi equipo".to_string())
}

/// Comprueba un nombre de equipo y lo devuelve sin espacios a los lados.
///
/// Vale cualquier texto de 1 a 64 caracteres sin caracteres de control. No se interpreta
/// nunca como HTML (ARQ 9.8): la interfaz lo muestra como texto.
pub fn validar_nombre(nombre: &str) -> Result<String, ErrorEquipo> {
    let n = nombre.trim();
    if n.is_empty() {
        return Err(ErrorEquipo::NombreNoValido(
            "Escribe un nombre para el equipo.".into(),
        ));
    }
    if n.chars().count() > MAX_NOMBRE {
        return Err(ErrorEquipo::NombreNoValido(format!(
            "El nombre puede tener como mucho {MAX_NOMBRE} caracteres."
        )));
    }
    if n.chars().any(char::is_control) {
        return Err(ErrorEquipo::NombreNoValido(
            "El nombre no puede tener saltos de línea ni caracteres de control.".into(),
        ));
    }
    Ok(n.to_string())
}

fn ahora() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// `device.sqlite` abierta: lo que este equipo sabe de sí mismo.
#[derive(Debug)]
pub struct Equipo {
    conn: Connection,
    carpeta: PathBuf,
}

impl Equipo {
    /// Abre (o crea) `device.sqlite` en la carpeta de datos, con el esquema al día.
    pub fn abrir(carpeta: &Path) -> Result<Self, ErrorEquipo> {
        preparar_carpeta(carpeta)?;
        let conn = db::open(&carpeta.join(ARCHIVO_DEVICE), DbKind::Device)?;
        Ok(Self {
            conn,
            carpeta: carpeta.to_path_buf(),
        })
    }

    /// Carpeta de datos.
    pub fn carpeta(&self) -> &Path {
        &self.carpeta
    }

    /// Versión del esquema de `device.sqlite`.
    pub fn version_esquema(&self) -> Result<u32, ErrorEquipo> {
        Ok(db::schema_version(&self.conn)?)
    }

    fn ajuste(&self, clave: &str) -> Result<Option<String>, ErrorEquipo> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![clave],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn poner_ajuste(&self, clave: &str, valor: &str) -> Result<(), ErrorEquipo> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![clave, valor],
        )?;
        Ok(())
    }

    // ── Registro de las carpetas compartidas (set I, HU-1.37) ────────────────

    /// El último punto de control que firmó este equipo en una carpeta, apuntado aquí,
    /// fuera de su `space.sqlite` ([`crate::puntos::Testigo`]).
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn testigo_registro(
        &self,
        space_id: &[u8; 16],
    ) -> Result<Option<crate::puntos::Testigo>, ErrorEquipo> {
        Ok(self
            .ajuste(&clave_espacio("testigo", space_id))?
            .and_then(|t| crate::puntos::Testigo::de_texto(&t)))
    }

    /// Apunta el último punto de control de una carpeta. Solo avanza: uno anterior al
    /// apuntado no lo sustituye, y otro con la misma entrada y distinta cabeza es un error.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn guardar_testigo_registro(
        &self,
        space_id: &[u8; 16],
        testigo: &crate::puntos::Testigo,
    ) -> Result<(), ErrorEquipo> {
        if let Some(w) = self.testigo_registro(space_id)? {
            if w.log_id > testigo.log_id {
                return Ok(());
            }
            if w.log_id == testigo.log_id && w.log_head != testigo.log_head {
                return Err(ErrorEquipo::RegistroDistinto(
                    "el registro no es el que este equipo firmó: no se apunta encima".into(),
                ));
            }
        }
        self.poner_ajuste(&clave_espacio("testigo", space_id), &testigo.a_texto())
    }

    /// La última comprobación del registro de una carpeta, como la guardó la app (texto
    /// JSON; el núcleo no lo interpreta).
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn comprobacion_registro(
        &self,
        space_id: &[u8; 16],
    ) -> Result<Option<String>, ErrorEquipo> {
        self.ajuste(&clave_espacio("registro_comprobado", space_id))
    }

    /// Guarda la última comprobación del registro de una carpeta.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn guardar_comprobacion_registro(
        &self,
        space_id: &[u8; 16],
        json: &str,
    ) -> Result<(), ErrorEquipo> {
        self.poner_ajuste(&clave_espacio("registro_comprobado", space_id), json)
    }

    /// La última comprobación de coherencia de una carpeta (HU-1.42), como la guardó la app
    /// (JSON).
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn comprobacion_coherencia(
        &self,
        space_id: &[u8; 16],
    ) -> Result<Option<String>, ErrorEquipo> {
        self.ajuste(&clave_espacio("coherencia", space_id))
    }

    /// Guarda la última comprobación de coherencia de una carpeta.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn guardar_comprobacion_coherencia(
        &self,
        space_id: &[u8; 16],
        json: &str,
    ) -> Result<(), ErrorEquipo> {
        self.poner_ajuste(&clave_espacio("coherencia", space_id), json)
    }

    /// Si al añadir algo grande a una carpeta se avisa antes (A-01, «No volver a avisar en
    /// esta carpeta»). Por defecto, sí.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn avisar_al_anadir(&self, space_id: &[u8; 16]) -> Result<bool, ErrorEquipo> {
        Ok(self
            .ajuste(&clave_espacio("anadir_sin_aviso", space_id))?
            .is_none())
    }

    /// «No volver a avisar en esta carpeta» (A-01).
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn no_avisar_al_anadir(&self, space_id: &[u8; 16]) -> Result<(), ErrorEquipo> {
        self.poner_ajuste(&clave_espacio("anadir_sin_aviso", space_id), "si")
    }

    // ── Asistente ────────────────────────────────────────────────────────────

    /// Paso en el que está el asistente. Sin nada guardado, la bienvenida.
    ///
    /// Nunca devuelve un paso posterior a [`Paso::EsteEquipo`] si no hay identidad: sin
    /// identidad no se puede seguir (V-11, estado de error).
    pub fn paso(&self) -> Result<Paso, ErrorEquipo> {
        let guardado = self
            .ajuste(AJUSTE_PASO)?
            .and_then(|s| Paso::de_nombre(&s))
            .unwrap_or(Paso::Bienvenida);
        if guardado > Paso::EsteEquipo && self.identidad()?.is_none() {
            return Ok(Paso::EsteEquipo);
        }
        Ok(guardado)
    }

    /// Guarda el paso del asistente. No deja pasar de «Este equipo» sin identidad.
    pub fn poner_paso(&self, paso: Paso) -> Result<Paso, ErrorEquipo> {
        let paso = if paso > Paso::EsteEquipo && self.identidad()?.is_none() {
            Paso::EsteEquipo
        } else {
            paso
        };
        self.poner_ajuste(AJUSTE_PASO, paso.nombre())?;
        Ok(paso)
    }

    // ── Identidad ────────────────────────────────────────────────────────────

    /// La identidad guardada, si ya se creó.
    pub fn identidad(&self) -> Result<Option<Identidad>, ErrorEquipo> {
        let fila = self
            .conn
            .query_row(
                "SELECT device_id, public_key, key_storage, name, mode,
                        admin_public_key IS NOT NULL, created_at
                   FROM identity WHERE id = 1",
                [],
                |r| {
                    Ok((
                        r.get::<_, Vec<u8>>(0)?,
                        r.get::<_, Vec<u8>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, bool>(5)?,
                        r.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()?;
        let Some((id, publica, almacen, nombre, modo, admin, creada)) = fila else {
            return Ok(None);
        };
        // El esquema garantiza los tamaños (CHECK), así que esto no falla con una base sana.
        let device_id: [u8; 32] = id.try_into().map_err(|_| {
            ErrorEquipo::Sqlite(rusqlite::Error::InvalidColumnType(
                0,
                "device_id".into(),
                rusqlite::types::Type::Blob,
            ))
        })?;
        let publica: [u8; TAM_PUBLICA] = publica.try_into().map_err(|_| {
            ErrorEquipo::Sqlite(rusqlite::Error::InvalidColumnType(
                1,
                "public_key".into(),
                rusqlite::types::Type::Blob,
            ))
        })?;
        Ok(Some(Identidad {
            device_id,
            publica,
            almacen: AlmacenIdentidad::de_columna(&almacen),
            nombre,
            modo: Modo::de_columna(&modo),
            tiene_clave_admin: admin,
            creada,
        }))
    }

    /// Guarda la identidad de este equipo a partir de su firmante (el chip).
    ///
    /// Antes de guardarla comprueba que la clave firma y que su firma se verifica con su
    /// clave pública y `s` bajo (P-13). Es idempotente: si ya está guardada la misma clave,
    /// devuelve la que hay (cerrar el asistente a mitad y volver no crea otra). Si hay una
    /// distinta, no la sustituye.
    pub fn registrar_identidad(
        &self,
        firmante: &dyn FirmanteIdentidad,
        almacen: AlmacenIdentidad,
        nombre: &str,
    ) -> Result<Identidad, ErrorEquipo> {
        let nombre = validar_nombre(nombre)?;
        comprobar_que_firma(firmante)?;
        let publica = firmante.publica();
        let device_id = identidad::id_de_publica(&publica);
        if let Some(ya) = self.identidad()? {
            if ya.publica == publica {
                return Ok(ya);
            }
            return Err(ErrorEquipo::IdentidadDistinta(ya.huella()));
        }
        self.conn.execute(
            "INSERT INTO identity (id, device_id, public_key, admin_public_key, key_algo,
                                   key_storage, name, mode, created_at)
             VALUES (1, ?1, ?2, NULL, 'ecdsa-p256', ?3, ?4, 'p2p', ?5)",
            params![
                &device_id[..],
                &publica[..],
                almacen.columna(),
                nombre,
                ahora()
            ],
        )?;
        self.identidad()?
            .ok_or_else(|| ErrorEquipo::FirmaNoValida("la identidad no se guardó".into()))
    }

    /// Comprueba al arrancar que la clave del chip es la guardada y que firma bien. Si el
    /// chip se ha borrado o cambiado, la app no debe seguir como si nada (ARQ 9.2).
    pub fn comprobar_firmante(&self, firmante: &dyn FirmanteIdentidad) -> Result<(), ErrorEquipo> {
        if let Some(ya) = self.identidad()? {
            let publica = firmante.publica();
            if ya.publica != publica {
                return Err(ErrorEquipo::ClaveNoCoincide {
                    guardada: ya.huella(),
                    chip: identidad::huella_corta(&identidad::id_de_publica(&publica)),
                });
            }
        }
        comprobar_que_firma(firmante)
    }

    /// Cambia el nombre del equipo (V-13-E08).
    pub fn cambiar_nombre(&self, nombre: &str) -> Result<String, ErrorEquipo> {
        let nombre = validar_nombre(nombre)?;
        self.conn.execute(
            "UPDATE identity SET name = ?1 WHERE id = 1",
            params![nombre],
        )?;
        Ok(nombre)
    }

    /// Elige el modo (V-11-E04). Solo «Entre mis equipos» está disponible en la fase 1.
    pub fn elegir_modo(&self, modo: Modo) -> Result<(), ErrorEquipo> {
        if modo != Modo::EntreMisEquipos {
            return Err(ErrorEquipo::ModoNoDisponible);
        }
        self.conn.execute(
            "UPDATE identity SET mode = ?1 WHERE id = 1",
            params![modo.columna()],
        )?;
        Ok(())
    }

    // ── Carpetas compartidas de este equipo (`hosted_spaces`) ────────────────

    /// Registra una carpeta compartida recién creada (HU-1.04).
    pub fn registrar_espacio(&self, e: &EspacioRegistrado) -> Result<(), ErrorEquipo> {
        self.conn.execute(
            "INSERT INTO hosted_spaces (space_id, name, volume_id, root_path_last, epoch, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                &e.space_id[..],
                e.nombre,
                e.volumen_id,
                e.raiz.display().to_string(),
                &e.epoch[..],
                ahora()
            ],
        )?;
        Ok(())
    }

    /// Carpetas compartidas de este equipo, por orden de alta.
    pub fn espacios(&self) -> Result<Vec<EspacioRegistrado>, ErrorEquipo> {
        let mut st = self.conn.prepare(
            "SELECT space_id, name, volume_id, root_path_last, epoch, state
               FROM hosted_spaces ORDER BY added_at, name",
        )?;
        let filas = st.query_map([], |r| {
            let id: Vec<u8> = r.get(0)?;
            let epoch: Vec<u8> = r.get(4)?;
            Ok((
                id,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                epoch,
                r.get::<_, String>(5)?,
            ))
        })?;
        let mut out = Vec::new();
        for f in filas {
            let (id, nombre, volumen_id, raiz, epoch, estado) = f?;
            let (Ok(space_id), Ok(epoch)) = (<[u8; 16]>::try_from(id), <[u8; 16]>::try_from(epoch))
            else {
                continue;
            };
            out.push(EspacioRegistrado {
                space_id,
                nombre,
                volumen_id,
                raiz: PathBuf::from(raiz),
                epoch,
                estado,
            });
        }
        Ok(out)
    }

    /// Marca una carpeta compartida como `archivado` (se dejó de compartir, HU-1.11) o `activo`,
    /// con el nombre y la ruta que tiene ahora. `false` si no está registrada.
    pub fn poner_estado_espacio(
        &self,
        space_id: &[u8; 16],
        estado: &str,
        nombre: &str,
        raiz: &Path,
    ) -> Result<bool, ErrorEquipo> {
        Ok(self.conn.execute(
            "UPDATE hosted_spaces SET state = ?2, name = ?3, root_path_last = ?4
              WHERE space_id = ?1",
            params![&space_id[..], estado, nombre, raiz.display().to_string()],
        )? > 0)
    }

    /// Dónde está ahora una carpeta compartida (cambió la letra del disco, o se movió;
    /// HU-1.41). `false` si no está registrada.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn situar_espacio(
        &self,
        space_id: &[u8; 16],
        raiz: &Path,
        volumen_id: &str,
    ) -> Result<bool, ErrorEquipo> {
        Ok(self.conn.execute(
            "UPDATE hosted_spaces SET root_path_last = ?2, volume_id = ?3 WHERE space_id = ?1",
            params![&space_id[..], raiz.display().to_string(), volumen_id],
        )? > 0)
    }

    /// Quita el registro de una carpeta compartida. No toca el disco.
    pub fn quitar_espacio(&self, space_id: &[u8; 16]) -> Result<bool, ErrorEquipo> {
        Ok(self.conn.execute(
            "DELETE FROM hosted_spaces WHERE space_id = ?1",
            params![&space_id[..]],
        )? > 0)
    }

    // ── Freno de cambios masivos (HU-1.39) ───────────────────────────────────

    /// El número del freno (archivos en 5 minutos; 0, desactivado) y desde cuándo cuenta. La
    /// primera vez, desde `ahora_ms`: lo que pasó antes de tener freno no lo hace saltar.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn freno(&self, ahora_ms: i64) -> Result<(u32, i64), ErrorEquipo> {
        let numero = self
            .ajuste(AJUSTE_FRENO)?
            .and_then(|v| v.parse().ok())
            .unwrap_or(crate::freno::POR_DEFECTO);
        let desde = match self
            .ajuste(AJUSTE_FRENO_DESDE)?
            .and_then(|v| v.parse().ok())
        {
            Some(d) => d,
            None => {
                self.poner_ajuste(AJUSTE_FRENO_DESDE, &ahora_ms.to_string())?;
                ahora_ms
            }
        };
        Ok((numero, desde))
    }

    /// Cambia el número del freno. Al activarlo cuenta desde `ahora_ms`.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn poner_freno(&self, numero: u32, ahora_ms: i64) -> Result<(u32, i64), ErrorEquipo> {
        let (antes, desde) = self.freno(ahora_ms)?;
        let desde = if antes == 0 { ahora_ms } else { desde };
        self.poner_ajuste(AJUSTE_FRENO_DESDE, &desde.to_string())?;
        self.poner_ajuste(AJUSTE_FRENO, &numero.to_string())?;
        Ok((numero, desde))
    }

    // ── Segundo plano (HU-1.48, `D-48`) ──────────────────────────────────────

    /// Si al cerrar la ventana la app sigue en segundo plano (de fábrica, sí) y si ya se ha
    /// explicado.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn segundo_plano(&self) -> Result<(bool, bool), ErrorEquipo> {
        Ok((
            self.ajuste(AJUSTE_SEGUIR)?.as_deref() != Some("0"),
            self.ajuste(AJUSTE_SEGUIR_DICHO)?.as_deref() == Some("1"),
        ))
    }

    /// Cambia si la app sigue en segundo plano.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn poner_segundo_plano(&self, seguir: bool) -> Result<(), ErrorEquipo> {
        self.poner_ajuste(AJUSTE_SEGUIR, if seguir { "1" } else { "0" })
    }

    /// A-20 ya se ha enseñado: no vuelve.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn segundo_plano_explicado(&self) -> Result<(), ErrorEquipo> {
        self.poner_ajuste(AJUSTE_SEGUIR_DICHO, "1")
    }

    /// El cierre por inactividad. Unos minutos que no valen cuentan como los de fábrica.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn inactividad(&self) -> Result<TiemposInactividad, ErrorEquipo> {
        let fabrica = TiemposInactividad::default();
        let minutos = |clave: &str| -> Result<Option<u32>, ErrorEquipo> {
            Ok(self.ajuste(clave)?.and_then(|x| x.parse().ok()))
        };
        let t = TiemposInactividad {
            activo: self.ajuste(AJUSTE_INACTIVA)?.as_deref() == Some("1"),
            avisar: minutos(AJUSTE_INACTIVA_AVISAR)?.unwrap_or(fabrica.avisar),
            cerrar: minutos(AJUSTE_INACTIVA_CERRAR)?.unwrap_or(fabrica.cerrar),
        };
        Ok(if t.validos() {
            t
        } else {
            TiemposInactividad {
                activo: t.activo,
                ..fabrica
            }
        })
    }

    /// Cambia el cierre por inactividad. Los minutos tienen que ser
    /// [válidos](TiemposInactividad::validos).
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn poner_inactividad(&self, t: TiemposInactividad) -> Result<(), ErrorEquipo> {
        self.poner_ajuste(AJUSTE_INACTIVA_AVISAR, &t.avisar.to_string())?;
        self.poner_ajuste(AJUSTE_INACTIVA_CERRAR, &t.cerrar.to_string())?;
        self.poner_ajuste(AJUSTE_INACTIVA, if t.activo { "1" } else { "0" })
    }

    /// Se cierra sola ahora: se dirá al volver a abrir la ventana.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn apuntar_cierre_por_inactividad(&self, ahora_ms: i64) -> Result<(), ErrorEquipo> {
        self.poner_ajuste(AJUSTE_INACTIVA_CERRADA, &ahora_ms.to_string())
    }

    /// Cuándo se cerró sola, si no se ha dicho todavía. Solo lo da una vez.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn tomar_cierre_por_inactividad(&self) -> Result<Option<i64>, ErrorEquipo> {
        let v = self
            .ajuste(AJUSTE_INACTIVA_CERRADA)?
            .and_then(|x| x.parse().ok());
        if v.is_some() {
            self.poner_ajuste(AJUSTE_INACTIVA_CERRADA, "")?;
        }
        Ok(v)
    }

    // ── Ventana ──────────────────────────────────────────────────────────────

    /// Tamaño de la ventana guardado, si hay uno válido.
    pub fn ventana(&self) -> Result<Option<Ventana>, ErrorEquipo> {
        let Some(v) = self.ajuste(AJUSTE_VENTANA)? else {
            return Ok(None);
        };
        let partes: Vec<&str> = v.split(',').collect();
        let leido = match partes.as_slice() {
            [a, b, m] => match (a.parse(), b.parse()) {
                (Ok(ancho), Ok(alto)) => Some(Ventana {
                    ancho,
                    alto,
                    maximizada: *m == "1",
                }),
                _ => None,
            },
            _ => None,
        };
        Ok(leido.filter(Ventana::valida))
    }

    /// Guarda el tamaño de la ventana. Un tamaño fuera de rango no se guarda.
    pub fn guardar_ventana(&self, v: Ventana) -> Result<bool, ErrorEquipo> {
        if !v.valida() {
            return Ok(false);
        }
        self.poner_ajuste(
            AJUSTE_VENTANA,
            &format!("{},{},{}", v.ancho, v.alto, u8::from(v.maximizada)),
        )?;
        Ok(true)
    }
}

/// Una carpeta compartida de este equipo (`hosted_spaces`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EspacioRegistrado {
    /// Identificador.
    pub space_id: [u8; 16],
    /// Nombre visible.
    pub nombre: String,
    /// Identidad del volumen.
    pub volumen_id: String,
    /// Última ruta conocida de la raíz.
    pub raiz: PathBuf,
    /// Época.
    pub epoch: [u8; 16],
    /// `activo`, `no_disponible` o `archivado`.
    pub estado: String,
}

/// Firma un mensaje de prueba y lo verifica con la clave pública del propio firmante.
fn comprobar_que_firma(firmante: &dyn FirmanteIdentidad) -> Result<(), ErrorEquipo> {
    let publica = firmante.publica();
    if publica[0] != 0x04 {
        return Err(ErrorEquipo::FirmaNoValida(
            "la clave pública no está en formato sin comprimir".into(),
        ));
    }
    let prueba = b"atmosphere: comprobar la clave de identidad";
    let firma = firmante
        .firmar(prueba)
        .map_err(|e| ErrorEquipo::FirmaNoValida(e.to_string()))?;
    if !identidad::verificar(&publica, prueba, &firma) {
        return Err(ErrorEquipo::FirmaNoValida(
            "la firma no se verifica con su clave pública o no tiene s bajo".into(),
        ));
    }
    Ok(())
}

fn clave_espacio(que: &str, space_id: &[u8; 16]) -> String {
    format!("{que}:{}", identidad::hex(space_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_pasos_van_en_orden_y_se_leen_por_nombre() {
        let todos = [
            Paso::Bienvenida,
            Paso::EsteEquipo,
            Paso::Modo,
            Paso::Comprobaciones,
            Paso::Listo,
            Paso::Terminado,
        ];
        for w in todos.windows(2) {
            assert!(w[0] < w[1]);
        }
        for p in todos {
            assert_eq!(Paso::de_nombre(p.nombre()), Some(p));
        }
        assert_eq!(Paso::de_nombre("otro"), None);
    }

    /// Cubre: HU-1.54 (`ATMOSPHERE_DATOS` solo fuera de producción). En los tests
    /// (depuración) se acepta; la batería del set A2, que se compila en `--release`,
    /// comprueba lo contrario.
    #[test]
    fn la_variable_de_la_carpeta_solo_vale_en_depuracion() {
        let base = std::path::Path::new("/base/del/sistema");
        let entorno = |v: &str| (v == VARIABLE_CARPETA).then(|| "/otra/carpeta".into());
        let c = carpeta_de_datos_con(Some(base), entorno).unwrap();
        if ACEPTA_VARIABLE_CARPETA {
            assert_eq!(c, PathBuf::from("/otra/carpeta"));
        } else {
            assert_eq!(c, base.join("Atmosphere"));
        }
        // Sin la variable, siempre la del sistema.
        let c = carpeta_de_datos_con(Some(base), |_| None).unwrap();
        assert_eq!(c, base.join("Atmosphere"));
        // Una variable vacía no cuenta.
        let c = carpeta_de_datos_con(Some(base), |v: &str| {
            (v == VARIABLE_CARPETA).then(|| "".into())
        })
        .unwrap();
        assert_eq!(c, base.join("Atmosphere"));
    }

    #[test]
    fn validar_nombre_recorta_y_limita() {
        assert_eq!(validar_nombre("  Portátil  ").unwrap(), "Portátil");
        assert!(validar_nombre("   ").is_err());
        assert!(validar_nombre(&"ñ".repeat(64)).is_ok());
        assert!(validar_nombre(&"ñ".repeat(65)).is_err());
        assert!(validar_nombre("a\nb").is_err());
        assert!(validar_nombre("a\u{0}b").is_err());
        // Lo que parece HTML es un nombre más: se guarda tal cual y se muestra como texto.
        assert_eq!(validar_nombre("<b>PC</b>").unwrap(), "<b>PC</b>");
    }
}
