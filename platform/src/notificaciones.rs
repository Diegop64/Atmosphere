//! Notificaciones del sistema (V-15-E07, `D-95`; set R, HU-1.46).
//!
//! - **Windows.** Las del centro de notificaciones (`ToastNotificationManager`). Una app sin
//!   instalador no tiene nombre para Windows, así que se apunta uno en el registro del usuario
//!   (`HKCU\\Software\\Classes\\AppUserModelId\\<nombre>`), que es lo que piden para las apps
//!   sin empaquetar. No hace falta administrador. Si quien usa el equipo las tiene apagadas,
//!   no salen y [`Avisador::permitidas`] lo dice: Atmosphere no cambia ese ajuste.
//! - **macOS.** Pendiente: el sistema solo las admite de una app empaquetada y firmada.
//! - **Linux** (solo pruebas): no hay. En depuración, con [`VARIABLE_AVISOS`], se escriben en
//!   un archivo, para probar lo que pasa antes y después sin Windows.
//!
//! El texto va siempre como texto (nodos del XML), nunca pegado dentro del XML: un archivo
//! puede llamarse `<action>`.

use std::io;

/// Con quién salen las notificaciones de la app.
pub const NOMBRE: &str = "app.atmosphere.desktop";

/// Solo fuera de Windows y en depuración: el archivo donde se escriben en vez de enseñarse.
/// Escribir el nombre de un botón en el mismo nombre con `.pulsa` es pulsarlo.
pub const VARIABLE_AVISOS: &str = "ATMOSPHERE_AVISOS";

/// Un botón de una notificación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Boton {
    /// Lo que recibe quien la enseñó al pulsarlo.
    pub nombre: &'static str,
    /// Lo que se lee.
    pub texto: &'static str,
}

/// Lo que se llama al pulsar una notificación: con el nombre del botón, o vacío si se ha
/// pulsado fuera de ellos.
pub type AlPulsar = Box<dyn Fn(&str) + Send + Sync>;

/// Quien enseña las notificaciones. Guarda las que ha enseñado: en Windows, el clic en una solo
/// llega mientras exista.
#[derive(Debug)]
pub struct Avisador(so::Avisador);

impl Avisador {
    /// `id`, el nombre interno ([`NOMBRE`]); `visible`, el que se lee en la notificación.
    ///
    /// # Errors
    ///
    /// Los del sistema; `Unsupported` donde todavía no hay.
    pub fn nuevo(id: &str, visible: &str) -> io::Result<Self> {
        so::Avisador::nuevo(id, visible).map(Self)
    }

    /// Si el sistema las enseña: quien usa el equipo puede tenerlas apagadas.
    pub fn permitidas(&self) -> bool {
        self.0.permitidas()
    }

    /// Enseña una. `al_pulsar` se llama desde otro hilo si se pulsa. `etiqueta` (hasta 64
    /// letras): otra con la misma la sustituye.
    ///
    /// # Errors
    ///
    /// Los del sistema.
    pub fn mostrar(
        &mut self,
        etiqueta: &str,
        titulo: &str,
        texto: &str,
        al_pulsar: Box<dyn Fn() + Send + Sync>,
    ) -> io::Result<()> {
        let corta: String = etiqueta.chars().take(64).collect();
        self.0
            .mostrar(&corta, titulo, texto, &[], Box::new(move |_| al_pulsar()))
    }

    /// Como [`Avisador::mostrar`], con botones. Se queda en la pantalla hasta que se contesta
    /// o se quita con [`Avisador::quitar`]: es para lo que pide una respuesta.
    ///
    /// # Errors
    ///
    /// Los del sistema.
    pub fn preguntar(
        &mut self,
        etiqueta: &str,
        titulo: &str,
        texto: &str,
        botones: &[Boton],
        al_pulsar: AlPulsar,
    ) -> io::Result<()> {
        let corta: String = etiqueta.chars().take(64).collect();
        self.0.mostrar(&corta, titulo, texto, botones, al_pulsar)
    }

    /// Quita una, esté en la pantalla o en el centro de notificaciones. Si ya no está, nada.
    pub fn quitar(&mut self, etiqueta: &str) {
        let corta: String = etiqueta.chars().take(64).collect();
        self.0.quitar(&corta);
    }

    /// Las que siguen en el centro de notificaciones: título y texto.
    ///
    /// # Errors
    ///
    /// Los del sistema.
    pub fn en_el_centro(&self) -> io::Result<Vec<(String, String)>> {
        self.0.en_el_centro()
    }

    /// Quita del centro las de esta app.
    ///
    /// # Errors
    ///
    /// Los del sistema.
    pub fn quitar_todas(&mut self) -> io::Result<()> {
        self.0.quitar_todas()
    }
}

/// Quita del registro el nombre apuntado por [`Avisador::nuevo`]. Para las pruebas, que usan
/// el suyo.
///
/// # Errors
///
/// Los del sistema.
pub fn olvidar(id: &str) -> io::Result<()> {
    so::olvidar(id)
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod so {
    use std::io;

    use super::{AlPulsar, Boton};
    use windows::core::{IInspectable, Interface, HSTRING};
    use windows::Data::Xml::Dom::{IXmlNode, XmlDocument};
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::{
        NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
        ToastNotifier, ToastTemplateType,
    };
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    /// Las que se guardan para poder responder a su clic.
    const GUARDADAS: usize = 20;

    pub(super) struct Avisador {
        id: HSTRING,
        notificador: ToastNotifier,
        guardadas: Vec<(String, ToastNotification)>,
    }

    impl std::fmt::Debug for Avisador {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("Avisador")
                .field("id", &self.id)
                .finish_non_exhaustive()
        }
    }

    fn error(e: &windows::core::Error) -> io::Error {
        io::Error::other(e.to_string())
    }

    fn ancho(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn clave(id: &str) -> io::Result<Vec<u16>> {
        // Va dentro de una ruta del registro.
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "nombre no válido para las notificaciones",
            ));
        }
        Ok(ancho(&format!(r"Software\Classes\AppUserModelId\{id}")))
    }

    fn registrar(id: &str, visible: &str) -> io::Result<()> {
        let clave = clave(id)?;
        let nombre = ancho("DisplayName");
        let valor = ancho(visible);
        let mut h: HKEY = std::ptr::null_mut();
        // SEGURIDAD: textos acabados en cero que viven durante las llamadas; el tamaño del
        // valor es el suyo en bytes, con el cero; la clave se cierra aquí si se abrió.
        let r = unsafe {
            let r = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                clave.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut h,
                std::ptr::null_mut(),
            );
            if r != ERROR_SUCCESS {
                r
            } else {
                let r = RegSetValueExW(
                    h,
                    nombre.as_ptr(),
                    0,
                    REG_SZ,
                    valor.as_ptr().cast(),
                    u32::try_from(valor.len() * 2).unwrap_or(0),
                );
                RegCloseKey(h);
                r
            }
        };
        if r == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(r.cast_signed()))
        }
    }

    pub(super) fn olvidar(id: &str) -> io::Result<()> {
        let clave = clave(id)?;
        // SEGURIDAD: texto acabado en cero. `clave` no deja un nombre vacío: nunca es la rama
        // entera.
        let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, clave.as_ptr()) };
        if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(r.cast_signed()))
        }
    }

    fn documento(
        titulo: &str,
        texto: &str,
        botones: &[Boton],
    ) -> windows::core::Result<XmlDocument> {
        let xml = ToastNotificationManager::GetTemplateContent(ToastTemplateType::ToastText02)?;
        let huecos = xml.GetElementsByTagName(&HSTRING::from("text"))?;
        for (i, t) in (0u32..).zip([titulo, texto]) {
            let nodo: IXmlNode = xml.CreateTextNode(&HSTRING::from(t))?.cast()?;
            huecos.Item(i)?.AppendChild(&nodo)?;
        }
        if !botones.is_empty() {
            let poner = |e: &windows::Data::Xml::Dom::XmlElement, k: &str, v: &str| {
                e.SetAttribute(&HSTRING::from(k), &HSTRING::from(v))
            };
            // Los botones son de las notificaciones de ahora, no de las plantillas antiguas.
            let cuerpo = xml
                .GetElementsByTagName(&HSTRING::from("binding"))?
                .Item(0)?
                .cast()?;
            poner(&cuerpo, "template", "ToastGeneric")?;
            let raiz = xml.DocumentElement()?;
            // Se queda en la pantalla: quien la espera puede no estar delante.
            poner(&raiz, "scenario", "reminder")?;
            let acciones = xml.CreateElement(&HSTRING::from("actions"))?;
            for b in botones {
                let accion = xml.CreateElement(&HSTRING::from("action"))?;
                poner(&accion, "content", b.texto)?;
                poner(&accion, "arguments", b.nombre)?;
                poner(&accion, "activationType", "foreground")?;
                acciones.AppendChild(&accion)?;
            }
            raiz.AppendChild(&acciones)?;
        }
        Ok(xml)
    }

    impl Avisador {
        pub(super) fn nuevo(id: &str, visible: &str) -> io::Result<Self> {
            registrar(id, visible)?;
            let id = HSTRING::from(id);
            let notificador =
                ToastNotificationManager::CreateToastNotifierWithId(&id).map_err(|e| error(&e))?;
            Ok(Self {
                id,
                notificador,
                guardadas: Vec::new(),
            })
        }

        pub(super) fn permitidas(&self) -> bool {
            // Un error no es que estén apagadas: Windows puede no conocer todavía a una app sin
            // instalador que no ha enseñado ninguna. Si no se puede, lo dirá `mostrar`.
            self.notificador
                .Setting()
                .map_or(true, |s| s == NotificationSetting::Enabled)
        }

        pub(super) fn mostrar(
            &mut self,
            etiqueta: &str,
            titulo: &str,
            texto: &str,
            botones: &[Boton],
            al_pulsar: AlPulsar,
        ) -> io::Result<()> {
            let hacer = || -> windows::core::Result<ToastNotification> {
                let xml = documento(titulo, texto, botones)?;
                let t = ToastNotification::CreateToastNotification(&xml)?;
                t.SetTag(&HSTRING::from(etiqueta))?;
                t.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
                    move |_, x| {
                        // Qué botón: lo que se puso en `arguments`.
                        let cual = x
                            .as_ref()
                            .and_then(|x| x.cast::<ToastActivatedEventArgs>().ok())
                            .and_then(|x| x.Arguments().ok())
                            .map(|x| x.to_string())
                            .unwrap_or_default();
                        al_pulsar(&cual);
                        Ok(())
                    },
                ))?;
                self.notificador.Show(&t)?;
                Ok(t)
            };
            let t = hacer().map_err(|e| error(&e))?;
            if self.guardadas.len() >= GUARDADAS {
                self.guardadas.remove(0);
            }
            self.guardadas.push((etiqueta.to_string(), t));
            Ok(())
        }

        pub(super) fn quitar(&mut self, etiqueta: &str) {
            // `Hide` la quita de la pantalla y del centro.
            self.guardadas.retain(|(e, t)| {
                if e == etiqueta {
                    let _ = self.notificador.Hide(t);
                }
                e != etiqueta
            });
        }

        pub(super) fn en_el_centro(&self) -> io::Result<Vec<(String, String)>> {
            let leer = || -> windows::core::Result<Vec<(String, String)>> {
                let mut v = Vec::new();
                for t in ToastNotificationManager::History()?.GetHistoryWithId(&self.id)? {
                    let textos = t.Content()?.GetElementsByTagName(&HSTRING::from("text"))?;
                    let de = |i: u32| {
                        textos
                            .Item(i)
                            .and_then(|n| n.InnerText())
                            .map(|s| s.to_string())
                            .unwrap_or_default()
                    };
                    v.push((de(0), de(1)));
                }
                Ok(v)
            };
            leer().map_err(|e| error(&e))
        }

        pub(super) fn quitar_todas(&mut self) -> io::Result<()> {
            self.guardadas.clear();
            ToastNotificationManager::History()
                .and_then(|h| h.ClearWithId(&self.id))
                .map_err(|e| error(&e))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn el_texto_va_como_texto() {
            let xml = documento("<action>&", "uno \"dos\" <tres/>", &[]).unwrap();
            let s = xml.GetXml().unwrap().to_string();
            assert!(s.contains("&lt;action&gt;&amp;"), "{s}");
            assert!(!s.contains("<tres"), "{s}");
            assert!(!s.contains("<actions"), "{s}");
        }

        /// A-41: los dos botones, cada uno con su nombre, y se queda hasta que se contesta.
        #[test]
        fn hu149_los_botones() {
            let botones = [
                Boton {
                    nombre: "seguir",
                    texto: "Seguir abierta",
                },
                Boton {
                    nombre: "cerrar",
                    texto: "Cerrar ahora",
                },
            ];
            let s = documento("uno", "dos", &botones).unwrap().GetXml().unwrap();
            let s = s.to_string();
            assert!(s.contains("scenario=\"reminder\""), "{s}");
            assert!(s.contains("template=\"ToastGeneric\""), "{s}");
            assert_eq!(s.matches("<action ").count(), 2, "{s}");
            for b in botones {
                assert!(s.contains(&format!("content=\"{}\"", b.texto)), "{s}");
                assert!(s.contains(&format!("arguments=\"{}\"", b.nombre)), "{s}");
            }
        }
    }
}

#[cfg(not(windows))]
mod so {
    use std::io;
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::Duration;

    use super::{AlPulsar, Boton, VARIABLE_AVISOS};

    /// Las escribe en un archivo: una línea por cada una que se enseña o se quita.
    #[derive(Debug)]
    pub(super) struct Avisador {
        archivo: PathBuf,
    }

    pub(super) fn olvidar(_id: &str) -> io::Result<()> {
        Ok(())
    }

    impl Avisador {
        pub(super) fn nuevo(_id: &str, _visible: &str) -> io::Result<Self> {
            cfg!(debug_assertions)
                .then(|| std::env::var_os(VARIABLE_AVISOS))
                .flatten()
                .map(|a| Self { archivo: a.into() })
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::Unsupported,
                        "este sistema no tiene notificaciones de Atmosphere todavía",
                    )
                })
        }

        fn escribir(&self, que: &[&str]) -> io::Result<()> {
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.archivo)?;
            writeln!(f, "{}", que.join("\t"))
        }

        // Como si se apagaran en el sistema: el mismo nombre con `.apagadas`.
        pub(super) fn permitidas(&self) -> bool {
            !self.archivo.with_extension("apagadas").exists()
        }

        pub(super) fn mostrar(
            &mut self,
            etiqueta: &str,
            titulo: &str,
            texto: &str,
            botones: &[Boton],
            al_pulsar: AlPulsar,
        ) -> io::Result<()> {
            let b: Vec<&str> = botones.iter().map(|b| b.texto).collect();
            self.escribir(&["sale", etiqueta, titulo, texto, &b.join("|")])?;
            if botones.is_empty() {
                return Ok(());
            }
            let pulsa = self.archivo.with_extension("pulsa");
            std::thread::spawn(move || loop {
                if let Ok(cual) = std::fs::read_to_string(&pulsa) {
                    let _ = std::fs::remove_file(&pulsa);
                    al_pulsar(cual.trim());
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            });
            Ok(())
        }

        pub(super) fn quitar(&mut self, etiqueta: &str) {
            let _ = self.escribir(&["se quita", etiqueta]);
        }

        pub(super) fn en_el_centro(&self) -> io::Result<Vec<(String, String)>> {
            Ok(Vec::new())
        }

        pub(super) fn quitar_todas(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres_que_no_van_al_registro() {
        if cfg!(windows) {
            for malo in ["", r"a\b", "a b", "ñ"] {
                assert!(olvidar(malo).is_err(), "{malo}");
                assert!(Avisador::nuevo(malo, "x").is_err(), "{malo}");
            }
        } else {
            assert!(Avisador::nuevo(NOMBRE, "Atmosphere").is_err());
        }
    }
}
