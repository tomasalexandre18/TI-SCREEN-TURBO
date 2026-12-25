//! Verifie que TITURBO dit bien a Windows d'utiliser WinUSB. TITURBO doit etre ouvert, et l'app du PC fermee.
use nusb::MaybeFuture;
use nusb::transfer::{ControlIn, ControlType, Recipient};
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let info = nusb::list_devices().wait()?.find(|d| (d.vendor_id(), d.product_id()) == (0x1337, 1)).ok_or("TITURBO absent")?;
    println!("version {:04X}, nom {:?}, fabricant {:?}", info.device_version(), info.product_string(), info.manufacturer_string());
    let i = info.open().wait()?.claim_interface(0).wait()?;
    let lire = |t, r, request, value, index, length| {
        i.control_in(ControlIn { control_type: t, recipient: r, request, value, index, length }, Duration::from_secs(1)).wait()
    };
    // Windows vise l'interface pour les reglages, mais WinUSB l'interdit aux programmes : TITURBO accepte les deux
    let (std, ms, app) = (ControlType::Standard, ControlType::Vendor, Recipient::Device);
    let mut bon = true;
    let mut voir = |nom: &str, r: Result<Vec<u8>, _>, taille: usize, texte: &str| {
        let r: Result<Vec<u8>, nusb::transfer::TransferError> = r;
        let ok = r.as_ref().is_ok_and(|d| {
            d.len() == taille && String::from_utf8_lossy(d).replace('\0', "").contains(texte)
        });
        println!("{} {nom} : {}", if ok { "OK " } else { "NON" }, r.map_or_else(|e| e.to_string(), |d| format!("{} octets", d.len())));
        bon &= ok;
    };
    voir("chaine 0xEE", lire(std, app, 6, 0x03EE, 0, 18), 18, "MSFT100");
    voir("chaine 0xEE, longue", lire(std, app, 6, 0x03EE, 0, 255), 18, "MSFT100");
    voir("pilote, debut", lire(ms, app, 1, 0, 4, 16), 16, "(");
    voir("pilote", lire(ms, app, 1, 0, 4, 40), 40, "WINUSB");
    voir("reglages, debut", lire(ms, app, 1, 0, 5, 10), 10, "");
    voir("reglages", lire(ms, app, 1, 0, 5, 146), 146, "DeviceInterfaceGUIDs");
    voir("nom", lire(std, app, 6, 0x0302, 0x0409, 255), 20, "TI-SCREEN");
    if bon { Ok(()) } else { Err("reponses incorrectes".into()) }
}
