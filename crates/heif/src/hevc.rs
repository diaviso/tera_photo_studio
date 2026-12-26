//! libde265 : décompresse une image HEVC. Une instance par tuile, jamais partagée.

use std::ffi::{c_int, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

use crate::container::{Coded, Tile};
use crate::{Error, Result};

type Handle = *mut c_void;
type Image = *const c_void;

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
                        GetProcAddress(module, concat!("de265_", stringify!($name), "\0").as_ptr())
                    }?;
                    // SAFETY: signature recopiée de `de265.h`, version 1.1.3, contrôlée au
                    // chargement par `get_version_number`.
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
    get_version_number: fn() -> u32;
    new_decoder: fn() -> Handle;
    free_decoder: fn(Handle) -> c_int;
    set_parameter_bool: fn(Handle, c_int, c_int);
    push_NAL: fn(Handle, *const c_void, c_int, i64, *mut c_void) -> c_int;
    flush_data: fn(Handle) -> c_int;
    decode: fn(Handle, *mut c_int) -> c_int;
    get_warning: fn(Handle) -> c_int;
    get_next_picture: fn(Handle) -> Image;
    get_image_width: fn(Image, c_int) -> c_int;
    get_image_height: fn(Image, c_int) -> c_int;
    get_bits_per_pixel: fn(Image, c_int) -> c_int;
    get_chroma_format: fn(Image) -> c_int;
    get_image_plane: fn(Image, c_int, *mut c_int) -> *const u8;
    get_image_full_range_flag: fn(Image) -> c_int;
    get_image_colour_primaries: fn(Image) -> c_int;
    get_image_transfer_characteristics: fn(Image) -> c_int;
    get_image_matrix_coefficients: fn(Image) -> c_int;
}

/// De 1.1.3, livrée, à la dernière 1.x : l'éditeur garde les mêmes fonctions. En décimal codé
/// binaire.
const VERSIONS: std::ops::Range<u32> = 0x0101_0300..0x0200_0000;
/// `DE265_DECODER_PARAM_SUPPRESS_FAULTY_PICTURES` : une image abîmée n'est pas rendue.
const NO_FAULTY: c_int = 6;
/// `DE265_ERROR_OUT_OF_MEMORY`.
const OUT_OF_MEMORY: c_int = 7;
/// Avertissements d'une image dont une partie manque.
const INCOMPLETE: [c_int; 2] = [1002, 1004];

/// libde265, chargé une fois pour toutes.
pub struct Library {
    f: Functions,
}

/// Luminance, puis les deux couleurs, sur 16 bits au plus.
pub(crate) struct Planes {
    pub width: usize,
    pub height: usize,
    /// Couleurs une fois sur deux, en largeur et en hauteur. `None` : noir et blanc.
    pub halved: Option<(bool, bool)>,
    /// Précision de la luminance et des couleurs.
    pub bits: [u32; 2],
    pub data: [Vec<u16>; 3],
    /// Couleurs annoncées dans l'image elle-même.
    pub coded: Coded,
}

struct Decoder<'a> {
    f: &'a Functions,
    handle: Handle,
}

impl Drop for Decoder<'_> {
    fn drop(&mut self) {
        // SAFETY: objet créé par `new_decoder`, fermé une seule fois.
        unsafe { (self.f.free_decoder)(self.handle) };
    }
}

fn check(code: c_int) -> Result<()> {
    match code {
        0 => Ok(()),
        OUT_OF_MEMORY => Err(Error::Memory),
        _ => Err(Error::Damaged),
    }
}

impl Library {
    /// `None` si la DLL manque ou n'est pas celle attendue.
    pub fn load(path: &Path) -> Option<Self> {
        if !path.is_absolute() {
            return None;
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: chemin complet, terminé par un zéro ; ses dépendances ne sont cherchées que
        // dans Windows.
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
        let version = unsafe { (f.get_version_number)() };
        VERSIONS.contains(&version).then_some(Self { f })
    }

    /// Décompresse une tuile. Une image incomplète est refusée, jamais montrée.
    pub(crate) fn tile(&self, file: &[u8], tile: &Tile) -> Result<Planes> {
        // SAFETY: aucun argument.
        let handle = unsafe { (self.f.new_decoder)() };
        if handle.is_null() {
            return Err(Error::Memory);
        }
        let decoder = Decoder { f: &self.f, handle };
        // SAFETY: objet créé ci-dessus, paramètre documenté.
        unsafe { (self.f.set_parameter_bool)(handle, NO_FAULTY, 1) };
        for unit in tile.units(file)? {
            let length = c_int::try_from(unit.len()).map_err(|_| Error::Damaged)?;
            // SAFETY: `unit` vaut `length` octets ; libde265 en fait une copie.
            let code = unsafe {
                (self.f.push_NAL)(
                    handle,
                    unit.as_ptr().cast(),
                    length,
                    0,
                    std::ptr::null_mut(),
                )
            };
            check(code)?;
        }
        // SAFETY: objet créé ci-dessus.
        check(unsafe { (self.f.flush_data)(handle) })?;
        let mut more = 1;
        while more != 0 {
            // SAFETY: `more` est un entier à nous. Une attente de données est ici une erreur :
            // tout a été donné.
            check(unsafe { (self.f.decode)(handle, &raw mut more) })?;
            // SAFETY: l'image vaut jusqu'au prochain appel ; `copy` la recopie entière.
            let image = unsafe { (self.f.get_next_picture)(handle) };
            if !image.is_null() {
                decoder.complete()?;
                return self.copy(image);
            }
        }
        Err(Error::Damaged)
    }

    fn copy(&self, image: Image) -> Result<Planes> {
        let f = &self.f;
        // SAFETY: image rendue par libde265, toujours valable ; canaux 0 et 1.
        let (kind, bits) = unsafe {
            (
                (f.get_chroma_format)(image),
                [0, 1].map(|c| (f.get_bits_per_pixel)(image, c)),
            )
        };
        let halved = match kind {
            0 => None,
            1 => Some((true, true)),
            2 => Some((true, false)),
            3 => Some((false, false)),
            _ => return Err(Error::Unsupported),
        };
        let bits = bits.map(|b| b.max(0) as u32);
        if !bits.iter().all(|b| (8..=16).contains(b)) {
            return Err(Error::Unsupported);
        }
        let (width, height) = self.size(image, 0)?;
        let mut data = [const { Vec::new() }; 3];
        let used = if halved.is_some() { 3 } else { 1 };
        for (channel, out) in data.iter_mut().enumerate().take(used) {
            let half = |n: usize, by: bool| if by { n.div_ceil(2) } else { n };
            let (w, h) = self.size(image, channel as c_int)?;
            if let Some((x, y)) = halved.filter(|_| channel > 0)
                && (w, h) != (half(width, x), half(height, y))
            {
                return Err(Error::Damaged);
            }
            let deep = bits[channel.min(1)] > 8;
            let row = if deep { w * 2 } else { w };
            let mut stride = 0;
            // SAFETY: image valable, canal existant.
            let plane = unsafe { (f.get_image_plane)(image, channel as c_int, &raw mut stride) };
            let stride = usize::try_from(stride).map_err(|_| Error::Damaged)?;
            if plane.is_null() || stride < row {
                return Err(Error::Damaged);
            }
            out.reserve_exact(w * h);
            for y in 0..h {
                // SAFETY: libde265 garde `h` lignes de `row` octets, séparées de `stride`.
                let line = unsafe { std::slice::from_raw_parts(plane.add(y * stride), row) };
                if deep {
                    let pairs = line.as_chunks::<2>().0;
                    out.extend(pairs.iter().map(|b| u16::from_ne_bytes(*b)));
                } else {
                    out.extend(line.iter().map(|v| u16::from(*v)));
                }
            }
        }
        // SAFETY: image valable.
        let coded = unsafe {
            Coded {
                primaries: (f.get_image_colour_primaries)(image) as u16,
                transfer: (f.get_image_transfer_characteristics)(image) as u16,
                matrix: (f.get_image_matrix_coefficients)(image) as u16,
                full: (f.get_image_full_range_flag)(image) != 0,
            }
        };
        Ok(Planes {
            width,
            height,
            halved,
            bits,
            data,
            coded,
        })
    }

    fn size(&self, image: Image, channel: c_int) -> Result<(usize, usize)> {
        // SAFETY: image valable, canal de 0 à 2.
        let (w, h) = unsafe {
            (
                (self.f.get_image_width)(image, channel),
                (self.f.get_image_height)(image, channel),
            )
        };
        if w <= 0 || h <= 0 {
            return Err(Error::Damaged);
        }
        Ok((w as usize, h as usize))
    }
}

impl Decoder<'_> {
    fn complete(&self) -> Result<()> {
        // La liste des avertissements est courte ; la borne évite d'y tourner sans fin.
        for _ in 0..64 {
            // SAFETY: objet ouvert. Lire les avertissements ne touche pas à l'image.
            match unsafe { (self.f.get_warning)(self.handle) } {
                0 => break,
                w if INCOMPLETE.contains(&w) => return Err(Error::Damaged),
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_library_is_not_an_error() {
        assert!(Library::load(Path::new("tp-heic.dll")).is_none());
        assert!(Library::load(Path::new("C:/absent/tp-heic.dll")).is_none());
    }
}
