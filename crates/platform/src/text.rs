//! Texte dessiné par Windows, avec ses polices : toutes les écritures installées marchent.

use std::io::{Error, ErrorKind, Result};

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS,
    DRAW_TEXT_FORMAT, DT_CALCRECT, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DeleteDC,
    DeleteObject, DrawTextW, FW_NORMAL, FW_SEMIBOLD, GdiFlush, HDC, HGDIOBJ, OUT_DEFAULT_PRECIS,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::core::w;

/// Dessin d'une ligne : une force par pixel, de 0 (vide) à 255 (plein).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub width: u32,
    pub height: u32,
    pub cover: Vec<u8>,
}

/// Plus grand dessin accepté, en pixels de côté.
const LARGEST: i32 = 8192;

fn failed(what: &str) -> Error {
    Error::other(what.to_owned())
}

struct Canvas(HDC);

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: ce contexte a été créé par `line` et n'est rendu qu'ici.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

struct Object(HGDIOBJ);

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: cet objet a été créé par `line`. Son contexte est rendu avant lui.
        let _ = unsafe { DeleteObject(self.0) };
    }
}

/// Dessine `text` sur une ligne de `height` pixels. Trop long pour `limit` : fini par « … ».
pub fn line(text: &str, height: u32, bold: bool, limit: u32) -> Result<Drawn> {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut units: Vec<u16> = clean.encode_utf16().collect();
    let tall = i32::try_from(height).unwrap_or(LARGEST + 1);
    if units.is_empty() || !(4..=LARGEST).contains(&tall) {
        return Err(ErrorKind::InvalidInput.into());
    }
    let limit = i32::try_from(limit).unwrap_or(LARGEST).clamp(1, LARGEST);
    // SAFETY: aucun argument n'est un pointeur ; le nom de police est une constante.
    let font = unsafe {
        CreateFontW(
            // Positif : hauteur de toute la ligne, accents et jambages compris.
            tall,
            0,
            0,
            0,
            (if bold { FW_SEMIBOLD } else { FW_NORMAL }).0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        )
    };
    if font.is_invalid() {
        return Err(failed("police"));
    }
    let font = Object(font.into());
    // SAFETY: un contexte en mémoire, sans écran associé.
    let dc = unsafe { CreateCompatibleDC(None) };
    if dc.is_invalid() {
        return Err(failed("contexte"));
    }
    // Rendu avant la police et l'image, qu'il utilise : ordre inverse de déclaration.
    let mut picture = None::<Object>;
    let canvas = Canvas(dc);
    let flags = DT_SINGLELINE | DT_NOPREFIX;
    let mut size = RECT::default();
    // SAFETY: la police et le contexte vivent ; `units` et `size` sont à nous.
    unsafe {
        SelectObject(canvas.0, font.0);
        DrawTextW(canvas.0, &mut units, &mut size, flags | DT_CALCRECT);
    }
    let width = size.right.clamp(1, limit);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Négatif : la première ligne est en haut.
            biHeight: -tall,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    // SAFETY: `info` décrit une image de `width` × `tall` pixels de 4 octets, que Windows
    // réserve et dont il écrit l'adresse dans `bits`.
    let made = unsafe {
        CreateDIBSection(
            Some(canvas.0),
            &raw const info,
            DIB_RGB_COLORS,
            &raw mut bits,
            None,
            0,
        )
    }?;
    let made = picture.insert(Object(made.into()));
    if bits.is_null() {
        return Err(failed("image"));
    }
    let mut place = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: tall,
    };
    let count = width as usize * tall as usize * 4;
    // SAFETY: l'image vient d'être créée avec cette taille ; `GdiFlush` attend la fin du dessin
    // avant la lecture, et l'image n'est rendue qu'à la fin de la fonction.
    let cover = unsafe {
        std::ptr::write_bytes(bits.cast::<u8>(), 0, count);
        SelectObject(canvas.0, made.0);
        SetBkMode(canvas.0, TRANSPARENT);
        SetTextColor(canvas.0, windows::Win32::Foundation::COLORREF(0x00FF_FFFF));
        let cut: DRAW_TEXT_FORMAT = DT_END_ELLIPSIS;
        DrawTextW(canvas.0, &mut units, &mut place, flags | cut);
        let _ = GdiFlush();
        let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), count);
        // Blanc sur noir, sans sous-pixels colorés : le vert donne la force.
        pixels.as_chunks::<4>().0.iter().map(|p| p[1]).collect()
    };
    Ok(Drawn {
        width: width as u32,
        height,
        cover,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_drawn_whole_or_cut_to_fit() {
        let full = line("Studio Élan — تيرا", 40, false, 4000).unwrap();
        assert_eq!(full.cover.len(), (full.width * full.height) as usize);
        assert!(full.width > 150 && full.cover.iter().any(|c| *c > 200));
        // Rien ne touche le bord bas ou haut : les accents et jambages tiennent.
        let wide = full.width as usize;
        assert!(full.cover[..wide].iter().all(|c| *c < 40));
        let cut = line("Studio Élan — تيرا", 40, false, 90).unwrap();
        assert_eq!(cut.width, 90);
        assert!(
            line("Gras", 40, true, 4000).unwrap().width
                >= line("Gras", 40, false, 4000).unwrap().width
        );
        assert!(line("", 40, false, 100).is_err() && line("a", 2, false, 100).is_err());
        assert!(line("a\n\u{7}b", 20, false, 500).is_ok());
    }
}
