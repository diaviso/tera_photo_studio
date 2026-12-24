//! Fichiers : identité, publication sans écrasement, espace libre.

use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FILE_ID_INFO, FileIdInfo, GetDiskFreeSpaceExW, GetFileInformationByHandleEx,
    MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::core::PCWSTR;

use crate::{failed, wide};

/// Désigne un fichier quel que soit le chemin suivi : lien, lecteur monté, nom court.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileId {
    volume: u64,
    file: [u8; 16],
}

impl FileId {
    pub fn of(file: &File) -> io::Result<Self> {
        let mut info = FILE_ID_INFO::default();
        // SAFETY: `file` reste ouvert, et la taille annoncée est celle de `info`.
        unsafe {
            GetFileInformationByHandleEx(
                HANDLE(file.as_raw_handle()),
                FileIdInfo,
                (&raw mut info).cast::<c_void>(),
                size_of::<FILE_ID_INFO>() as u32,
            )
            .map_err(failed)?;
        }
        Ok(Self {
            volume: info.VolumeSerialNumber,
            file: info.FileId.Identifier,
        })
    }

    /// Forme enregistrée dans le catalogue.
    pub fn text(&self) -> String {
        let file: String = self.file.iter().map(|b| format!("{b:02x}")).collect();
        format!("{:016x}-{file}", self.volume)
    }
}

/// Donne son nom définitif à un fichier terminé, sur le même volume.
/// Échoue avec `AlreadyExists` si le nom est pris : rien n'est jamais remplacé.
pub fn publish(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: deux textes terminés par zéro, vivants pendant l'appel.
    unsafe {
        MoveFileExW(
            PCWSTR(from.as_ptr()),
            PCWSTR(to.as_ptr()),
            MOVEFILE_WRITE_THROUGH,
        )
        .map_err(failed)?;
    }
    Ok(())
}

/// Octets que l'utilisateur peut encore écrire dans ce dossier.
pub fn free_space(folder: &Path) -> io::Result<u64> {
    let (folder, mut free) = (wide(folder)?, 0u64);
    // SAFETY: texte terminé par zéro, et `free` reçoit un entier de 64 bits.
    unsafe {
        GetDiskFreeSpaceExW(PCWSTR(folder.as_ptr()), Some(&raw mut free), None, None)
            .map_err(failed)?;
    }
    Ok(free)
}
