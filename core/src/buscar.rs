//! Buscar por nombre (HU-1.45; ARQ 6.14, `D-49`, `D-95`).
//!
//! Se escriben una o varias palabras y salen los archivos y carpetas cuyo nombre las tiene
//! todas, en cualquier orden, sin distinguir mayúsculas ni tildes. Se busca en una carpeta y
//! en todo lo que tiene dentro; no en la papelera, ni en lo que excluyen las reglas, ni dentro
//! del contenido.
//!
//! **La eñe no es una ene con tilde.** Quien escribe «ano» encuentra también «año» (puede que
//! su teclado no tenga eñe), pero quien escribe «año» no quiere ver «ano».
//!
//! Se recorre la lista entera comparando los nombres: con 100 000 elementos son decenas de
//! milisegundos y no hace falta un índice que mantener en cada cambio.

use std::borrow::Cow;
use std::collections::HashMap;

use rusqlite::{params, OptionalExtension};
use unicode_normalization::char::{decompose_canonical, is_combining_mark};

use crate::espacio::{Elemento, ErrorEspacio, Lector};
use crate::nombres;

/// Más de lo que cabe en un nombre no puede estar en ninguno.
const MAX_LETRAS: usize = 255;

/// Quita las tildes de una clave de nombre (ya plegada y en NFC). La eñe se queda.
fn sin_tildes(clave: &str) -> Cow<'_, str> {
    if clave.is_ascii() {
        return Cow::Borrowed(clave);
    }
    let mut out = String::with_capacity(clave.len());
    for c in clave.chars() {
        // Casi todo es ASCII; lo demás se descompone letra a letra.
        if c.is_ascii() || c == 'ñ' {
            out.push(c);
        } else {
            decompose_canonical(c, |d| {
                if !is_combining_mark(d) {
                    out.push(d);
                }
            });
        }
    }
    Cow::Owned(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Palabra {
    texto: String,
    /// Tiene una eñe escrita: solo vale otra eñe.
    con_ene: bool,
}

/// Lo que se busca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consulta {
    palabras: Vec<Palabra>,
    /// Todo seguido, para ordenar: lo que empieza justo así va delante.
    seguido: String,
}

impl Consulta {
    /// `None` si no hay nada que buscar.
    pub fn nueva(texto: &str) -> Option<Self> {
        let texto: String = texto.chars().take(MAX_LETRAS).collect();
        let clave = nombres::clave(&texto);
        let clave = sin_tildes(&clave);
        let mut palabras: Vec<Palabra> = Vec::new();
        for p in clave.split_whitespace() {
            if !palabras.iter().any(|x| x.texto == p) {
                palabras.push(Palabra {
                    texto: p.to_string(),
                    con_ene: p.contains('ñ'),
                });
            }
        }
        if palabras.is_empty() {
            return None;
        }
        Some(Self {
            palabras,
            seguido: clave.split_whitespace().collect::<Vec<_>>().join(" "),
        })
    }

    /// Lo parecido que es un nombre (su `name_key`) a lo buscado: menos es más parecido.
    /// `None` si no tiene todas las palabras.
    fn parecido(&self, name_key: &str) -> Option<u8> {
        let con = sin_tildes(name_key);
        let sin: Cow<'_, str> = if con.contains('ñ') {
            Cow::Owned(con.replace('ñ', "n"))
        } else {
            Cow::Borrowed(&con)
        };
        let en = |p: &Palabra| if p.con_ene { &con } else { &sin };
        if !self
            .palabras
            .iter()
            .all(|p| en(p).contains(p.texto.as_str()))
        {
            return None;
        }
        let igual = if self.seguido.contains('ñ') {
            &con
        } else {
            &sin
        };
        if let Some(resto) = igual.strip_prefix(self.seguido.as_str()) {
            // El nombre entero, con o sin su extensión.
            let entero = resto.is_empty() || (resto.starts_with('.') && !resto[1..].contains('.'));
            return Some(if entero { 0 } else { 1 });
        }
        let empieza = |p: &Palabra| {
            let n = en(p);
            n.match_indices(p.texto.as_str()).any(|(i, _)| {
                n[..i]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric())
            })
        };
        Some(if self.palabras.iter().all(empieza) {
            2
        } else {
            3
        })
    }

    /// Si un nombre tiene todas las palabras.
    pub fn casa(&self, nombre: &str) -> bool {
        self.parecido(&nombres::clave(nombre)).is_some()
    }
}

/// Un elemento encontrado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encontrado {
    /// El elemento, como en la lista de su carpeta.
    pub elemento: Elemento,
    /// La carpeta donde está.
    pub carpeta: [u8; 16],
    /// Las carpetas hasta ella desde la raíz, separadas por «/»; vacía en la raíz.
    pub ubicacion: String,
}

/// Una página de resultados.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resultado {
    /// Los de esta página: primero lo más parecido.
    pub encontrados: Vec<Encontrado>,
    /// Cuántos hay en total.
    pub total: u64,
}

/// Lo que se sabe de una carpeta mientras se busca.
#[derive(Debug, Clone, Default)]
struct Sitio {
    /// Está en la carpeta donde se busca, y no en la papelera.
    vale: bool,
    ubicacion: String,
}

struct Arbol<'a> {
    lector: &'a Lector,
    donde: [u8; 16],
    sitios: HashMap<[u8; 16], Sitio>,
}

impl Arbol<'_> {
    /// Sube desde `carpeta` hasta algo ya sabido o la raíz, y lo recuerda.
    fn sitio(&mut self, carpeta: [u8; 16]) -> Result<Sitio, ErrorEspacio> {
        type Fila = (Option<[u8; 16]>, String, bool);
        let mut subida: Vec<([u8; 16], Fila)> = Vec::new();
        let mut actual = carpeta;
        let mut s = loop {
            if let Some(s) = self.sitios.get(&actual) {
                break s.clone();
            }
            let fila: Option<Fila> = self
                .lector
                .conexion()
                .prepare_cached(
                    "SELECT parent_id, name, deleted = 0 AND excluded = 0
                       FROM entries WHERE file_id = ?1",
                )?
                .query_row(params![&actual[..]], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .optional()?;
            let Some(fila) = fila else {
                break Sitio::default();
            };
            let padre = fila.0;
            subida.push((actual, fila));
            match padre {
                Some(p) if subida.len() <= 4096 => actual = p,
                // La raíz no tiene nada encima.
                Some(_) => break Sitio::default(),
                None => break Sitio::default(),
            }
        };
        // De arriba abajo.
        for (id, (padre, nombre, viva)) in subida.into_iter().rev() {
            s = Sitio {
                vale: viva && (s.vale || id == self.donde),
                ubicacion: match (padre, s.ubicacion.as_str()) {
                    (None, _) => String::new(),
                    (Some(_), "") => nombre,
                    (Some(_), arriba) => format!("{arriba}/{nombre}"),
                },
            };
            self.sitios.insert(id, s.clone());
        }
        Ok(s)
    }
}

/// Busca en `carpeta` y en todo lo que tiene dentro (ella no cuenta).
pub(crate) fn buscar(
    lector: &Lector,
    carpeta: &[u8; 16],
    consulta: &Consulta,
    desde: u64,
    cuantos: u64,
) -> Result<Resultado, ErrorEspacio> {
    let mut arbol = Arbol {
        lector,
        donde: *carpeta,
        sitios: HashMap::new(),
    };
    // Lo buscado está vivo y dentro: si no, no hay nada que mirar. Una carpeta de encima en la
    // papelera la esconde también.
    let mut st = lector.conexion().prepare_cached(
        "SELECT file_id, parent_id, name_key FROM entries
          WHERE deleted = 0 AND excluded = 0 AND parent_id IS NOT NULL",
    )?;
    let mut filas = st.query([])?;
    let mut casan: Vec<(u8, String, [u8; 16], [u8; 16])> = Vec::new();
    while let Some(f) = filas.next()? {
        let clave = f.get_ref(2)?.as_str().map_err(rusqlite::Error::from)?;
        let Some(parecido) = consulta.parecido(clave) else {
            continue;
        };
        let clave = clave.to_string();
        let padre: [u8; 16] = f.get(1)?;
        if arbol.sitio(padre)?.vale {
            casan.push((parecido, clave, f.get(0)?, padre));
        }
    }
    drop(filas);
    let total = casan.len() as u64;
    let orden = |a: &(u8, String, [u8; 16], [u8; 16]), b: &(u8, String, [u8; 16], [u8; 16])| {
        (a.0, &a.1, &arbol.sitios[&a.3].ubicacion, &a.2).cmp(&(
            b.0,
            &b.1,
            &arbol.sitios[&b.3].ubicacion,
            &b.2,
        ))
    };
    let desde = usize::try_from(desde).unwrap_or(usize::MAX);
    let hasta = desde.saturating_add(usize::try_from(cuantos).unwrap_or(usize::MAX));
    // Con miles, ordenar solo lo que se va a enseñar.
    if hasta < casan.len() {
        casan.select_nth_unstable_by(hasta, orden);
        casan.truncate(hasta);
    }
    casan.sort_unstable_by(orden);
    let mut encontrados = Vec::new();
    for (_, _, id, padre) in casan.into_iter().skip(desde) {
        let Some(elemento) = lector.elemento(&id)? else {
            continue;
        };
        encontrados.push(Encontrado {
            elemento,
            carpeta: padre,
            ubicacion: arbol.sitios[&padre].ubicacion.clone(),
        });
    }
    Ok(Resultado { encontrados, total })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn casa(texto: &str, nombre: &str) -> bool {
        Consulta::nueva(texto).unwrap().casa(nombre)
    }

    #[test]
    fn hu145_sin_mayusculas_ni_tildes_y_en_cualquier_orden() {
        for (texto, nombre) in [
            ("informe", "Informe Final.docx"),
            ("INFORME", "informe.md"),
            ("arbol", "Árbol genealógico.pdf"),
            ("Árbol", "arbol.txt"),
            ("informe 2026", "2026 - Informe final.docx"),
            ("  2026   inf ", "informe_2026.txt"),
            ("strasse", "Straße.txt"),
            ("cafe", "Cafe\u{301}.txt"),
            ("CAFÉ", "cafe\u{301}s.txt"),
            (".jpg", "viaje.JPG"),
            ("日本", "日本語.txt"),
            ("100%", "al 100%_real.txt"),
            ("ano", "Año nuevo.txt"),
            ("ano", "AN\u{303}O.txt"),
            ("año", "AÑO.txt"),
            ("pingu", "Pingüino.png"),
        ] {
            assert!(casa(texto, nombre), "«{texto}» en «{nombre}»");
        }
        for (texto, nombre) in [
            ("informe 2025", "informe 2026.txt"),
            ("año", "ano.txt"),
            ("_", "informe.txt"),
            ("%", "informe.txt"),
            ("informes", "informe.txt"),
        ] {
            assert!(!casa(texto, nombre), "«{texto}» no está en «{nombre}»");
        }
        for nada in ["", "   ", "\t\n"] {
            assert_eq!(Consulta::nueva(nada), None);
        }
        // Solo una tilde suelta: no hay nada que buscar.
        assert_eq!(Consulta::nueva("\u{301}"), None);
        assert!(Consulta::nueva(&"ñ".repeat(10_000)).is_some());
    }

    #[test]
    fn hu145_lo_mas_parecido_delante() {
        let c = Consulta::nueva("plan").unwrap();
        let p = |n: &str| c.parecido(&nombres::clave(n));
        assert_eq!(p("Plan.md"), Some(0));
        assert_eq!(p("plan"), Some(0));
        assert_eq!(p("Planos.pdf"), Some(1));
        assert_eq!(p("Plan 2026.md"), Some(1));
        assert_eq!(p("El plan.md"), Some(2));
        assert_eq!(p("aeroplano.jpg"), Some(3));
        assert_eq!(p("nada"), None);
    }
}
