//! L'icone pres de l'horloge, son menu, les notifications, et ce que Windows annonce (verrouillage, fermeture).
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

use crate::langue::t;
use crate::tray::{Icone, Signal};

const CLASSE: PCWSTR = w!("TiScreenTurboTray");
const CLIC: u32 = WM_APP + 1;
const MONTRER: u32 = WM_APP + 2;
const RAFRAICHIR: u32 = WM_APP + 3;
const NOTIFIER: u32 = WM_APP + 4;
const BULLE_CLIQUEE: u32 = WM_USER + 5;

static FENETRE: AtomicIsize = AtomicIsize::new(0);
static ETAT: Mutex<(Icone, &str)> = Mutex::new((Icone::Grise, ""));
static BULLE: Mutex<String> = Mutex::new(String::new());
static REACTION: OnceLock<Box<dyn Fn(Signal) + Send + Sync>> = OnceLock::new();
static RETOUR: OnceLock<u32> = OnceLock::new();

/// Montre la fenetre de l'app deja lancee. Faux si elle ne repond pas.
pub fn reveiller() -> bool {
    unsafe {
        let Ok(h) = FindWindowW(CLASSE, None) else { return false };
        let mut p = 0;
        GetWindowThreadProcessId(h, Some(&mut p));
        let _ = AllowSetForegroundWindow(p);
        PostMessageW(Some(h), MONTRER, WPARAM(0), LPARAM(0)).is_ok()
    }
}

/// Demande a l'app deja lancee de quitter, comme quand Windows se ferme, et attend qu'elle ait fini.
pub fn renvoyer() {
    unsafe {
        let Ok(h) = FindWindowW(CLASSE, None) else { return };
        let mut p = 0;
        GetWindowThreadProcessId(h, Some(&mut p));
        let Ok(processus) = OpenProcess(PROCESS_SYNCHRONIZE, false, p) else { return };
        let _ = PostMessageW(Some(h), WM_ENDSESSION, WPARAM(1), LPARAM(0));
        WaitForSingleObject(processus, 15_000);
        let _ = CloseHandle(processus);
    }
}

/// A appeler une fois.
pub fn lancer(f: impl Fn(Signal) + Send + Sync + 'static) {
    let _ = REACTION.set(Box::new(f));
    std::thread::spawn(|| unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let _ = RETOUR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(recevoir), hInstance: module.into(), lpszClassName: CLASSE, ..Default::default() });
        let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), CLASSE, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(module.into()), None) else { return };
        FENETRE.store(h.0 as isize, Ordering::Release);
        let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        poser(h, NIM_ADD);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
}

fn poster(m: u32) {
    let h = FENETRE.load(Ordering::Acquire);
    if h != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(h as _)), m, WPARAM(0), LPARAM(0)) };
    }
}

pub fn montrer(i: Icone, texte: &'static str) {
    let mut e = ETAT.lock().unwrap();
    if *e != (i, texte) {
        *e = (i, texte);
        drop(e);
        poster(RAFRAICHIR);
    }
}

pub fn notifier(texte: &str) {
    *BULLE.lock().unwrap() = texte.into();
    poster(NOTIFIER);
}

/// Sans ca, l'icone reste affichee jusqu'au passage de la souris.
pub fn retirer() {
    let h = FENETRE.load(Ordering::Acquire);
    if h != 0 {
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &donnees(HWND(h as _))) };
    }
}

fn copier(vers: &mut [u16], t: &str) {
    let n = vers.len() - 1;
    for (v, c) in vers[..n].iter_mut().zip(t.encode_utf16()) {
        *v = c;
    }
}

fn donnees(h: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() }
}

unsafe fn poser(h: HWND, action: NOTIFY_ICON_MESSAGE) {
    let (icone, texte) = *ETAT.lock().unwrap();
    let mut d = donnees(h);
    d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    d.uCallbackMessage = CLIC;
    copier(&mut d.szTip, if texte.is_empty() { "TI-SCREEN-TURBO" } else { texte });
    unsafe {
        d.hIcon = dessiner(icone).unwrap_or_default();
        let _ = Shell_NotifyIconW(action, &d);
        let _ = DestroyIcon(d.hIcon);
    }
}

fn dessiner(i: Icone) -> Option<HICON> {
    let n = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let bgra = i.dessiner(n);
    unsafe {
        let couleur = CreateBitmap(n, n, 1, 32, Some(bgra.as_ptr().cast()));
        let masque = CreateBitmap(n, n, 1, 1, Some(vec![0u8; (n * n) as usize].as_ptr().cast()));
        let r = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: masque, hbmColor: couleur, ..Default::default() });
        let _ = DeleteObject(couleur.into());
        let _ = DeleteObject(masque.into());
        r.ok()
    }
}

unsafe fn menu(h: HWND) -> Option<Signal> {
    unsafe {
        let m = CreatePopupMenu().ok()?;
        let _ = AppendMenuW(m, MF_STRING, 1, &HSTRING::from(t("Open")));
        match ETAT.lock().unwrap().0 {
            Icone::Direct => { let _ = AppendMenuW(m, MF_STRING, 2, &HSTRING::from(t("Stop"))); }
            Icone::Arretee => { let _ = AppendMenuW(m, MF_STRING, 2, &HSTRING::from(t("Start"))); }
            _ => {}
        }
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_STRING, 3, &HSTRING::from(t("Quit")));
        let _ = SetMenuDefaultItem(m, 1, 0);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // sans ca, le menu ne se ferme pas en cliquant ailleurs
        let _ = SetForegroundWindow(h);
        let choix = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, h, None).0;
        let _ = DestroyMenu(m);
        [Signal::Ouvrir, Signal::Basculer, Signal::Quitter].into_iter().nth((choix as usize).checked_sub(1)?)
    }
}

extern "system" fn recevoir(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let dire = |s| if let Some(f) = REACTION.get() { f(s) };
    unsafe {
        match m {
            CLIC => match l.0 as u32 {
                WM_LBUTTONUP | BULLE_CLIQUEE => dire(Signal::Ouvrir),
                WM_RBUTTONUP => {
                    if let Some(s) = menu(h) {
                        dire(s);
                    }
                }
                _ => {}
            },
            MONTRER => dire(Signal::Ouvrir),
            RAFRAICHIR => poser(h, NIM_MODIFY),
            NOTIFIER => {
                let mut d = donnees(h);
                d.uFlags = NIF_INFO;
                d.dwInfoFlags = NIIF_RESPECT_QUIET_TIME;
                copier(&mut d.szInfoTitle, "TI-SCREEN-TURBO");
                copier(&mut d.szInfo, &BULLE.lock().unwrap());
                let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
            }
            WM_WTSSESSION_CHANGE => match w.0 as u32 {
                WTS_SESSION_LOCK => dire(Signal::Verrou(true)),
                WTS_SESSION_UNLOCK => dire(Signal::Verrou(false)),
                _ => {}
            },
            WM_ENDSESSION if w.0 != 0 => dire(Signal::Fin),
            // l'explorateur a redemarre : il a oublie l'icone
            m if RETOUR.get() == Some(&m) => poser(h, NIM_ADD),
            _ => return DefWindowProcW(h, m, w, l),
        }
    }
    LRESULT(0)
}
