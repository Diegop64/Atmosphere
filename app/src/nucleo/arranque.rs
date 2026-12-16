//! Lo que cambió con la app cerrada (ARQ 6.5; set H de la fase 1, HU-1.21; TT-0.04).
//!
//! Al abrir la app, antes de la lectura completa, se intenta el **diario USN** de NTFS: si el
//! disco lo tiene activado y la marca guardada sigue dentro, trae por identificador lo que se
//! creó, cambió, renombró o borró desde la marca, sin administrador
//! (`FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`) y sin los nombres. Con los identificadores de la
//! lista (`disk_state.fs_id`) se sabe qué archivos mirar; lo nuevo se busca en la carpeta que
//! lo contiene. Después, la lectura completa igualmente: es la red de seguridad (decisión
//! del usuario, 2026-12-16).
//!
//! Aquí está la parte que no habla con Windows, para probarla en cualquier sistema.

use std::collections::{BTreeSet, HashMap, HashSet};

use atmosphere_platform::usn::Cambio;

/// Motivo del diario: nombre nuevo de un renombrado.
const NOMBRE_NUEVO: u32 = 0x0000_2000;

/// Qué hay que mirar por lo que dice el diario.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PorMirar {
    /// Rutas de la lista que el diario dice que cambiaron (archivos y carpetas).
    pub rutas: BTreeSet<String>,
    /// Carpetas de la lista donde apareció algo que no está en ella: se mira lo que tienen
    /// dentro (sin bajar; lo de una carpeta nueva se lee entero al encontrarla).
    pub carpetas: BTreeSet<String>,
}

impl PorMirar {
    /// Si no hay nada que mirar.
    #[cfg(test)]
    pub fn vacio(&self) -> bool {
        self.rutas.is_empty() && self.carpetas.is_empty()
    }
}

/// Convierte los cambios del diario (de todo el volumen, en orden de USN) en lo que hay que
/// mirar de la carpeta compartida. `conocidos`: (`fs_id`, ruta, si es carpeta) de cada
/// entrada de la lista, con la raíz como `""`. Lo que no cuelga de la carpeta se descarta.
pub fn que_mirar(cambios: &[Cambio], conocidos: &[(u64, String, bool)]) -> PorMirar {
    let mapa: HashMap<u64, (&str, bool)> = conocidos
        .iter()
        .map(|(id, ruta, carpeta)| (*id, (ruta.as_str(), *carpeta)))
        .collect();
    // Carpetas creadas dentro con la app cerrada: lo de dentro se lee al encontrarlas.
    let mut nuevas: HashSet<u64> = HashSet::new();
    let mut m = PorMirar::default();
    for c in cambios {
        if nuevas.contains(&c.padre) {
            if c.es_carpeta {
                nuevas.insert(c.id);
            }
            continue;
        }
        let padre = mapa.get(&c.padre).filter(|(_, carpeta)| *carpeta);
        match mapa.get(&c.id) {
            Some((ruta, _)) => {
                if !ruta.is_empty() {
                    m.rutas.insert((*ruta).to_string());
                }
                // Renombrado o movido: el nombre nuevo se busca en su carpeta.
                if c.motivos & NOMBRE_NUEVO != 0 {
                    if let Some((p, _)) = padre {
                        m.carpetas.insert((*p).to_string());
                    }
                }
            }
            None => {
                if let Some((p, _)) = padre {
                    m.carpetas.insert((*p).to_string());
                    if c.es_carpeta {
                        nuevas.insert(c.id);
                    }
                }
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cambio(id: u64, padre: u64, motivos: u32, carpeta: bool) -> Cambio {
        Cambio {
            usn: 0,
            id,
            padre,
            nombre: String::new(),
            motivos,
            es_carpeta: carpeta,
        }
    }

    fn lista() -> Vec<(u64, String, bool)> {
        vec![
            (1, String::new(), true),
            (2, "docs".into(), true),
            (3, "docs/nota.txt".into(), false),
            (4, "borrar.txt".into(), false),
            (5, "docs/viejo.md".into(), false),
        ]
    }

    #[test]
    fn modificado_creado_y_borrado() {
        let c = [
            cambio(3, 2, 0x2 | 0x8000_0000, false), // nota.txt modificada
            cambio(40, 1, 0x100, false),            // archivo nuevo en la raíz
            cambio(4, 1, 0x200, false),             // borrar.txt borrado
            cambio(99, 77, 0x100, false),           // en otra carpeta del disco
        ];
        let m = que_mirar(&c, &lista());
        assert_eq!(
            m.rutas.iter().map(String::as_str).collect::<Vec<_>>(),
            ["borrar.txt", "docs/nota.txt"]
        );
        assert_eq!(
            m.carpetas.iter().map(String::as_str).collect::<Vec<_>>(),
            [""]
        );
    }

    #[test]
    fn carpeta_nueva_con_contenido_se_busca_una_vez_en_su_madre() {
        let c = [
            cambio(50, 2, 0x100, true),   // docs/nueva
            cambio(51, 50, 0x100, false), // docs/nueva/a.txt
            cambio(52, 50, 0x100, true),  // docs/nueva/sub
            cambio(53, 52, 0x100, false), // docs/nueva/sub/b.txt
        ];
        let m = que_mirar(&c, &lista());
        assert!(m.rutas.is_empty());
        assert_eq!(
            m.carpetas.iter().map(String::as_str).collect::<Vec<_>>(),
            ["docs"]
        );
    }

    #[test]
    fn renombrado_mira_el_nombre_viejo_y_la_carpeta_del_nuevo() {
        let c = [
            cambio(5, 2, 0x1000, false), // nombre viejo
            cambio(5, 1, 0x2000, false), // nombre nuevo, en la raíz
        ];
        let m = que_mirar(&c, &lista());
        assert_eq!(
            m.rutas.iter().map(String::as_str).collect::<Vec<_>>(),
            ["docs/viejo.md"]
        );
        assert_eq!(
            m.carpetas.iter().map(String::as_str).collect::<Vec<_>>(),
            [""]
        );
    }

    #[test]
    fn nada_de_la_carpeta_nada_que_mirar() {
        let c = [cambio(100, 200, 0x2, false), cambio(101, 200, 0x100, true)];
        assert!(que_mirar(&c, &lista()).vacio());
        assert!(que_mirar(&[], &lista()).vacio());
    }
}
