use crate::Erreur;

/// Une variable de calculatrice : programme, AppVar...
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fichier {
    /// nom sur la calculatrice, 8 octets au plus
    pub nom: Vec<u8>,
    /// voir les constantes `PROGRAMME`...
    pub genre: u8,
    pub version: u8,
    pub archive: bool,
    /// contenu tel que la calculatrice le garde, taille en tete comprise
    pub contenu: Vec<u8>,
}

impl Fichier {
    pub const PROGRAMME: u8 = 5;
    pub const PROGRAMME_PROTEGE: u8 = 6;
    pub const APPVAR: u8 = 21;

    /// Lit un .8xp, .8xv ou un groupe .8xg, qui en contient plusieurs.
    pub fn lire(d: &[u8]) -> Result<Vec<Self>, Erreur> {
        let mot = |i: usize| d.get(i..i + 2).map(|m| u16::from_le_bytes([m[0], m[1]]) as usize);
        if !d.starts_with(b"**TI83F*") {
            return Err(Erreur::Fichier("pas un fichier de TI-83/84"));
        }
        let fin = 55 + mot(53).ok_or(Erreur::Fichier("coupe"))?;
        let somme = mot(fin).ok_or(Erreur::Fichier("coupe"))?;
        if d[55..fin].iter().fold(0u16, |s, &o| s.wrapping_add(o as u16)) as usize != somme {
            return Err(Erreur::Fichier("somme de controle fausse"));
        }
        let (mut i, mut tout) = (55, vec![]);
        while i < fin {
            // entete 13 (avec version et archive), taille, genre, nom, version, archive, taille
            let e = d[i..fin].get(..17).filter(|e| e[0] == 13).ok_or(Erreur::Fichier("entree inconnue"))?;
            let n = u16::from_le_bytes([e[2], e[3]]) as usize;
            let contenu = d[i + 17..fin].get(..n).ok_or(Erreur::Fichier("entree coupee"))?.to_vec();
            let nom = e[5..13].iter().copied().take_while(|&o| o != 0).collect();
            tout.push(Self { nom, genre: e[4], version: e[13], archive: e[14] & 0x80 != 0, contenu });
            i += 17 + n;
        }
        Ok(tout)
    }

    /// Le fichier .8x* qui contient cette variable, relisible par [`Self::lire`] et TI Connect CE.
    pub fn ecrire(&self) -> Vec<u8> {
        let taille = (self.contenu.len() as u16).to_le_bytes();
        let mut c = vec![13, 0, taille[0], taille[1], self.genre];
        c.extend(self.nom.iter().copied().chain(std::iter::repeat(0)).take(8));
        c.extend([self.version, if self.archive { 0x80 } else { 0 }, taille[0], taille[1]]);
        c.extend(&self.contenu);
        let mut d = b"**TI83F*\x1a\x0a\0".to_vec();
        d.resize(53, 0);
        d.extend((c.len() as u16).to_le_bytes());
        d.extend(&c);
        d.extend(c.iter().fold(0u16, |s, &o| s.wrapping_add(o as u16)).to_le_bytes());
        d
    }
}

#[cfg(test)]
mod essais {
    use super::*;

    #[test]
    fn aller_retour() {
        let f = Fichier { nom: b"ABC".to_vec(), genre: Fichier::APPVAR, version: 11, archive: true, contenu: (0..700).map(|i| i as u8).collect() };
        assert_eq!(Fichier::lire(&f.ecrire()).unwrap(), [f]);
    }

    fn groupe(noms: &[&[u8]]) -> Vec<u8> {
        let mut c = vec![];
        for n in noms {
            c.extend([13, 0, 3, 0, 21]);
            c.extend(n.iter().copied().chain(std::iter::repeat(0)).take(8));
            c.extend([0, 0x80, 3, 0, 1, 0, 42]);
        }
        let mut d = b"**TI83F*\x1a\x0a\0".to_vec();
        d.resize(53, 0);
        d.extend((c.len() as u16).to_le_bytes());
        d.extend(&c);
        d.extend(c.iter().map(|&o| o as u16).sum::<u16>().to_le_bytes());
        d
    }

    #[test]
    fn un_groupe() {
        let f = Fichier::lire(&groupe(&[b"A", b"LCDDRVCE"])).unwrap();
        assert_eq!((f.len(), &f[1].nom[..], f[0].archive, &f[0].contenu[..]), (2, &b"LCDDRVCE"[..], true, &[1, 0, 42][..]));
    }

    #[test]
    fn jamais_de_panique() {
        let bon = groupe(&[b"A", b"B"]);
        for n in 0..bon.len() {
            assert!(Fichier::lire(&bon[..n]).is_err());
        }
        for i in 0..bon.len() {
            let mut d = bon.clone();
            d[i] ^= 0xFF;
            let _ = Fichier::lire(&d);
        }
    }
}
