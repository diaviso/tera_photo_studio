//! Pixels d'une photo HEIC, lus par les extensions de Windows (WIC).

use windows::Win32::Foundation::{E_OUTOFMEMORY, FreeLibrary, HMODULE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICHeifDecoder, CLSID_WICImagingFactory, GUID_ContainerFormatHeif,
    GUID_WICPixelFormat24bppRGB, GUID_WICPixelFormat48bppRGB, IWICBitmapDecoder, IWICBitmapSource,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, MFMediaType_Video, MFT_CATEGORY_VIDEO_DECODER, MFT_ENUM_FLAG, MFT_ENUM_FLAG_ALL,
    MFT_REGISTER_TYPE_INFO, MFVideoFormat_HEVC,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{GUID, HRESULT, s, w};

use crate::{Error, Missing, Photo, Result};

pub enum Pixels {
    /// Rouge, vert, bleu, sur 8 bits.
    Eight(Vec<u8>),
    Sixteen(Vec<u16>),
}

/// COM, pour le fil courant seulement.
struct Com(bool);

impl Com {
    fn open() -> Self {
        // SAFETY: aucun pointeur ; chaque réussite est rendue par `Drop`, sur le même fil.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: répond à une ouverture réussie sur ce fil ; plus aucun objet COM n'y vit.
            unsafe { CoUninitialize() };
        }
    }
}

/// Bibliothèque multimédia de Windows. Chargée à la demande : les éditions « N » ne l'ont pas
/// toujours, et le moteur doit y démarrer quand même.
struct Media(HMODULE);

impl Media {
    fn open() -> Option<Self> {
        // SAFETY: nom fixe, cherché dans le seul dossier de Windows.
        let found = unsafe { LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
        found.ok().map(Self)
    }

    /// Windows a-t-il un décodeur HEVC ?
    fn decodes_hevc(&self) -> bool {
        type Enumerate = unsafe extern "system" fn(
            GUID,
            MFT_ENUM_FLAG,
            *const MFT_REGISTER_TYPE_INFO,
            *const MFT_REGISTER_TYPE_INFO,
            *mut *mut Option<IMFActivate>,
            *mut u32,
        ) -> HRESULT;
        // SAFETY: module chargé, nom terminé par un zéro.
        let Some(f) = (unsafe { GetProcAddress(self.0, s!("MFTEnumEx")) }) else {
            return false;
        };
        // SAFETY: signature de `mfapi.h`, la même que celle du paquet `windows`.
        let enumerate: Enumerate = unsafe { std::mem::transmute(f) };
        let input = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_HEVC,
        };
        let (mut list, mut count) = (std::ptr::null_mut(), 0);
        // SAFETY: `input`, `list` et `count` vivent pendant l'appel. Windows alloue la liste ;
        // chaque objet est relâché, puis la liste rendue, une seule fois.
        unsafe {
            let category = MFT_CATEGORY_VIDEO_DECODER;
            let none = std::ptr::null();
            let done = enumerate(
                category,
                MFT_ENUM_FLAG_ALL,
                &input,
                none,
                &mut list,
                &mut count,
            );
            if done.is_ok() && !list.is_null() {
                for i in 0..count as usize {
                    drop(list.add(i).read());
                }
                CoTaskMemFree(Some(list.cast()));
            }
            done.is_ok() && count > 0
        }
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        // SAFETY: module chargé par `open`, dont plus rien n'est appelé.
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

fn reader() -> windows::core::Result<IWICBitmapDecoder> {
    // Demandé par son nom : aucun autre lecteur installé sur l'ordinateur n'est essayé.
    // SAFETY: identifiants fixes ; COM est ouvert par l'appelant.
    unsafe { CoCreateInstance(&CLSID_WICHeifDecoder, None, CLSCTX_INPROC_SERVER) }
}

fn missing() -> Option<Missing> {
    let Some(media) = Media::open() else {
        return Some(Missing::Media);
    };
    match (reader().is_ok(), media.decodes_hevc()) {
        (true, true) => None,
        (true, false) => Some(Missing::Video),
        (false, true) => Some(Missing::Image),
        (false, false) => Some(Missing::Both),
    }
}

/// `Ok` : Windows a tout ce qu'il faut pour les photos d'iPhone. N'ouvre aucun fichier.
pub fn support() -> std::result::Result<(), Missing> {
    let _com = Com::open();
    missing().map_or(Ok(()), Err)
}

/// Lit les pixels tels qu'ils sont enregistrés : ni redressés, ni convertis.
pub fn decode(file: &[u8], photo: &Photo) -> Result<Pixels> {
    let mut file = file.to_vec();
    for (at, byte) in &photo.neutral {
        *file.get_mut(*at).ok_or(Error::Damaged)? = *byte;
    }
    let _com = Com::open();
    pixels(&file, photo).map_err(|e| match e {
        Error::Memory | Error::Unsupported => e,
        // L'échec s'explique d'abord par ce qui manque, ensuite par le fichier.
        _ => missing().map_or(e, Error::Missing),
    })
}

fn failed(e: windows::core::Error) -> Error {
    if e.code() == E_OUTOFMEMORY {
        Error::Memory
    } else {
        Error::Damaged
    }
}

fn buffer<T: Clone + Default>(len: usize) -> Result<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).map_err(|_| Error::Memory)?;
    v.resize(len, T::default());
    Ok(v)
}

fn pixels(file: &[u8], photo: &Photo) -> Result<Pixels> {
    let decoder = reader().map_err(failed)?;
    // SAFETY: l'objet vit pendant l'appel.
    let container = unsafe { decoder.GetContainerFormat() };
    if container.is_ok_and(|c| c != GUID_ContainerFormatHeif) {
        return Err(Error::Unsupported);
    }
    let size = (photo.width, photo.height);
    first_frame(&decoder, file, size, photo.bits > 8)
}

/// Première image du fichier, en rouge, vert, bleu.
fn first_frame(
    decoder: &IWICBitmapDecoder,
    file: &[u8],
    (width, height): (u32, u32),
    deep: bool,
) -> Result<Pixels> {
    let (format, step) = if deep {
        (GUID_WICPixelFormat48bppRGB, 6)
    } else {
        (GUID_WICPixelFormat24bppRGB, 3)
    };
    let line = width.checked_mul(step).ok_or(Error::Memory)?;
    let len = line as usize * height as usize;
    // SAFETY: COM est ouvert par l'appelant et ces objets sont relâchés avant lui. `file` vit
    // plus longtemps que le flux qui le lit. `w` et `h` vivent pendant l'appel.
    let source: IWICBitmapSource = unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(failed)?;
        let stream = factory.CreateStream().map_err(failed)?;
        stream.InitializeFromMemory(file).map_err(failed)?;
        decoder
            .Initialize(&stream, WICDecodeMetadataCacheOnDemand)
            .map_err(failed)?;
        let frame = decoder.GetFrame(0).map_err(failed)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h).map_err(failed)?;
        if (w, h) != (width, height) {
            // Ce n'est pas la photo principale, ou Windows l'a déjà transformée.
            return Err(Error::Unsupported);
        }
        if frame.GetPixelFormat().map_err(failed)? == format {
            frame.into()
        } else {
            let converter = factory.CreateFormatConverter().map_err(failed)?;
            let (dither, palette) = (WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom);
            converter
                .Initialize(&frame, &format, dither, None, 0.0, palette)
                .map_err(failed)?;
            converter.into()
        }
    };
    if !deep {
        let mut out = buffer::<u8>(len)?;
        copy(&source, (width, line), &mut out)?;
        return Ok(Pixels::Eight(out));
    }
    let mut out = buffer::<u16>(len / 2)?;
    // SAFETY: `out` occupe `len` octets, et deux octets quelconques font un `u16` valable.
    let bytes = unsafe { std::slice::from_raw_parts_mut(out.as_mut_ptr().cast(), len) };
    copy(&source, (width, line), bytes)?;
    Ok(Pixels::Sixteen(out))
}

/// Par bandes : une seule demande est limitée à 4 Gio.
fn copy(source: &IWICBitmapSource, (width, line): (u32, u32), out: &mut [u8]) -> Result<()> {
    const ROWS: usize = 1024;
    for (i, band) in out.chunks_mut(line as usize * ROWS).enumerate() {
        let area = WICRect {
            X: 0,
            Y: (i * ROWS) as i32,
            Width: width as i32,
            Height: (band.len() / line as usize) as i32,
        };
        // SAFETY: `area` vit pendant l'appel ; `band` a exactement les lignes demandées.
        unsafe { source.CopyPixels(&area, line, band) }.map_err(failed)?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Imaging::CLSID_WICPngDecoder;

    fn png(name: &str, size: (u32, u32), deep: bool) -> Result<Pixels> {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/images/");
        let file = std::fs::read(format!("{root}{name}")).unwrap();
        // SAFETY: identifiants fixes ; COM est ouvert par l'essai.
        let decoder = unsafe { CoCreateInstance(&CLSID_WICPngDecoder, None, CLSCTX_INPROC_SERVER) };
        first_frame(&decoder.unwrap(), &file, size, deep)
    }

    /// Le chemin des pixels, avec un lecteur que tout Windows possède.
    #[test]
    fn pixels_come_in_the_right_order() {
        let _com = Com::open();
        let Pixels::Eight(p) = png("orientation/upright.png", (160, 96), false).unwrap() else {
            panic!("8 bits attendus");
        };
        assert_eq!(p.len(), 160 * 96 * 3);
        assert_eq!(
            (&p[..3], &p[159 * 3..160 * 3]),
            (&[220, 40, 40][..], &[40, 200, 60][..])
        );
        assert_eq!(p[p.len() - 3..], [230, 210, 50]);
        let Pixels::Sixteen(p) = png("tonal/ramp16.png", (256, 256), true).unwrap() else {
            panic!("16 bits attendus");
        };
        let mut seen: Vec<u16> = p.as_chunks::<3>().0.iter().map(|c| c[0]).collect();
        seen.sort_unstable();
        assert!(seen.iter().copied().eq(0..=65535));
        let other = png("orientation/upright.png", (96, 160), false);
        assert_eq!(other.err(), Some(Error::Unsupported));
    }
}
