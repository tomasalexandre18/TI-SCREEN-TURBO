// genere par calculatrice/assembler.py
const A_SPECIAL: u8 = 4;
const A_COPIE: [u8; 4] = [8, 12, 16, 20];
const A_COPIE_V: u8 = 24;
const A_JOINT: [u8; 4] = [34, 50, 54, 58];
const A_JOINT_V: u8 = 62;
const A_SAUT: u8 = 79;
const A_RELANCE: u8 = 227;
/// saut de n pixels : A_SAUTS + 18 - 2n
const A_SAUTS: u8 = 231;
const A_PLAGE: [u8; 6] = [91, 100, 109, 0, 118, 0];
/// decalage vers la fin de la colonne
const A_GLISSE: u8 = 135;
const A_VECTEUR_G: u32 = 14879336;
const A_PLAGE_P: u8 = 139;
const A_TABLE_V: u8 = 131;
const A_TABLE_J: u8 = 127;
const A_MOUV: [u8; 5] = [143, 163, 183, 203, 223];
const A_VECTEUR: [u32; 5] = [14878866, 14878886, 14878906, 14878926, 14879305];
