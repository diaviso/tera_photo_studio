//! Ordinateur et session : matériel, langue, fenêtre déjà ouverte.

use std::ffi::c_void;
use std::io;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetWindowThreadProcessId, MB_ICONERROR, MB_SETFOREGROUND,
    MessageBoxW, SW_RESTORE, SetForegroundWindow, ShowWindow, WM_CLOSE,
};
use windows::core::{PCWSTR, w};

use crate::wide;

#[derive(Clone, Debug)]
pub struct Gpu {
    pub name: String,
    /// Identifiant PCI du fabricant.
    pub vendor: u32,
    pub memory: u64,
}

/// Cartes graphiques réelles, sans le rendu logiciel de Windows.
pub fn gpus() -> Vec<Gpu> {
    let mut found = Vec::new();
    // SAFETY: interfaces COM possédées ici et libérées par leur type.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return found;
        };
        for i in 0..16 {
            let Ok(adapter) = factory.EnumAdapters1(i) else {
                break;
            };
            let Ok(d) = adapter.GetDesc1() else {
                continue;
            };
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 {
                found.push(Gpu {
                    name: text(&d.Description),
                    vendor: d.VendorId,
                    memory: d.DedicatedVideoMemory as u64,
                });
            }
        }
    }
    found
}

fn text(units: &[u16]) -> String {
    let end = units.iter().position(|c| *c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end]).trim().to_owned()
}

fn registry(key: &str, value: &str) -> Option<String> {
    let (key, value) = (wide(key).ok()?, wide(value).ok()?);
    let mut buffer = [0u16; 256];
    let mut bytes = size_of_val(&buffer) as u32;
    // SAFETY: textes terminés par zéro ; `bytes` annonce la taille réelle du tampon.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            Some(&raw mut bytes),
        )
        .ok()
        .ok()?;
    }
    Some(text(&buffer)).filter(|t| !t.is_empty())
}

pub fn cpu_name() -> Option<String> {
    let key = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    registry(key, "ProcessorNameString")
}

/// Nom et numéro de version de Windows.
pub fn windows_version() -> (String, String) {
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = registry(key, "CurrentBuildNumber").unwrap_or_else(|| "0".into());
    let mut name = registry(key, "ProductName").unwrap_or_else(|| "Windows".into());
    // Windows 11 garde « Windows 10 » dans cette valeur.
    if build.parse::<u32>().is_ok_and(|b| b >= 22_000) {
        name = name.replace("Windows 10", "Windows 11");
    }
    (name, build)
}

/// Mémoire vive installée, en octets.
pub fn memory() -> u64 {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `dwLength` annonce la taille réelle de la structure.
    match unsafe { GlobalMemoryStatusEx(&raw mut m) } {
        Ok(()) => m.ullTotalPhys,
        Err(_) => 0,
    }
}

/// `true` si Windows est en français.
pub fn speaks_french() -> bool {
    // SAFETY: aucun argument, aucun pointeur.
    let language = unsafe { GetUserDefaultUILanguage() };
    language & 0x3ff == 0x0c
}

/// Ramène devant la fenêtre qui porte ce titre. `false` si elle n'existe pas.
pub fn focus_window(title: &str) -> bool {
    let Ok(title) = wide(title) else {
        return false;
    };
    // SAFETY: texte terminé par zéro ; la fenêtre rendue peut disparaître sans danger.
    unsafe {
        let Ok(window) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) else {
            return false;
        };
        let _ = ShowWindow(window, SW_RESTORE);
        SetForegroundWindow(window).as_bool()
    }
}

/// Protège la fenêtre technique dont dépend la boucle d'évènements de Tauri (tao 0.38).
/// Une demande de fermeture la détruirait : l'application n'entendrait plus rien et resterait
/// en mémoire, sans fenêtre. À appeler sur le fil des fenêtres. `false` si elle est introuvable.
pub fn keep_event_window() -> bool {
    unsafe extern "system" fn guard(
        window: HWND,
        message: u32,
        wide: WPARAM,
        long: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        if message == WM_CLOSE {
            return LRESULT(0);
        }
        // SAFETY: message reçu de Windows et transmis tel quel à la suite de la chaîne.
        unsafe { DefSubclassProc(window, message, wide, long) }
    }
    let mut last = None;
    // SAFETY: noms de classe fixes ; `guard` est une fonction, donc toujours valide, et la
    // fenêtre appartient au fil courant, comme l'exige Windows.
    unsafe {
        while let Ok(found) = FindWindowExW(None, last, w!("Tao Thread Event Target"), None) {
            if GetWindowThreadProcessId(found, None) == GetCurrentThreadId() {
                return SetWindowSubclass(found, Some(guard), 1, 0).as_bool();
            }
            last = Some(found);
        }
    }
    false
}

/// Teinte la barre de titre (Windows 11). Sans effet ailleurs.
pub fn tint_title(window: isize, [red, green, blue]: [u8; 3]) {
    let colour = u32::from_le_bytes([red, green, blue, 0]);
    // SAFETY: quatre octets lus, taille annoncée ; une fenêtre disparue rend une erreur.
    unsafe {
        let _ = DwmSetWindowAttribute(
            HWND(window as *mut _),
            DWMWA_CAPTION_COLOR,
            (&raw const colour).cast(),
            size_of::<u32>() as u32,
        );
    }
}

/// Message d'erreur quand la fenêtre ne peut pas s'ouvrir.
pub fn error_box(title: &str, message: &str) -> io::Result<()> {
    let (title, message) = (wide(title)?, wide(message)?);
    // SAFETY: textes terminés par zéro, vivants pendant l'appel ; aucune fenêtre parente.
    unsafe {
        MessageBoxW(
            None::<HWND>,
            PCWSTR(message.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
    Ok(())
}
