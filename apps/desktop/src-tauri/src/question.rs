//! Boîte de Windows à deux boutons, où la touche Entrée garde la protection.
//!
//! La bibliothèque des autres boîtes met « oui » d'office ; ici, un oubli ne doit rien lever.

use tauri::WebviewWindow;
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TD_WARNING_ICON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_POSITION_RELATIVE_TO_WINDOW, TDF_SIZE_TO_CONTENT,
    TaskDialogIndirect,
};
use windows::Win32::UI::WindowsAndMessaging::{IDCANCEL, IDOK};
use windows::core::{HSTRING, PCWSTR};

/// Vrai seulement si l'utilisateur a choisi `yes`. Une boîte qui ne s'ouvre pas dit non.
#[allow(unsafe_code)]
pub fn ask(window: Option<&WebviewWindow>, title: &str, text: &str, [yes, no]: [&str; 2]) -> bool {
    // La question d'abord, en grand ; l'explication dessous.
    let (question, rest) = text.split_once("\n\n").unwrap_or((text, ""));
    let [title, question, rest, yes, no] = [title, question, rest, yes, no].map(HSTRING::from);
    let button = |id: i32, text: &HSTRING| TASKDIALOG_BUTTON {
        nButtonID: id,
        pszButtonText: PCWSTR(text.as_ptr()),
    };
    let buttons = [button(IDOK.0, &yes), button(IDCANCEL.0, &no)];
    let config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: window.and_then(|w| w.hwnd().ok()).unwrap_or_default(),
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION
            | TDF_POSITION_RELATIVE_TO_WINDOW
            | TDF_SIZE_TO_CONTENT,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        Anonymous1: TASKDIALOGCONFIG_0 {
            pszMainIcon: TD_WARNING_ICON,
        },
        pszMainInstruction: PCWSTR(question.as_ptr()),
        pszContent: PCWSTR(rest.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        nDefaultButton: IDCANCEL.0,
        ..Default::default()
    };
    let mut chosen = IDCANCEL.0;
    // SAFETY: les textes et les boutons cités par `config` vivent jusqu'à la fin de l'appel,
    // qui ne rend la main qu'une fois la boîte fermée.
    let shown = unsafe { TaskDialogIndirect(&raw const config, Some(&raw mut chosen), None, None) };
    shown.is_ok() && chosen == IDOK.0
}
