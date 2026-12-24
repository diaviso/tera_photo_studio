//! Pixels des aperçus : mémoire partagée avec la page, en lecture seule pour elle
//! (ADR-01). Quatre emplacements tournent ; chacun porte le numéro de sa demande, que
//! la page vérifie avant et après sa copie.

use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering, fence};
use std::sync::mpsc::channel;

use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY, ICoreWebView2_17, ICoreWebView2Environment12,
    ICoreWebView2ProcessFailedEventHandler, ICoreWebView2SharedBuffer,
};
use webview2_com::ProcessFailedEventHandler;
use windows_core::{HSTRING, Interface};

/// Plus grand aperçu accepté par le cœur : 3840 × 2400, quatre octets par pixel.
const PIXELS: usize = 3840 * 2400 * 4;
/// Numéro de la demande, puis remplissage : les pixels commencent alignés.
const HEADER: usize = 64;
const SLOT: usize = HEADER + PIXELS;
const SLOTS: usize = 4;

thread_local! {
    /// Gardé par le fil de la fenêtre, seul à parler à WebView2.
    static BUFFER: RefCell<Option<ICoreWebView2SharedBuffer>> = const { RefCell::new(None) };
}

#[derive(Default)]
pub struct Shared(Mutex<State>);

#[derive(Default)]
struct State {
    /// Adresse du début, 0 tant que la page n'a rien demandé.
    base: usize,
    next: usize,
}

/// Si le programme d'affichage s'arrête, la page se recharge ; les travaux continuent.
#[allow(unsafe_code)]
fn reload() -> ICoreWebView2ProcessFailedEventHandler {
    ProcessFailedEventHandler::create(Box::new(|page, event| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        // SAFETY: objets fournis par WebView2 pour la durée de cet appel.
        unsafe {
            if let Some(event) = event {
                event.ProcessFailedKind(&mut kind)?;
            }
            match page {
                Some(p) if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => {
                    p.Reload()
                }
                _ => Ok(()),
            }
        }
    }))
}

#[allow(unsafe_code)]
fn create(webview: &tauri::webview::PlatformWebview) -> windows_core::Result<usize> {
    let known = BUFFER.with_borrow(Clone::clone);
    let first = known.is_none();
    // SAFETY: appels COM documentés, sur le fil de la fenêtre ; `base` reçoit l'adresse
    // d'une zone de SLOT * SLOTS octets, valable tant que `BUFFER` garde l'objet.
    unsafe {
        let buffer = match known {
            Some(b) => b,
            None => webview
                .environment()
                .cast::<ICoreWebView2Environment12>()?
                .CreateSharedBuffer((SLOT * SLOTS) as u64)?,
        };
        let mut base = std::ptr::null_mut();
        buffer.Buffer(&mut base)?;
        let page = webview.controller().CoreWebView2()?;
        page.cast::<ICoreWebView2_17>()?.PostSharedBufferToScript(
            &buffer,
            COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
            &HSTRING::from("{}"),
        )?;
        if first {
            page.add_ProcessFailed(&reload(), &mut 0)?;
        }
        BUFFER.set(Some(buffer));
        Ok(base as usize)
    }
}

impl Shared {
    /// Envoie la mémoire à la page. Sans danger si la page se recharge.
    pub fn connect(&self, window: &WebviewWindow) -> bool {
        let (send, receive) = channel();
        let asked = window.with_webview(move |webview| {
            let _ = send.send(create(&webview));
        });
        let base = match (asked, receive.recv()) {
            (Ok(()), Ok(Ok(base))) if base != 0 => base,
            _ => return false,
        };
        self.0.lock().is_ok_and(|mut state| {
            state.base = base;
            true
        })
    }

    /// Copie un aperçu et rend la position de ses pixels.
    #[allow(unsafe_code)]
    pub fn write(&self, generation: u32, pixels: &[u8]) -> Option<u32> {
        let mut state = self.0.lock().ok()?;
        if state.base == 0 || pixels.len() > PIXELS {
            return None;
        }
        let at = state.next * SLOT;
        state.next = (state.next + 1) % SLOTS;
        // SAFETY: `at + HEADER + pixels.len()` reste dans la zone (vérifié ci-dessus),
        // l'en-tête est aligné, et le verrou garantit un seul écrivain.
        unsafe {
            let slot = (state.base + at) as *mut u8;
            let header = &*slot.cast::<AtomicU32>();
            header.store(0, Ordering::SeqCst);
            fence(Ordering::SeqCst);
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), slot.add(HEADER), pixels.len());
            fence(Ordering::SeqCst);
            header.store(generation, Ordering::SeqCst);
        }
        u32::try_from(at + HEADER).ok()
    }
}
