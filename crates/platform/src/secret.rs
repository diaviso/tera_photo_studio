//! Clés des services externes : saisies dans une boîte de Windows, gardées par le Gestionnaire
//! d'identification de Windows, qui les chiffre pour ce seul compte d'utilisateur.
//!
//! Une clé n'est jamais dans le catalogue, dans une page web, dans un journal ni dans un message.

use std::fmt;
use std::hint::black_box;
use std::io::{self, ErrorKind};
use std::ptr::null_mut;

use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_NOT_FOUND, HWND, NO_ERROR};
use windows::Win32::Security::Credentials::*;
use windows::core::{PCWSTR, PWSTR};

use crate::{failed, wide};

/// Longueur admise, en caractères. Windows garde au plus 2560 octets par clé.
const LONGEST: usize = 512;
/// Nom d'utilisateur demandé par la boîte : il ne sert à rien d'autre.
const USER: &str = "TeraPhoto Studio";

/// Texte secret : il ne s'écrit dans aucun message, et s'efface de la mémoire après usage.
pub struct Secret(Vec<u8>);

impl Secret {
    /// Une clé se compose de signes visibles, sans espace. `None` : ce n'en est pas une.
    pub fn new(text: &str) -> Option<Self> {
        let kept = Self(text.trim().as_bytes().to_vec());
        let plain = kept.0.iter().all(|b| (0x21..0x7f).contains(b));
        ((8..=LONGEST).contains(&kept.0.len()) && plain).then_some(kept)
    }

    /// Pour l'en-tête d'une demande, et rien d'autre.
    pub fn reveal(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or_default()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.fill(0);
        black_box(&self.0);
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

fn target(name: &str) -> io::Result<Vec<u16>> {
    wide(format!("TeraPhotoStudio/{name}"))
}

/// Range une clé, à la place de la précédente. Elle ne suit pas un compte itinérant.
pub fn save(name: &str, secret: &Secret) -> io::Result<()> {
    let (mut target, mut user) = (target(name)?, wide(USER)?);
    let mut blob = secret.0.clone();
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_mut_ptr()),
        ..Default::default()
    };
    // SAFETY: les textes et la clé cités par `entry` vivent jusqu'à la fin de l'appel, qui les
    // copie.
    let done = unsafe { CredWriteW(&raw const entry, 0) };
    blob.fill(0);
    black_box(&blob);
    done.map_err(failed)
}

/// Clé rangée sous ce nom, ou `None`.
pub fn load(name: &str) -> io::Result<Option<Secret>> {
    let target = target(name)?;
    let mut found: *mut CREDENTIALW = null_mut();
    // SAFETY: `target` finit par zéro ; Windows remplit `found` d'une adresse à rendre plus bas.
    let read = unsafe {
        CredReadW(
            PCWSTR(target.as_ptr()),
            CRED_TYPE_GENERIC,
            None,
            &raw mut found,
        )
    };
    if let Err(e) = read {
        return if e.code() == ERROR_NOT_FOUND.to_hresult() {
            Ok(None)
        } else {
            Err(failed(e))
        };
    }
    // SAFETY: l'appel a réussi : `found` désigne une fiche valable, dont la clé a la longueur
    // annoncée. Elle est effacée sur place, puis rendue une seule fois.
    let bytes = unsafe {
        let entry = &*found;
        let length = entry.CredentialBlobSize as usize;
        let bytes = if entry.CredentialBlob.is_null() {
            Vec::new()
        } else {
            let blob = std::slice::from_raw_parts_mut(entry.CredentialBlob, length);
            let copy = blob.to_vec();
            blob.fill(0);
            copy
        };
        CredFree(found.cast());
        bytes
    };
    let kept = Secret(bytes);
    // Une fiche écrite par un autre programme n'est pas une clé.
    Ok(Secret::new(kept.reveal()))
}

/// Efface toutes les clés dont le nom commence ainsi : `""` pour celles de toute l'application,
/// quand l'utilisateur efface aussi ses données à la désinstallation.
pub fn forget_all(start: &str) -> io::Result<()> {
    let filter = target(&format!("{start}*"))?;
    let (mut count, mut list) = (0, null_mut());
    // SAFETY: `filter` finit par zéro ; Windows remplit `list` d'une adresse à rendre plus bas.
    let found =
        unsafe { CredEnumerateW(PCWSTR(filter.as_ptr()), None, &raw mut count, &raw mut list) };
    if let Err(e) = found {
        return if e.code() == ERROR_NOT_FOUND.to_hresult() {
            Ok(())
        } else {
            Err(failed(e))
        };
    }
    // SAFETY: l'appel a réussi : `list` désigne `count` adresses de fiches valables, rendues en
    // une seule fois après le dernier usage.
    unsafe {
        let mut done = Ok(());
        for entry in std::slice::from_raw_parts(list, count as usize) {
            let name = PCWSTR((**entry).TargetName.0);
            if let Err(e) = CredDeleteW(name, (**entry).Type, None) {
                done = Err(failed(e));
            }
        }
        CredFree(list.cast());
        done
    }
}

/// Efface une clé. Déjà absente : rien à faire.
pub fn forget(name: &str) -> io::Result<()> {
    let target = target(name)?;
    // SAFETY: `target` finit par zéro et vit pendant l'appel.
    match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Err(e) if e.code() != ERROR_NOT_FOUND.to_hresult() => Err(failed(e)),
        _ => Ok(()),
    }
}

/// Demande une clé dans la boîte d'identification de Windows. `None` : l'utilisateur a fermé la
/// boîte. Un texte qui n'a pas la forme d'une clé est une erreur `InvalidInput`.
///
/// `window` : fenêtre au-dessus de laquelle l'ouvrir, ou zéro.
pub fn prompt(window: isize, title: &str, message: &str) -> io::Result<Option<Secret>> {
    let short = |t: &str, most: usize| wide(t.chars().take(most).collect::<String>());
    let title = short(title, CREDUI_MAX_CAPTION_LENGTH as usize - 1)?;
    let message = short(message, 1000)?;
    let place = wide("TeraPhotoStudio")?;
    let info = CREDUI_INFOW {
        cbSize: size_of::<CREDUI_INFOW>() as u32,
        hwndParent: HWND(window as *mut _),
        pszMessageText: PCWSTR(message.as_ptr()),
        pszCaptionText: PCWSTR(title.as_ptr()),
        ..Default::default()
    };
    let mut user = [0u16; 64];
    for (to, from) in user.iter_mut().zip(USER.encode_utf16()) {
        *to = from;
    }
    let mut typed = [0u16; LONGEST + 1];
    // Le nom est déjà rempli et figé ; Windows ne garde rien lui-même.
    let flags = CREDUI_FLAGS_GENERIC_CREDENTIALS
        | CREDUI_FLAGS_ALWAYS_SHOW_UI
        | CREDUI_FLAGS_DO_NOT_PERSIST
        | CREDUI_FLAGS_KEEP_USERNAME;
    // SAFETY: les textes finissent par zéro et vivent pendant l'appel ; chaque tampon est passé
    // avec sa vraie longueur.
    let answer = unsafe {
        CredUIPromptForCredentialsW(
            Some(&raw const info),
            PCWSTR(place.as_ptr()),
            None,
            0,
            &mut user,
            &mut typed,
            None,
            flags,
        )
    };
    let length = typed.iter().position(|c| *c == 0).unwrap_or(0);
    let mut text = String::from_utf16(&typed[..length]).unwrap_or_default();
    typed.fill(0);
    black_box(&typed);
    let secret = Secret::new(&text);
    // Même longueur, que des zéros : la place où la clé se trouvait est réécrite.
    let zeros = "0".repeat(text.len());
    text.replace_range(.., &zeros);
    black_box(&text);
    match answer {
        NO_ERROR => secret
            .map(Some)
            .ok_or_else(|| ErrorKind::InvalidInput.into()),
        ERROR_CANCELLED => Ok(None),
        other => Err(io::Error::from_raw_os_error(other.0.cast_signed())),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_key_never_shows_itself() {
        let key = Secret::new(" essai-0123456789 \n").unwrap();
        assert_eq!(key.reveal(), "essai-0123456789");
        assert!(!format!("{key:?}").contains("essai"));
        for bad in [
            "",
            "court",
            "deux mots ici",
            "clé-accentuée",
            "a\r\nX-Autre: b",
        ] {
            assert!(Secret::new(bad).is_none(), "{bad:?}");
        }
        assert!(Secret::new(&"a".repeat(LONGEST + 1)).is_none());
    }

    #[test]
    fn windows_keeps_replaces_and_forgets_a_key() {
        let name = format!("essai-{}", std::process::id());
        assert!(load(&name).unwrap().is_none());
        for value in ["premiere-cle", "seconde-cle"] {
            save(&name, &Secret::new(value).unwrap()).unwrap();
            assert_eq!(load(&name).unwrap().unwrap().reveal(), value);
        }
        forget(&name).unwrap();
        forget(&name).unwrap();
        assert!(load(&name).unwrap().is_none());
    }

    #[test]
    fn all_the_keys_of_one_place_leave_together() {
        // Seulement sous ce nom d'essai : jamais les vraies clés de l'utilisateur.
        let place = format!("essai-tout-{}/", std::process::id());
        let beside = format!("essai-voisin-{}", std::process::id());
        let key = Secret::new("premiere-cle").unwrap();
        for name in [format!("{place}un"), format!("{place}deux"), beside.clone()] {
            save(&name, &key).unwrap();
        }
        forget_all(&place).unwrap();
        forget_all(&place).unwrap();
        assert!(load(&format!("{place}un")).unwrap().is_none());
        assert!(load(&format!("{place}deux")).unwrap().is_none());
        assert!(load(&beside).unwrap().is_some());
        forget(&beside).unwrap();
    }
}
