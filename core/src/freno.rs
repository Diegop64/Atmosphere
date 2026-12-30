//! El freno de seguridad ante cambios masivos (set P de la fase 1, HU-1.39; ARQ 6.7, `D-44`,
//! `D-91`; A-16, V-10).
//!
//! **De dónde sale.** Del registro: después de cada cosa que hace el escritor se miran las
//! entradas nuevas de `log`. Ningún camino de la app tiene que acordarse de avisar, y si la app
//! muere entre un borrado y su aviso, al abrir se vuelve a mirar.
//!
//! **Qué cuenta**, por separado para cada origen (el disco, o lo que se hace en la app):
//!
//! - cada **archivo** borrado (los de dentro de una carpeta borrada, uno a uno) o cambiado, una
//!   sola vez aunque cambie muchas;
//! - un renombrado, solo si cambia la extensión;
//! - por **diez**, un archivo cuyo contenido deja de ser del tipo que era (un texto que pasa a
//!   ser binario): es lo que hace un programa que cifra;
//! - no cuentan las altas, ni los cambios de un archivo que entró hace menos de 5 minutos (se
//!   está terminando de copiar), ni lo que restaura Atmosphere.
//!
//! **Cuándo salta** (`D-44`): más de `n` en 5 minutos, 5·`n` en un día o 20·`n` en una semana.
//! En la fase 1 solo avisa. Una ráfaga acaba cuando pasa su periodo sin que cambie nada más, o
//! cuando se decide qué hacer con ella; lo siguiente se cuenta desde cero.

use std::collections::{BTreeMap, HashMap, VecDeque};

use rusqlite::{params, Connection, OptionalExtension};

use crate::actividad;

/// Archivos en 5 minutos, si no se ha cambiado (`D-44`).
pub const POR_DEFECTO: u32 = 100;
/// El máximo que se puede poner.
pub const MAXIMO: u32 = 100_000;
/// Lo que cuenta un archivo cuyo contenido deja de ser del tipo que era.
const PESO_TIPO: u64 = 10;
/// Un archivo que entró hace menos de esto se está terminando de copiar.
const RECIEN_LLEGADO: i64 = 5 * 60 * 1000;
const DIA: i64 = 24 * 3600 * 1000;
const SEMANA: i64 = 7 * DIA;
/// Al leer lo de antes, cada cuánto se comprueba si ya había saltado.
const TRAMO: i64 = 60 * 1000;

/// Quién hizo los cambios.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origen {
    /// Fuera de Atmosphere.
    Disco,
    /// En la ventana de Atmosphere.
    Interfaz,
}

impl Origen {
    const TODOS: [Self; 2] = [Self::Disco, Self::Interfaz];

    /// Como se guarda en `brake_events.origin_kind`.
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Disco => "disco",
            Self::Interfaz => "interfaz",
        }
    }

    fn de(s: &str) -> Self {
        if s == "interfaz" {
            Self::Interfaz
        } else {
            Self::Disco
        }
    }
}

/// En cuánto tiempo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Periodo {
    /// 5 minutos (`brake_window_s`).
    Rafaga,
    /// Un día.
    Dia,
    /// Una semana.
    Semana,
}

impl Periodo {
    const TODOS: [Self; 3] = [Self::Rafaga, Self::Dia, Self::Semana];

    /// Como se guarda en `brake_events.period`.
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Rafaga => "rafaga",
            Self::Dia => "dia",
            Self::Semana => "semana",
        }
    }

    fn de(s: &str) -> Self {
        match s {
            "dia" => Self::Dia,
            "semana" => Self::Semana,
            _ => Self::Rafaga,
        }
    }

    fn ms(self, rafaga: i64) -> i64 {
        match self {
            Self::Rafaga => rafaga,
            Self::Dia => DIA,
            Self::Semana => SEMANA,
        }
    }

    /// Cuántas veces el número del ajuste.
    fn veces(self) -> u64 {
        match self {
            Self::Rafaga => 1,
            Self::Dia => 5,
            Self::Semana => 20,
        }
    }

    fn en_palabras(self) -> &'static str {
        match self {
            Self::Rafaga => "5 minutos",
            Self::Dia => "un día",
            Self::Semana => "una semana",
        }
    }
}

/// Qué le pasó a un archivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    /// Se borró.
    Eliminado,
    /// Cambió su contenido o su extensión.
    Modificado,
}

/// Una vez que saltó el freno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evento {
    /// Identificador.
    pub id: i64,
    /// Quién.
    pub origen: Origen,
    /// Qué límite se pasó.
    pub periodo: Periodo,
    /// Primera revisión de la ráfaga.
    pub desde_seq: i64,
    /// Cuándo empezó (ms).
    pub desde_ms: i64,
    /// El último cambio que cuenta (ms).
    pub hasta_ms: i64,
    /// Archivos eliminados.
    pub eliminados: u64,
    /// Archivos modificados.
    pub modificados: u64,
    /// `activo`, `aceptado` o `revertido`.
    pub estado: String,
    /// Cuándo se decidió (ms).
    pub decidido_ms: Option<i64>,
    /// «Restaurar lo eliminado»: archivos recuperados.
    pub recuperados: Option<u64>,
    /// Los que no se pudo.
    pub no_recuperables: Option<u64>,
    /// Entradas del registro, de la primera a la última.
    registro: (i64, i64),
}

/// Un archivo de la ráfaga.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Afectado {
    /// Archivo.
    pub file_id: [u8; 16],
    /// Ruta relativa.
    pub ruta: String,
    /// Qué le pasó.
    pub tipo: Tipo,
    /// Cuándo (ms).
    pub fecha_ms: i64,
    /// Está en la carpeta ahora (no se borró, o ya se restauró).
    pub vivo: bool,
    /// Lo de antes se conserva: se puede recuperar.
    pub recuperable: bool,
}

const COLUMNAS: &str = "event_id, origin_kind, period, start_seq, started_at, ended_at, deleted,
    modified, state, decided_at, recovered, lost, start_log, end_log";

fn leer(f: &rusqlite::Row<'_>) -> rusqlite::Result<Evento> {
    let n = |i: usize| -> rusqlite::Result<u64> { Ok(f.get::<_, i64>(i)?.unsigned_abs()) };
    let op = |i: usize| -> rusqlite::Result<Option<u64>> {
        Ok(f.get::<_, Option<i64>>(i)?.map(i64::unsigned_abs))
    };
    Ok(Evento {
        id: f.get(0)?,
        origen: Origen::de(&f.get::<_, String>(1)?),
        periodo: Periodo::de(&f.get::<_, String>(2)?),
        desde_seq: f.get(3)?,
        desde_ms: f.get(4)?,
        hasta_ms: f.get(5)?,
        eliminados: n(6)?,
        modificados: n(7)?,
        estado: f.get(8)?,
        decidido_ms: f.get(9)?,
        recuperados: op(10)?,
        no_recuperables: op(11)?,
        registro: (f.get(12)?, f.get(13)?),
    })
}

/// Las veces que saltó, la más reciente primero.
///
/// # Errors
///
/// Los de SQLite.
pub fn eventos(conn: &Connection) -> rusqlite::Result<Vec<Evento>> {
    conn.prepare_cached(&format!(
        "SELECT {COLUMNAS} FROM brake_events WHERE origin_kind <> 'miembro'
          ORDER BY event_id DESC"
    ))?
    .query_map([], leer)?
    .collect()
}

/// Uno.
///
/// # Errors
///
/// Los de SQLite.
pub fn evento(conn: &Connection, id: i64) -> rusqlite::Result<Option<Evento>> {
    conn.prepare_cached(&format!(
        "SELECT {COLUMNAS} FROM brake_events WHERE event_id = ?1"
    ))?
    .query_row([id], leer)
    .optional()
}

/// Una entrada del registro.
struct Fila {
    id: i64,
    ts: i64,
    accion: String,
    file_id: [u8; 16],
    ruta: String,
    seq: i64,
}

/// Lee las entradas que pueden contar, desde `desde` (sin incluir) hasta `hasta`.
fn filas(conn: &Connection, desde: i64, hasta: i64) -> rusqlite::Result<Vec<Fila>> {
    let mut st = conn.prepare_cached(
        "SELECT id, ts, action, file_id, target, seq FROM log
          WHERE id > ?1 AND id <= ?2 AND action IN ('borrar', 'nueva_version', 'mover')
            AND file_id IS NOT NULL AND seq IS NOT NULL
          ORDER BY id",
    )?;
    let v = st
        .query_map(params![desde, hasta], |f| {
            Ok(Fila {
                id: f.get(0)?,
                ts: f.get(1)?,
                accion: f.get(2)?,
                file_id: id16(f.get(3)?)?,
                ruta: f.get::<_, Option<String>>(4)?.unwrap_or_default(),
                seq: f.get(5)?,
            })
        })?
        .collect();
    v
}

fn id16(v: Vec<u8>) -> rusqlite::Result<[u8; 16]> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

fn extension(ruta: &str) -> String {
    let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
    match nombre.rsplit_once('.') {
        Some((antes, x)) if !antes.is_empty() => x.to_lowercase(),
        _ => String::new(),
    }
}

/// Un archivo tocado por una entrada del registro, y lo que cuenta.
type Tocado = ([u8; 16], Tipo, u64);

/// Qué archivos toca una entrada, y quién. `None`: no cuenta.
fn interpretar(conn: &Connection, f: &Fila) -> rusqlite::Result<Option<(Origen, Vec<Tocado>)>> {
    // Cuándo entró, si no estaba ya al compartir la carpeta.
    let creado = |id: &[u8; 16]| -> rusqlite::Result<Option<i64>> {
        conn.prepare_cached(
            "SELECT created_at FROM versions WHERE file_id = ?1 AND version_no = 1 AND seq > 1",
        )?
        .query_row(params![&id[..]], |x| x.get(0))
        .optional()
    };
    let (_, marca) = actividad::separar(&f.accion, &f.ruta);
    match f.accion.as_str() {
        "borrar" => {
            let origen = match marca.as_deref() {
                Some(actividad::DESHECHA) => return Ok(None),
                Some(actividad::FUERA | actividad::FUERA_SIN_COPIA) => Origen::Disco,
                _ => Origen::Interfaz,
            };
            // El archivo, o los que había dentro de la carpeta en ese momento.
            let mut st = conn.prepare_cached(
                "WITH RECURSIVE sub(id) AS (
                     SELECT ?1
                     UNION
                     SELECT r.file_id FROM sub JOIN entry_revs r ON r.parent_id = sub.id
                      WHERE r.seq_from <= ?2 AND (r.seq_to IS NULL OR r.seq_to > ?2)
                        AND r.deleted = 0)
                 SELECT e.file_id FROM sub JOIN entries e ON e.file_id = sub.id
                  WHERE e.kind = 'archivo' AND e.excluded = 0",
            )?;
            let v = st
                .query_map(params![&f.file_id[..], f.seq], |x| id16(x.get(0)?))?
                .map(|x| Ok((x?, Tipo::Eliminado, 1)))
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Some((origen, v)))
        }
        "nueva_version" => {
            let v: Option<(i64, String, String, Option<String>)> = conn
                .prepare_cached(
                    "SELECT v.version_no, v.origin, v.category,
                            (SELECT a.category FROM versions a
                              WHERE a.file_id = v.file_id AND a.version_no < v.version_no
                              ORDER BY a.version_no DESC LIMIT 1)
                       FROM versions v WHERE v.file_id = ?1 AND v.seq = ?2
                      ORDER BY v.version_no DESC LIMIT 1",
                )?
                .query_row(params![&f.file_id[..], f.seq], |x| {
                    Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?))
                })
                .optional()?;
            let Some((n, origen, ahora, antes)) = v else {
                return Ok(None);
            };
            let origen = match origen.as_str() {
                "disco" => Origen::Disco,
                "interfaz" => Origen::Interfaz,
                _ => return Ok(None),
            };
            if n < 2 || creado(&f.file_id)?.is_some_and(|c| f.ts - c < RECIEN_LLEGADO) {
                return Ok(None);
            }
            let otro_tipo = antes.as_deref() == Some("texto") && ahora != "texto";
            let peso = if otro_tipo { PESO_TIPO } else { 1 };
            Ok(Some((origen, vec![(f.file_id, Tipo::Modificado, peso)])))
        }
        "mover" => {
            let archivo: bool = conn
                .prepare_cached("SELECT kind = 'archivo' FROM entries WHERE file_id = ?1")?
                .query_row(params![&f.file_id[..]], |x| x.get(0))
                .optional()?
                .unwrap_or(false);
            let Some((antes, despues)) = f.ruta.split_once(actividad::FLECHA) else {
                return Ok(None);
            };
            if !archivo
                || extension(antes) == extension(despues)
                || creado(&f.file_id)?.is_some_and(|c| f.ts - c < RECIEN_LLEGADO)
            {
                return Ok(None);
            }
            // El registro no dice quién renombró. En la app se hace de uno en uno.
            Ok(Some((
                Origen::Disco,
                vec![(f.file_id, Tipo::Modificado, 1)],
            )))
        }
        _ => Ok(None),
    }
}

/// Los archivos de una ráfaga, por orden de ruta, y cuántos hay en total. Como mucho
/// `cuantos`; `None`, todos.
///
/// # Errors
///
/// Los de SQLite.
pub fn afectados(
    conn: &Connection,
    e: &Evento,
    cuantos: Option<usize>,
) -> rusqlite::Result<(Vec<Afectado>, u64)> {
    let mut por_archivo: HashMap<[u8; 16], (Tipo, i64, i64)> = HashMap::new();
    for f in filas(conn, e.registro.0 - 1, e.registro.1)? {
        if let Some((origen, tocados)) = interpretar(conn, &f)? {
            if origen == e.origen {
                for (id, tipo, _) in tocados {
                    por_archivo.insert(id, (tipo, f.ts, f.seq));
                }
            }
        }
    }
    let total = por_archivo.len() as u64;
    let mut v = Vec::with_capacity(por_archivo.len());
    for (file_id, (tipo, fecha_ms, seq)) in por_archivo {
        let Some(ruta) = crate::papelera::ruta_completa(conn, &file_id)? else {
            continue;
        };
        // De lo modificado, la versión que había antes de ese cambio.
        let recuperable: bool = match tipo {
            Tipo::Eliminado => conn.prepare_cached(
                "SELECT v.content_hash IS NOT NULL AND v.storage <> 'none'
                   FROM entries e JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id = ?1 AND ?2 = ?2",
            )?,
            Tipo::Modificado => conn.prepare_cached(
                "SELECT content_hash IS NOT NULL AND storage <> 'none' FROM versions
                  WHERE file_id = ?1 AND seq < ?2 ORDER BY version_no DESC LIMIT 1",
            )?,
        }
        .query_row(params![&file_id[..], seq], |f| f.get(0))
        .optional()?
        .unwrap_or(false);
        v.push(Afectado {
            file_id,
            ruta,
            tipo,
            fecha_ms,
            vivo: crate::papelera::viva(conn, &file_id)?,
            recuperable,
        });
    }
    v.sort_by(|a, b| a.ruta.cmp(&b.ruta));
    if let Some(n) = cuantos {
        v.truncate(n);
    }
    Ok((v, total))
}

/// Lo que hay que sacar de la papelera para «Restaurar lo eliminado»: lo que se borró en la
/// ráfaga y sigue borrado desde entonces, lo último primero (una carpeta borrada después de
/// algo suyo vuelve antes que ello).
///
/// # Errors
///
/// Los de SQLite.
pub fn por_restaurar(conn: &Connection, e: &Evento) -> rusqlite::Result<Vec<[u8; 16]>> {
    let mut v = Vec::new();
    for f in filas(conn, e.registro.0 - 1, e.registro.1)?
        .into_iter()
        .rev()
    {
        if f.accion != "borrar" {
            continue;
        }
        if interpretar(conn, &f)?.is_none_or(|(o, _)| o != e.origen) {
            continue;
        }
        let sigue: bool = conn
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM entry_revs
                  WHERE file_id = ?1 AND seq_from = ?2 AND seq_to IS NULL AND deleted = 1)",
            )?
            .query_row(params![&f.file_id[..], f.seq], |x| x.get(0))?;
        if sigue && !v.contains(&f.file_id) {
            v.push(f.file_id);
        }
    }
    Ok(v)
}

/// Una ráfaga que sigue abierta.
#[derive(Debug, Clone, Copy)]
struct EnCurso {
    id: i64,
    periodo: Periodo,
    ultimo_ms: i64,
}

/// Lo que lleva un origen.
#[derive(Debug, Default)]
struct Cuenta {
    /// El último cambio de cada archivo: cuándo, qué y cuánto cuenta.
    archivos: HashMap<[u8; 16], (i64, Tipo, u64)>,
    /// Lo que suman los archivos por la fecha de su último cambio.
    por_fecha: BTreeMap<i64, u64>,
    /// Cada entrada que cuenta: fecha, revisión y nº en el registro.
    entradas: VecDeque<(i64, i64, i64)>,
    en_curso: Option<EnCurso>,
    /// Hasta aquí del registro ya no cuenta: es de una ráfaga acabada.
    hasta: i64,
}

impl Cuenta {
    fn vaciar(&mut self) {
        self.archivos.clear();
        self.por_fecha.clear();
        self.entradas.clear();
        self.en_curso = None;
    }

    fn quitar(&mut self, id: &[u8; 16]) {
        if let Some((ts, _, peso)) = self.archivos.remove(id) {
            if let Some(s) = self.por_fecha.get_mut(&ts) {
                *s -= peso;
                if *s == 0 {
                    self.por_fecha.remove(&ts);
                }
            }
        }
    }

    fn sumar(&mut self, f: &Fila, tocados: Vec<Tocado>) {
        if tocados.is_empty() {
            return;
        }
        for (id, tipo, peso) in tocados {
            // Un archivo cifrado sigue contando por diez aunque después vuelva a cambiar.
            let peso = self.archivos.get(&id).map_or(peso, |x| x.2.max(peso));
            self.quitar(&id);
            self.archivos.insert(id, (f.ts, tipo, peso));
            *self.por_fecha.entry(f.ts).or_default() += peso;
        }
        self.entradas.push_back((f.ts, f.seq, f.id));
    }

    /// Quita lo anterior a `ts`.
    fn olvidar_antes_de(&mut self, ts: i64) {
        while self.entradas.front().is_some_and(|x| x.0 < ts) {
            self.entradas.pop_front();
        }
        if self
            .por_fecha
            .first_key_value()
            .is_some_and(|(k, _)| *k < ts)
        {
            self.por_fecha = self.por_fecha.split_off(&ts);
            self.archivos.retain(|_, x| x.0 >= ts);
        }
    }

    fn contado(&self) -> u64 {
        self.por_fecha.values().sum()
    }

    fn de_tipo(&self, t: Tipo) -> u64 {
        self.archivos.values().filter(|x| x.1 == t).count() as u64
    }
}

/// El que cuenta, dentro del escritor de una carpeta compartida.
#[derive(Debug)]
pub(crate) struct Vigilante {
    /// Archivos en 5 minutos.
    numero: u32,
    rafaga_ms: i64,
    /// Última entrada del registro mirada.
    ultima: i64,
    cuentas: HashMap<Origen, Cuenta>,
}

/// Algo que hay que guardar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Guardar {
    /// Saltó.
    Nuevo {
        origen: Origen,
        periodo: Periodo,
        desde: (i64, i64, i64),
        hasta: (i64, i64),
        contado: u64,
        eliminados: u64,
        modificados: u64,
    },
    /// La ráfaga sigue.
    Sigue {
        id: i64,
        hasta: (i64, i64),
        contado: u64,
        eliminados: u64,
        modificados: u64,
    },
}

/// La primera entrada del registro con fecha `ms` o posterior (las fechas crecen con el nº).
fn primera_desde(conn: &Connection, ms: i64) -> rusqlite::Result<i64> {
    let ultima: i64 = conn.query_row("SELECT coalesce(max(id), 0) FROM log", [], |f| f.get(0))?;
    let mut st = conn.prepare_cached("SELECT ts FROM log WHERE id = ?1")?;
    let (mut a, mut b) = (1, ultima + 1);
    while a < b {
        let m = a + (b - a) / 2;
        let ts: Option<i64> = st.query_row([m], |f| f.get(0)).optional()?;
        if ts.is_some_and(|t| t < ms) {
            a = m + 1;
        } else {
            b = m;
        }
    }
    Ok(a)
}

impl Vigilante {
    /// Empieza a contar. `desde_ms`: desde cuándo está activado.
    pub(crate) fn nuevo(
        conn: &Connection,
        numero: u32,
        desde_ms: i64,
        ahora: i64,
    ) -> rusqlite::Result<Self> {
        let rafaga_s: i64 = conn.query_row("SELECT brake_window_s FROM space", [], |f| f.get(0))?;
        let mut v = Vigilante {
            numero,
            rafaga_ms: rafaga_s.max(1) * 1000,
            ultima: 0,
            cuentas: HashMap::new(),
        };
        let primera = primera_desde(conn, desde_ms.max(ahora - SEMANA))? - 1;
        let todos = eventos(conn)?;
        let mut desde = i64::MAX;
        for o in Origen::TODOS {
            let mut c = Cuenta {
                hasta: primera,
                ..Cuenta::default()
            };
            // El último de cada origen dice dónde se quedó la cuenta.
            if let Some(e) = todos.iter().find(|e| e.origen == o) {
                match (e.estado.as_str(), e.decidido_ms) {
                    ("activo", _) if ahora - e.hasta_ms <= e.periodo.ms(v.rafaga_ms) => {
                        c.hasta = e.registro.0 - 1;
                        c.en_curso = Some(EnCurso {
                            id: e.id,
                            periodo: e.periodo,
                            ultimo_ms: e.hasta_ms,
                        });
                    }
                    ("activo", _) | (_, None) => c.hasta = primera.max(e.registro.1),
                    (_, Some(ms)) => {
                        c.hasta = primera
                            .max(e.registro.1)
                            .max(primera_desde(conn, ms + 1)? - 1);
                    }
                }
            }
            desde = desde.min(c.hasta);
            v.cuentas.insert(o, c);
        }
        v.ultima = desde;
        Ok(v)
    }

    pub(crate) fn poner_numero(&mut self, n: u32) {
        self.numero = n;
    }

    /// Una ráfaga se ha decidido: lo de su origen se cuenta desde cero.
    pub(crate) fn decidido(&mut self, conn: &Connection, o: Origen) -> rusqlite::Result<()> {
        let hasta: i64 =
            conn.query_row("SELECT coalesce(max(id), 0) FROM log", [], |f| f.get(0))?;
        if let Some(c) = self.cuentas.get_mut(&o) {
            c.vaciar();
            c.hasta = hasta;
        }
        Ok(())
    }

    /// El evento que se acaba de guardar para un origen.
    pub(crate) fn guardado(&mut self, o: Origen, id: i64, periodo: Periodo) {
        if let Some(c) = self.cuentas.get_mut(&o) {
            let ultimo_ms = c.entradas.back().map_or(0, |x| x.0);
            c.en_curso = Some(EnCurso {
                id,
                periodo,
                ultimo_ms,
            });
        }
    }

    /// Mira lo nuevo del registro y devuelve lo que hay que guardar, o `None` si ya no queda
    /// nada por mirar. Se llama hasta que devuelve `None`.
    pub(crate) fn mirar(
        &mut self,
        conn: &Connection,
    ) -> rusqlite::Result<Option<Vec<(Origen, Guardar)>>> {
        let hasta: i64 =
            conn.query_row("SELECT coalesce(max(id), 0) FROM log", [], |f| f.get(0))?;
        if hasta <= self.ultima {
            return Ok(None);
        }
        let mut tocadas: Vec<Origen> = Vec::new();
        let mut antes: Option<i64> = None;
        let mut fin = hasta;
        for f in filas(conn, self.ultima, hasta)? {
            // Al leer lo de antes, por tramos: una ráfaga de ayer tiene que verse como ayer.
            if antes.is_some_and(|t| f.ts - t > TRAMO) && !tocadas.is_empty() {
                fin = f.id - 1;
                break;
            }
            antes = Some(f.ts);
            let Some((o, tocados)) = interpretar(conn, &f)? else {
                continue;
            };
            let rafaga = self.rafaga_ms;
            let Some(c) = self.cuentas.get_mut(&o) else {
                continue;
            };
            if f.id <= c.hasta || tocados.is_empty() {
                continue;
            }
            if let Some(e) = c.en_curso.as_mut() {
                if f.ts - e.ultimo_ms > e.periodo.ms(rafaga) {
                    // Aquella acabó: esto es otra cosa.
                    c.vaciar();
                } else {
                    e.ultimo_ms = e.ultimo_ms.max(f.ts);
                }
            }
            c.sumar(&f, tocados);
            if !tocadas.contains(&o) {
                tocadas.push(o);
            }
        }
        self.ultima = fin;
        let mut v = Vec::new();
        for o in tocadas {
            if let Some(g) = self.evaluar(o) {
                v.push((o, g));
            }
        }
        Ok(Some(v))
    }

    fn evaluar(&mut self, origen: Origen) -> Option<Guardar> {
        let (numero, rafaga) = (u64::from(self.numero), self.rafaga_ms);
        let c = self.cuentas.get_mut(&origen)?;
        let &(ahora, _, log) = c.entradas.back()?;
        if let Some(e) = c.en_curso {
            return Some(Guardar::Sigue {
                id: e.id,
                hasta: (ahora, log),
                contado: c.contado(),
                eliminados: c.de_tipo(Tipo::Eliminado),
                modificados: c.de_tipo(Tipo::Modificado),
            });
        }
        c.olvidar_antes_de(ahora - SEMANA);
        let periodo = Periodo::TODOS.into_iter().find(|p| {
            let suma: u64 = c
                .por_fecha
                .range(ahora - p.ms(rafaga) + 1..)
                .map(|x| x.1)
                .sum();
            suma > numero * p.veces()
        })?;
        c.olvidar_antes_de(ahora - periodo.ms(rafaga) + 1);
        Some(Guardar::Nuevo {
            origen,
            periodo,
            desde: *c.entradas.front()?,
            hasta: (ahora, log),
            contado: c.contado(),
            eliminados: c.de_tipo(Tipo::Eliminado),
            modificados: c.de_tipo(Tipo::Modificado),
        })
    }
}

/// Lo que se anota en el registro cuando salta.
pub(crate) fn en_palabras(origen: Origen, periodo: Periodo, numero: u32) -> String {
    format!(
        "más de {} archivos eliminados o modificados en {} ({})",
        u64::from(numero) * periodo.veces(),
        periodo.en_palabras(),
        match origen {
            Origen::Disco => actividad::FUERA,
            Origen::Interfaz => actividad::DESDE_LA_APP,
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fila(id: i64, ts: i64) -> Fila {
        Fila {
            id,
            ts,
            accion: "borrar".into(),
            file_id: [0; 16],
            ruta: String::new(),
            seq: id,
        }
    }

    fn archivo(n: u32) -> [u8; 16] {
        let mut v = [0u8; 16];
        v[..4].copy_from_slice(&n.to_be_bytes());
        v
    }

    fn vigilante(numero: u32) -> Vigilante {
        Vigilante {
            numero,
            rafaga_ms: 300_000,
            ultima: 0,
            cuentas: Origen::TODOS
                .into_iter()
                .map(|o| (o, Cuenta::default()))
                .collect(),
        }
    }

    fn sumar(v: &mut Vigilante, id: i64, ts: i64, x: Vec<Tocado>) {
        v.cuentas
            .get_mut(&Origen::Disco)
            .unwrap()
            .sumar(&fila(id, ts), x);
    }

    fn periodo(g: Option<Guardar>) -> Option<Periodo> {
        match g {
            Some(Guardar::Nuevo { periodo, .. }) => Some(periodo),
            _ => None,
        }
    }

    #[test]
    fn salta_con_mas_de_cien_en_cinco_minutos_y_no_con_cien() {
        let mut v = vigilante(100);
        for i in 0..100u32 {
            sumar(
                &mut v,
                i64::from(i) + 1,
                1_000 + i64::from(i),
                vec![(archivo(i), Tipo::Eliminado, 1)],
            );
        }
        assert_eq!(v.evaluar(Origen::Disco), None, "cien justos");
        // El mismo archivo otra vez no suma.
        sumar(&mut v, 101, 2_000, vec![(archivo(3), Tipo::Modificado, 1)]);
        assert_eq!(v.evaluar(Origen::Disco), None);
        sumar(
            &mut v,
            102,
            2_001,
            vec![(archivo(500), Tipo::Modificado, 1)],
        );
        match v.evaluar(Origen::Disco) {
            Some(Guardar::Nuevo {
                periodo,
                desde,
                hasta,
                contado,
                eliminados,
                modificados,
                ..
            }) => {
                assert_eq!(periodo, Periodo::Rafaga);
                assert_eq!((desde, hasta), ((1_000, 1, 1), (2_001, 102)));
                assert_eq!((contado, eliminados, modificados), (101, 99, 2));
            }
            otro => panic!("{otro:?}"),
        }
        assert_eq!(v.evaluar(Origen::Interfaz), None, "cada origen, lo suyo");
    }

    #[test]
    fn lo_repartido_no_es_una_rafaga_pero_cuenta_para_el_dia_y_la_semana() {
        // Uno cada 4 s: 75 en 5 minutos.
        let mut v = vigilante(100);
        let mut salto = None;
        for i in 0..600u32 {
            sumar(
                &mut v,
                i64::from(i) + 1,
                i64::from(i) * 4_000,
                vec![(archivo(i), Tipo::Modificado, 1)],
            );
            if let Some(p) = periodo(v.evaluar(Origen::Disco)) {
                salto = Some((i + 1, p));
                break;
            }
        }
        assert_eq!(salto, Some((501, Periodo::Dia)), "más de 5 × 100 en un día");
        // 300 al día: ni ráfaga ni día; a la semana, más de 2 000.
        let mut v = vigilante(100);
        let mut salto = None;
        for i in 0..3_000u32 {
            let (dia, n) = (i64::from(i / 300), i64::from(i % 300));
            sumar(
                &mut v,
                i64::from(i) + 1,
                dia * DIA + n * 200_000,
                vec![(archivo(i), Tipo::Modificado, 1)],
            );
            if let Some(p) = periodo(v.evaluar(Origen::Disco)) {
                salto = Some((i + 1, p));
                break;
            }
        }
        assert_eq!(salto, Some((2_001, Periodo::Semana)));
    }

    #[test]
    fn lo_cifrado_cuenta_por_diez() {
        let mut v = vigilante(100);
        for i in 0..11u32 {
            assert_eq!(periodo(v.evaluar(Origen::Disco)), None);
            sumar(
                &mut v,
                i64::from(i) + 1,
                1_000,
                vec![(archivo(i), Tipo::Modificado, PESO_TIPO)],
            );
        }
        assert_eq!(periodo(v.evaluar(Origen::Disco)), Some(Periodo::Rafaga));
    }

    #[test]
    fn la_extension_se_mira_en_el_nombre() {
        for (r, x) in [
            ("a/b.TXT", "txt"),
            ("a.b/c", ""),
            (".gitignore", ""),
            ("a.tar.gz", "gz"),
        ] {
            assert_eq!(extension(r), x, "{r}");
        }
    }
}
