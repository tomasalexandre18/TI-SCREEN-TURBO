//! Clavier et souris envoyes a Windows.
use crate::clavier::{Bouton, Entree};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// La touche qui porte cette lettre sur le clavier de l'utilisateur. Rien s'il faut aussi maj ou alt gr.
pub fn porte(lettre: u16) -> Option<u16> {
    let v = unsafe { VkKeyScanW(lettre) };
    if v == -1 || v >> 8 != 0 {
        return None;
    }
    Some(unsafe { MapVirtualKeyW(v as u32 & 255, MAPVK_VK_TO_VSC) } as u16).filter(|&c| c != 0)
}

pub fn injecter(entrees: &[Entree]) {
    let clavier = |scan, drapeaux, enfoncee: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: scan, dwFlags: if enfoncee { drapeaux } else { drapeaux | KEYEVENTF_KEYUP }, ..Default::default() } },
    };
    let souris = |mi| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
    let i: Vec<INPUT> = entrees.iter().map(|&e| match e {
        Entree::Touche(p, x) => clavier(p.code, if p.etendue { KEYEVENTF_SCANCODE | KEYEVENTF_EXTENDEDKEY } else { KEYEVENTF_SCANCODE }, x),
        Entree::Lettre(c, x) => clavier(c, KEYEVENTF_UNICODE, x),
        Entree::Clic(b, x) => souris(MOUSEINPUT {
            dwFlags: match (b, x) {
                (Bouton::Gauche, true) => MOUSEEVENTF_LEFTDOWN,
                (Bouton::Gauche, false) => MOUSEEVENTF_LEFTUP,
                (Bouton::Droit, true) => MOUSEEVENTF_RIGHTDOWN,
                (Bouton::Droit, false) => MOUSEEVENTF_RIGHTUP,
                (Bouton::Milieu, true) => MOUSEEVENTF_MIDDLEDOWN,
                (Bouton::Milieu, false) => MOUSEEVENTF_MIDDLEUP,
            },
            ..Default::default()
        }),
        Entree::Molette(n) => souris(MOUSEINPUT { mouseData: n as u32, dwFlags: MOUSEEVENTF_WHEEL, ..Default::default() }),
        Entree::Bouger(dx, dy) => souris(MOUSEINPUT { dx, dy, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() }),
    }).collect();
    unsafe { SendInput(&i, size_of::<INPUT>() as i32) };
}
