//! Tout ce qui parle directement à Windows. Le reste du cœur n'a pas de code `unsafe`.

pub mod files;
pub mod sandbox;
pub mod secret;
pub mod system;
pub mod text;
pub mod web;

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;

/// Texte terminé par zéro. Refuse un zéro au milieu, qui couperait un chemin.
fn wide(text: impl AsRef<OsStr>) -> io::Result<Vec<u16>> {
    let mut out: Vec<u16> = text.as_ref().encode_wide().collect();
    if out.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    out.push(0);
    Ok(out)
}

/// Rend le code d'erreur de Windows reconnaissable par la bibliothèque standard :
/// fichier absent, déjà présent, disque plein…
fn failed(e: windows::core::Error) -> io::Error {
    let code = e.code().0.cast_unsigned();
    if code >> 16 == 0x8007 {
        io::Error::from_raw_os_error((code & 0xffff).cast_signed())
    } else {
        e.into()
    }
}
