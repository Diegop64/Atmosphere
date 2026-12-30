//! Guardar lo preparado por la indexación (set C) sin que los demás esperen al disco
//! (HU-1.44, `D-94`).
//!
//! Forzar un paquete al disco puede tardar varios segundos mientras otro programa está
//! copiando miles de archivos. Por eso no lo hace el escritor. Un lote va en tres pasos:
//!
//! 1. El escritor lo escribe en los paquetes, de [`POR_VEZ`] en [`POR_VEZ`] archivos. Entre uno y
//!    otro atiende lo demás.
//! 2. Quien lo preparó fuerza los paquetes al disco, en su hilo.
//! 3. El escritor anota el índice, las versiones y el estado en una transacción.
//!
//! Entre medias está «en el aire»: escrito y sin que nada lo mencione. Si el proceso muere, al
//! abrir se recorta. Si llega algo que necesita los paquetes, el escritor lo termina antes él
//! mismo ([`Escritor::cerrar_escrito`]). El índice nunca va por delante de los paquetes.

use std::fs::File;

use super::*;
use crate::almacen::LoteApartado;

/// Archivos que se escriben de una vez.
const POR_VEZ: usize = 64;

/// Lo que se escribe en los paquetes entre dos esperas al disco.
const FORZAR_CADA: u64 = 2 * 1024 * 1024;

/// Fuerza al disco esos paquetes. Dice si ha podido con todos.
fn forzar(archivos: &[File]) -> bool {
    archivos
        .iter()
        .all(|f| crate::esperas::medir("preparar: forzar el paquete", || f.sync_data()).is_ok())
}

/// Una versión preparada, lista para anotar.
#[derive(Debug)]
struct Fila {
    file_id: [u8; 16],
    version_id: i64,
    huella: [u8; 32],
    tamano: i64,
    mtime_ns: i64,
    categoria: &'static str,
    mime: String,
    storage: &'static str,
}

/// Lo escrito en los paquetes y sin confirmar.
#[derive(Debug)]
pub(super) struct EnElAire {
    lote: LoteApartado,
    filas: Vec<Fila>,
    estados: Vec<([u8; 16], &'static str)>,
    /// El número de la última parte escrita: dice si lo que se forzó al disco es todo.
    ultima: u64,
}

/// Lo que se ha escrito con una parte.
pub(super) struct Escrito {
    hecho: HechoLote,
    /// Los paquetes que hay que forzar, con todo lo escrito hasta ahora.
    archivos: Vec<File>,
    ultima: u64,
}

impl HechoLote {
    fn sumar(&mut self, o: &Self) {
        self.archivos += o.archivos;
        self.textos += o.textos;
        self.enlaces += o.enlaces;
        self.enlaces_fallidos += o.enlaces_fallidos;
        self.sin_copia += o.sin_copia;
        self.sospechosos += o.sospechosos;
        self.con_problemas += o.con_problemas;
        self.cambiando += o.cambiando;
        self.bytes_en_paquetes += o.bytes_en_paquetes;
    }
}

impl Cola {
    /// Guarda lo preparado por la indexación (set C): bloques en los paquetes, enlaces
    /// duros en `whole\` y, en una transacción, el índice, las versiones completadas y el
    /// estado en disco. Bloquea hasta confirmarlo; el escritor no espera mientras.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, si la carpeta compartida no está en su sitio y algo falta, o
    /// los de SQLite y el almacén.
    pub fn guardar_indexados(&self, mut lote: Vec<Indexado>) -> Result<HechoLote, String> {
        if lote.iter().any(|x| matches!(x, Indexado::Ausente(_))) && !self.raiz_presente() {
            return Err(SIN_RAIZ.into());
        }
        let tx = self.tx.as_ref().ok_or("la cola está cerrada")?;
        let no_responde = |()| "el escritor del espacio no responde".to_string();
        let detenido = |_| "el escritor del espacio se detuvo".to_string();
        let mut hecho = HechoLote::default();
        let mut por_forzar = (Vec::new(), 0);
        let mut sin_forzar = 0;
        while !lote.is_empty() {
            let resto = lote.split_off(lote.len().min(POR_VEZ));
            let (respuesta, rx) = mpsc::channel();
            tx.send(Peticion::Indexados { lote, respuesta })
                .map_err(no_responde)?;
            let e = rx.recv().map_err(detenido)??;
            hecho.sumar(&e.hecho);
            // Poco y a menudo: mientras se fuerza un paquete, nadie más lo puede leer (`D-94`).
            sin_forzar += e.hecho.bytes_en_paquetes;
            if sin_forzar >= FORZAR_CADA {
                sin_forzar = 0;
                forzar(&e.archivos);
            }
            por_forzar = (e.archivos, e.ultima);
            lote = resto;
        }
        // Si falla aquí, lo intenta el escritor, que dice por qué.
        let (archivos, ultima) = por_forzar;
        let forzado = forzar(&archivos).then_some(ultima);
        drop(archivos);
        let (respuesta, rx) = mpsc::channel();
        tx.send(Peticion::ConfirmarIndexados { forzado, respuesta })
            .map_err(no_responde)?;
        rx.recv().map_err(detenido)??;
        Ok(hecho)
    }
}

impl Escritor {
    /// Escribe una parte en los paquetes. Lo que haya en el aire de partes anteriores sigue ahí.
    pub(super) fn escribir_indexados(
        &mut self,
        lote: Vec<Indexado>,
    ) -> Result<Escrito, ErrorAlmacen> {
        self.alm
            .conexion()
            .pragma_update(None, "synchronous", "NORMAL")?;
        let r = self.escribir(lote);
        self.alm
            .conexion()
            .pragma_update(None, "synchronous", "FULL")?;
        r
    }

    fn escribir(&mut self, lote: Vec<Indexado>) -> Result<Escrito, ErrorAlmacen> {
        let whole = self.alm.dir().join("whole");
        std::fs::create_dir_all(&whole)?;
        let mut h = HechoLote::default();
        let a_i64 = |x: u64| i64::try_from(x).unwrap_or(i64::MAX);
        // Qué contenidos ya están, y cómo (un documento con el mismo contenido que un texto
        // ya guardado por bloques no necesita enlace).
        let guardado_como =
            |conn: &rusqlite::Connection, hu: &[u8; 32]| -> rusqlite::Result<Option<String>> {
                conn.query_row(
                    "SELECT storage FROM contents WHERE content_hash = ?1",
                    params![&hu[..]],
                    |r| r.get(0),
                )
                .optional()
            };
        let mut existentes: HashMap<[u8; 32], Option<String>> = HashMap::new();
        for x in &lote {
            if let Indexado::Hecho {
                huella,
                guardar: Guardar::Enlace(_),
                ..
            } = x
            {
                let g = guardado_como(self.alm.conexion(), huella)?;
                existentes.insert(*huella, g);
            }
        }
        let mut a = match self.escrito.take() {
            Some(a) => a,
            None => EnElAire {
                lote: self.alm.lote().apartar(),
                filas: Vec::new(),
                estados: Vec::new(),
                ultima: 0,
            },
        };
        // Si algo falla de aquí en adelante, se suelta lo que había en el aire entero: los
        // paquetes se recortan y sus archivos siguen por preparar.
        let mut l = self.alm.retomar(a.lote);
        for x in lote {
            match x {
                Indexado::Hecho {
                    file_id,
                    version_id,
                    huella,
                    tamano,
                    mtime_ns,
                    deteccion,
                    guardar,
                } => {
                    let storage = match &guardar {
                        Guardar::Bloques(p) => {
                            let g = l.guardar_preparado(p)?;
                            h.bytes_en_paquetes += g.bytes_nuevos;
                            h.textos += 1;
                            "chunks"
                        }
                        Guardar::Enlace(ruta) => match existentes.get(&huella).cloned().flatten() {
                            Some(s) if s == "chunks" => {
                                h.enlaces += 1;
                                "chunks"
                            }
                            _ => {
                                let destino = whole.join(almacen::hex(&huella));
                                if destino.exists() || std::fs::hard_link(ruta, &destino).is_ok() {
                                    h.enlaces += 1;
                                    "whole"
                                } else {
                                    h.enlaces_fallidos += 1;
                                    "none"
                                }
                            }
                        },
                        Guardar::Nada => {
                            h.sin_copia += 1;
                            "none"
                        }
                    };
                    if deteccion.sospechoso {
                        h.sospechosos += 1;
                    }
                    h.archivos += 1;
                    a.filas.push(Fila {
                        file_id,
                        version_id,
                        huella,
                        tamano: a_i64(tamano),
                        mtime_ns,
                        categoria: deteccion.categoria.columna(),
                        mime: if deteccion.sospechoso {
                            format!("sospechoso:{}", deteccion.tipo)
                        } else {
                            deteccion.tipo.to_string()
                        },
                        storage,
                    });
                }
                Indexado::Ausente(id) => {
                    h.con_problemas += 1;
                    a.estados.push((id, "ausente"));
                }
                Indexado::EnUso(id) => {
                    h.con_problemas += 1;
                    a.estados.push((id, "en_uso"));
                }
                Indexado::Error(_, _) => h.con_problemas += 1,
                Indexado::Cambiando(_) => h.cambiando += 1,
            }
        }
        let archivos = l.archivos()?;
        a.lote = l.apartar();
        self.escritos += 1;
        a.ultima = self.escritos;
        let ultima = a.ultima;
        self.escrito = Some(a);
        Ok(Escrito {
            hecho: h,
            archivos,
            ultima,
        })
    }

    /// Anota lo que hay en el aire. Si ya lo terminó [`Escritor::cerrar_escrito`], dice cómo fue.
    pub(super) fn confirmar_indexados(&mut self, forzado: Option<u64>) -> Result<(), String> {
        if let Some(e) = self.fallo_escrito.take() {
            return Err(e);
        }
        let Some(a) = self.escrito.take() else {
            return Ok(());
        };
        let normal = |e: &mut Self, m: &str| {
            e.alm
                .conexion()
                .pragma_update(None, "synchronous", m)
                .map_err(|x| x.to_string())
        };
        normal(self, "NORMAL")?;
        let r = self.anotar_indexados(a, forzado).map_err(|e| e.to_string());
        normal(self, "FULL")?;
        r
    }

    /// Termina lo que haya en el aire, porque va a hacer falta escribir en los paquetes.
    pub(super) fn cerrar_escrito(&mut self) {
        if self.escrito.is_some() {
            if let Err(e) = self.confirmar_indexados(None) {
                self.fallo_escrito = Some(e);
            }
        }
    }

    fn anotar_indexados(&mut self, a: EnElAire, forzado: Option<u64>) -> Result<(), ErrorAlmacen> {
        let ahora = ahora_ms();
        let l = self.alm.retomar(a.lote);
        let anotar = |tx: &rusqlite::Transaction<'_>| -> Result<(), ErrorAlmacen> {
            let mut ver = tx.prepare_cached(
                "UPDATE versions SET content_hash = ?2, size = ?3, category = ?4, storage = ?5,
                        mime = ?6
                  WHERE version_id = ?1",
            )?;
            let mut ent = tx.prepare_cached(
                "INSERT OR IGNORE INTO contents
                     (content_hash, size, storage, chunk_count, manifest, stored_at)
                 VALUES (?1, ?2, 'whole', 0, NULL, ?3)",
            )?;
            let mut dis = tx.prepare_cached(
                "UPDATE disk_state SET status = 'ok', size = ?2, mtime_ns = ?3, checked_at = ?4
                  WHERE file_id = ?1",
            )?;
            for f in &a.filas {
                ver.execute(params![
                    f.version_id,
                    &f.huella[..],
                    f.tamano,
                    f.categoria,
                    f.storage,
                    f.mime
                ])?;
                if f.storage == "whole" {
                    ent.execute(params![&f.huella[..], f.tamano, ahora])?;
                }
                dis.execute(params![&f.file_id[..], f.tamano, f.mtime_ns, ahora])?;
            }
            let mut est = tx.prepare_cached(
                "UPDATE disk_state SET status = ?2, checked_at = ?3 WHERE file_id = ?1",
            )?;
            for (id, s) in &a.estados {
                est.execute(params![&id[..], s, ahora])?;
            }
            Ok(())
        };
        if forzado == Some(a.ultima) {
            l.confirmar_sincronizado(anotar)
        } else {
            l.confirmar_con(anotar)
        }
    }
}
