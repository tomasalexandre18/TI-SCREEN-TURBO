use std::sync::atomic::AtomicBool;

pub fn pret() -> bool {
    true
}

pub fn installer(_arret: &AtomicBool) -> Result<bool, String> {
    Ok(true)
}
