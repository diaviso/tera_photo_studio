//! Lecture des fichiers RAW par LibRaw (ADR-03), dans une DLL séparée.
//!
//! Sans la DLL, l'application fonctionne : elle dit seulement qu'elle ne lit pas les RAW.
//! Le moteur isolé charge ce code ; un fichier piégé ne peut donc atteindre ni le
//! catalogue, ni les originaux, ni le réseau.

use std::collections::HashSet;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::marker::PhantomData;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Ce n'est pas un RAW que LibRaw sait lire.
    Unsupported,
    Damaged,
    Memory,
}

type Handle = *mut c_void;

macro_rules! functions {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        /// Fonctions de la DLL. Elle reste chargée jusqu'à la fin du programme.
        #[derive(Clone, Copy)]
        #[expect(non_snake_case, reason = "noms de la DLL")]
        struct Functions { $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* }

        impl Functions {
            fn find(module: Handle) -> Option<Self> {
                Some(Self { $($name: {
                    // SAFETY: module chargé, nom terminé par un zéro.
                    let f = unsafe {
                        GetProcAddress(module, concat!("libraw_", stringify!($name), "\0").as_ptr())
                    }?;
                    // SAFETY: signature recopiée de `libraw.h`, version 0.22, contrôlée au
                    // chargement par `versionNumber`.
                    unsafe {
                        std::mem::transmute::<
                            unsafe extern "system" fn() -> isize,
                            unsafe extern "C" fn($($arg),*) $(-> $ret)?,
                        >(f)
                    }
                },)* })
            }
        }
    };
}

functions! {
    versionNumber: fn() -> c_int;
    cameraList: fn() -> *const *const c_char;
    cameraCount: fn() -> c_int;
    init: fn(c_uint) -> Handle;
    open_buffer: fn(Handle, *const c_void, usize) -> c_int;
    unpack: fn(Handle) -> c_int;
    adjust_sizes_info_only: fn(Handle) -> c_int;
    dcraw_process: fn(Handle) -> c_int;
    dcraw_make_mem_image: fn(Handle, *mut c_int) -> *mut Processed;
    dcraw_clear_mem: fn(*mut Processed);
    close: fn(Handle);
    get_iparams: fn(Handle) -> *const Params;
    get_iwidth: fn(Handle) -> c_int;
    get_iheight: fn(Handle) -> c_int;
    get_cam_mul: fn(Handle, c_int) -> f32;
    get_pre_mul: fn(Handle, c_int) -> f32;
    get_rgb_cam: fn(Handle, c_int, c_int) -> f32;
    set_demosaic: fn(Handle, c_int);
    set_output_color: fn(Handle, c_int);
    set_output_bps: fn(Handle, c_int);
    set_gamma: fn(Handle, c_int, f32);
    set_no_auto_bright: fn(Handle, c_int);
    set_highlight: fn(Handle, c_int);
    set_user_mul: fn(Handle, c_int, f32);
}

/// Début de `libraw_iparams_t`.
#[repr(C)]
struct Params {
    guard: [c_char; 4],
    make: [c_char; 64],
    model: [c_char; 64],
    software: [c_char; 64],
    normalized_make: [c_char; 64],
    normalized_model: [c_char; 64],
    maker_index: c_uint,
    raw_count: c_uint,
    dng_version: c_uint,
    is_foveon: c_uint,
    colors: c_int,
    filters: c_uint,
}

/// `libraw_processed_image_t`, suivi de ses pixels.
#[repr(C)]
struct Processed {
    kind: c_int,
    height: u16,
    width: u16,
    colors: u16,
    bits: u16,
    data_size: c_uint,
}

const VERSION: c_int = (22 << 8) | 2;
/// `LIBRAW_IMAGE_BITMAP`.
const BITMAP: c_int = 2;

/// LibRaw, chargé une fois pour toutes.
pub struct Library {
    f: Functions,
    /// Appareils que LibRaw déclare savoir lire, tels que sa liste les écrit.
    listed: Vec<String>,
    /// Les mêmes, un nom par appareil, simplifiés.
    cameras: HashSet<String>,
}

/// Lettres et chiffres seulement : « DC-FZ80 » et « dc fz80 » sont le même appareil.
fn plain(name: &str) -> String {
    let kept = name.chars().filter(|c| c.is_alphanumeric());
    kept.flat_map(char::to_lowercase).collect()
}

/// Noms contenus dans une ligne de la liste, comme
/// « Canon EOS 1000D / Digital Rebel XS / Kiss F (remarque) ».
fn names(line: &str) -> Vec<String> {
    let line = line.split(" (").next().unwrap_or(line);
    let mut parts = line.split(" / ");
    let first = parts.next().unwrap_or(line);
    let mut words = first.split(' ');
    let brand = words.next().unwrap_or("");
    let series = words.next().unwrap_or("");
    let mut all = vec![plain(first)];
    for p in parts {
        all.push(plain(&format!("{brand} {p}")));
        all.push(plain(&format!("{brand} {series} {p}")));
    }
    all
}

fn text(field: &[c_char]) -> String {
    let bytes = field.iter().take_while(|c| **c != 0).map(|c| *c as u8);
    let bytes: Vec<u8> = bytes.collect();
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

impl Library {
    /// `None` si la DLL manque ou n'est pas celle attendue.
    pub fn load(path: &Path) -> Option<Self> {
        if !path.is_absolute() {
            return None;
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: chemin complet, terminé par un zéro ; ses dépendances ne sont
        // cherchées que dans Windows.
        let module = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return None;
        }
        let f = Functions::find(module)?;
        // SAFETY: fonction sans argument.
        if unsafe { (f.versionNumber)() } != VERSION {
            return None;
        }
        // SAFETY: tableau constant de `cameraCount` textes terminés par un zéro.
        let listed: Vec<String> = unsafe {
            let (list, count) = ((f.cameraList)(), (f.cameraCount)());
            (0..usize::try_from(count).ok()?)
                .map(|i| *list.add(i))
                .filter(|p| !p.is_null())
                .map(|p| CStr::from_ptr(p).to_string_lossy().into_owned())
                .collect()
        };
        Some(Self {
            f,
            cameras: listed.iter().flat_map(|l| names(l)).collect(),
            listed,
        })
    }

    /// Liste officielle des appareils.
    pub fn cameras(&self) -> &[String] {
        &self.listed
    }

    /// Lit l'en-tête. Le fichier doit rester en mémoire jusqu'au développement.
    pub fn open<'a>(&'a self, bytes: &'a [u8]) -> Result<Raw<'a>, Error> {
        // SAFETY: aucun argument à respecter.
        let handle = unsafe { (self.f.init)(0) };
        if handle.is_null() {
            return Err(Error::Memory);
        }
        let raw = Raw {
            library: self,
            handle,
            bytes: PhantomData,
        };
        // SAFETY: objet créé ci-dessus ; `bytes` vit plus longtemps que lui.
        let code = unsafe { (self.f.open_buffer)(handle, bytes.as_ptr().cast(), bytes.len()) };
        check(code)?;
        Ok(raw)
    }
}

fn check(code: c_int) -> Result<(), Error> {
    match code {
        0 => Ok(()),
        // LIBRAW_FILE_UNSUPPORTED, LIBRAW_NOT_IMPLEMENTED.
        -2 | -8 => Err(Error::Unsupported),
        // LIBRAW_UNSUFFICIENT_MEMORY, LIBRAW_TOO_BIG, LIBRAW_MEMPOOL_OVERFLOW.
        -100_007 | -100_012 | -100_013 => Err(Error::Memory),
        // Un avertissement positif ne concerne pas l'image.
        c if c > 0 => Ok(()),
        _ => Err(Error::Damaged),
    }
}

pub struct Raw<'a> {
    library: &'a Library,
    handle: Handle,
    bytes: PhantomData<&'a [u8]>,
}

impl Drop for Raw<'_> {
    fn drop(&mut self) {
        // SAFETY: objet créé par `init`, fermé une seule fois.
        unsafe { (self.library.f.close)(self.handle) }
    }
}

/// Image développée : sRGB linéaire, 16 bits, redressée.
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Trois valeurs par pixel.
    pub samples: Vec<u16>,
    /// Valeur, en lumière, de 65 535 : au-delà de 1, le capteur a vu plus clair que le blanc.
    pub white: f32,
}

impl Raw<'_> {
    fn params(&self) -> &Params {
        // SAFETY: LibRaw rend l'adresse d'un champ de l'objet, valable autant que lui.
        unsafe { &*(self.library.f.get_iparams)(self.handle) }
    }

    /// Marque et modèle, tels que LibRaw les nomme.
    pub fn camera(&self) -> (String, String) {
        let p = self.params();
        (text(&p.make), text(&p.model))
    }

    /// Un appareil inconnu s'ouvre parfois avec des couleurs fausses (ADR-03). Un DNG
    /// contient lui-même la description de son appareil.
    pub fn is_trusted(&self) -> bool {
        let p = self.params();
        let known = |make: &[c_char], model: &[c_char]| {
            let name = format!("{} {}", text(make), text(model));
            self.library.cameras.contains(&plain(&name))
        };
        p.dng_version > 0
            || known(&p.make, &p.model)
            || known(&p.normalized_make, &p.normalized_model)
    }

    /// Couleurs vues par le capteur. Une seule : photo en noir et blanc.
    pub fn colors(&self) -> i32 {
        self.params().colors
    }

    fn multipliers(&self, get: unsafe extern "C" fn(Handle, c_int) -> f32) -> [f32; 4] {
        // SAFETY: indices de 0 à 3.
        std::array::from_fn(|i| unsafe { get(self.handle, i as c_int) })
    }

    /// Balance des blancs : celle notée par l'appareil, sinon la lumière du jour.
    fn balance(&self) -> [f32; 4] {
        let shot = self.multipliers(self.library.f.get_cam_mul);
        let day = self.multipliers(self.library.f.get_pre_mul);
        let usable = |m: &[f32; 4]| m[..3].iter().all(|v| v.is_finite() && *v > 0.0);
        let mut m = if usable(&shot) { shot } else { day };
        if !usable(&m) {
            m = [1.0; 4];
        }
        if !(m[3].is_finite() && m[3] > 0.0) {
            m[3] = m[1];
        }
        m
    }

    /// Température de la lumière notée par l'appareil, en kelvins.
    pub fn kelvin(&self) -> Option<f64> {
        let shot = self.multipliers(self.library.f.get_cam_mul);
        let day = self.multipliers(self.library.f.get_pre_mul);
        let three = |m: &[f32; 4]| m[..3].iter().all(|v| v.is_finite() && *v > 0.0);
        if self.colors() < 3 || !three(&shot) || !three(&day) {
            return None;
        }
        // Un objet gris donne au capteur 1 / `shot` ; développé pour la lumière du jour,
        // il prend la couleur de l'éclairage.
        let seen: [f64; 3] = std::array::from_fn(|c| f64::from(day[c] / shot[c]));
        let rgb: [f64; 3] = std::array::from_fn(|i| {
            (0..3)
                .map(|c| {
                    // SAFETY: objet ouvert, indices de 0 à 2.
                    let m = unsafe {
                        (self.library.f.get_rgb_cam)(self.handle, i as c_int, c as c_int)
                    };
                    f64::from(m) * seen[c]
                })
                .sum()
        });
        temperature(rgb)
    }

    /// Taille de l'image développée et redressée.
    pub fn size(&self) -> (u32, u32) {
        // SAFETY: objet ouvert.
        let (w, h) = unsafe {
            (self.library.f.adjust_sizes_info_only)(self.handle);
            (
                (self.library.f.get_iwidth)(self.handle),
                (self.library.f.get_iheight)(self.handle),
            )
        };
        (w.max(0) as u32, h.max(0) as u32)
    }

    /// Développe. `fast` : pour une vignette, la reconstruction des couleurs est plus simple.
    pub fn develop(self, fast: bool) -> Result<Image, Error> {
        let f = &self.library.f;
        let balance = self.balance();
        // Tout ce que le capteur a vu est gardé : le blanc le plus fort sert d'échelle.
        let used = if self.colors() < 3 { 1 } else { 4 };
        let high = balance[..used].iter().copied().fold(0.0, f32::max);
        let low = balance[..used]
            .iter()
            .copied()
            .fold(f32::INFINITY, f32::min);
        // SAFETY: objet ouvert ; valeurs documentées par LibRaw.
        let image = unsafe {
            check((f.unpack)(self.handle))?;
            (f.set_output_color)(self.handle, 1);
            (f.set_output_bps)(self.handle, 16);
            (f.set_gamma)(self.handle, 0, 1.0);
            (f.set_gamma)(self.handle, 1, 1.0);
            (f.set_no_auto_bright)(self.handle, 1);
            (f.set_highlight)(self.handle, 2);
            (f.set_demosaic)(self.handle, if fast { 0 } else { 3 });
            for (i, v) in balance.iter().enumerate() {
                (f.set_user_mul)(self.handle, i as c_int, *v);
            }
            check((f.dcraw_process)(self.handle))?;
            let mut code = 0;
            let image = (f.dcraw_make_mem_image)(self.handle, &raw mut code);
            check(code)?;
            image
        };
        if image.is_null() {
            return Err(Error::Memory);
        }
        // SAFETY: image rendue par LibRaw ; ses pixels suivent son en-tête, sur
        // `data_size` octets.
        let (head, data) = unsafe {
            let head = &*image;
            let data = image.cast::<u8>().add(size_of::<Processed>());
            (
                head,
                std::slice::from_raw_parts(data, head.data_size as usize),
            )
        };
        let (width, height) = (u32::from(head.width), u32::from(head.height));
        let colors = usize::from(head.colors);
        let len = width as usize * height as usize * colors;
        let right = head.kind == BITMAP && head.bits == 16 && data.len() == len * 2;
        let samples = (right && (colors == 1 || colors == 3)).then(|| {
            let values = data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_ne_bytes(*b));
            if colors == 3 {
                values.collect()
            } else {
                values.flat_map(|v| [v; 3]).collect()
            }
        });
        // SAFETY: image rendue par LibRaw, libérée une seule fois, plus utilisée ensuite.
        unsafe { (f.dcraw_clear_mem)(image) };
        Ok(Image {
            width,
            height,
            samples: samples.ok_or(Error::Damaged)?,
            white: if low > 0.0 && low.is_finite() {
                high / low
            } else {
                1.0
            },
        })
    }
}

/// Température de couleur proche d'un blanc donné en sRGB linéaire (McCamy, 1992).
fn temperature([r, g, b]: [f64; 3]) -> Option<f64> {
    let x = 0.412_456 * r + 0.357_576 * g + 0.180_437 * b;
    let y = 0.212_673 * r + 0.715_152 * g + 0.072_175 * b;
    let z = 0.019_334 * r + 0.119_192 * g + 0.950_304 * b;
    let sum = x + y + z;
    let (x, y) = (x / sum, y / sum);
    // La formule ne vaut que près des blancs réels, de la bougie au ciel bleu.
    if !((0.23..0.56).contains(&x) && (0.23..0.45).contains(&y)) {
        return None;
    }
    let n = (x - 0.3320) / (0.1858 - y);
    let k = 449.0 * n.powi(3) + 3525.0 * n.powi(2) + 6823.3 * n + 5520.33;
    (1500.0..=25_000.0)
        .contains(&k)
        .then(|| (k / 10.0).round() * 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_whites_have_their_temperature() {
        let near = |rgb, want: f64| (temperature(rgb).unwrap_or(0.0) - want).abs() < 60.0;
        assert!(near([1.0; 3], 6504.0));
        // Illuminant A en sRGB linéaire.
        assert!(near([1.8453, 0.8262, 0.2333], 2856.0));
        assert_eq!(temperature([0.0, 0.0, 1.0]), None);
    }

    #[test]
    fn one_line_can_name_several_cameras() {
        let found = names("Canon EOS 1000D / Digital Rebel XS / Kiss F");
        assert!(found.contains(&"canoneos1000d".into()));
        assert!(found.contains(&"canoneoskissf".into()));
        assert_eq!(
            names("Canon PowerShot G7 (CHDK hack)"),
            ["canonpowershotg7"]
        );
        assert!(names("Panasonic DC-FZ80 / FZ82").contains(&"panasonicdcfz80".into()));
    }

    #[test]
    fn a_missing_library_is_not_an_error() {
        assert!(Library::load(Path::new("tp-raw.dll")).is_none());
        assert!(Library::load(Path::new("C:/absent/tp-raw.dll")).is_none());
    }
}
