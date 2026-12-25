// TI-SCREEN turbo : usbdrvce s'occupe du branchement, decodeur.fasmg recoit et dessine.
#include <string.h>
#include <tice.h>
#include <ti/info.h>
#include <sys/power.h>
#include <sys/rtc.h>
#include <keypadc.h>
#include <usbdrvce.h>
#include <lcddrvce.h>
#include "usb_header.h"
#include "decodeur.h"
#include "accueil.h"

#define VRAM ((uint8_t *)0xD40000)
#define TAILLE_VRAM 153600u
#define FIFO0_CFG (*(volatile uint8_t *)0xE201AC)

// adresses fixees dans decodeur.fasmg
#define traiter ((uint8_t (*)(void))0xD08500)

static void preparer(void) {
    memcpy((void *)0xD08500, CODE_LENT, sizeof CODE_LENT);
    memcpy((void *)0xE30800, CODE_RAPIDE, sizeof CODE_RAPIDE);
}

// La dalle balaie colonne par colonne : on la remplit dans le meme sens, sinon la coupure est en diagonale.
// La memoire d'ecran contient donc 320 colonnes de 240 pixels.
static void colonnes(bool oui) {
    lcd_SetRamAccessOrder(oui ? LCD_MADCTL_DEFAULT ^ LCD_MV : LCD_MADCTL_DEFAULT);
    lcd_SetColumnAddress(0, oui ? LCD_HEIGHT - 1 : LCD_WIDTH - 1);
    lcd_SetRowAddress(0, oui ? LCD_WIDTH - 1 : LCD_HEIGHT - 1);
}

#define REG(a) (*(volatile uint8_t *)(0xE20000 + (a)))

// Le PC s'est arrete au milieu d'un bloc : on jette le morceau, sinon la suite serait lue decalee et des pixels
// seraient executes comme des operations.
static void oublier_bloc(void) {
    REG(0x1C8) = 0x18;      // abandonne le DMA
    REG(0x1C0) = 0;
    REG(0x1B1) |= 0x10;     // vide le FIFO 0
    REG(0x1B1) &= ~0x10;
    REG(0x14C) = 0x80;      // oublie un signal de fin eventuel
    preparer();
}

static usb_device_t appareil;
// le PC vient de (re)configurer la liaison : la bibliotheque a recree les canaux, nos reglages sont perdus
static bool a_regler;

static usb_error_t envoye(usb_endpoint_t c, usb_transfer_status_t s, size_t n, usb_transfer_data_t *d) {
    (void)c; (void)s; (void)n; (void)d;
    return USB_SUCCESS;
}

// Windows demande quel pilote utiliser : on repond WinUSB, qu'il a deja. Le reste est pour usbdrvce.
static usb_error_t demande(const usb_control_setup_t *q) {
    void *reponse;
    usb_control_setup_t envoi = *q;
    if (q->bmRequestType == 0x80 && q->bRequest == 6 && q->wValue == 0x03EE) {
        reponse = ms_os_string;
        envoi.wLength = sizeof ms_os_string;
    } else if ((q->bmRequestType & 0xFE) == 0xC0 && q->bRequest == DEMANDE_MS && q->wIndex == 4) {
        reponse = ms_compat_id;
        envoi.wLength = sizeof ms_compat_id;
    } else if ((q->bmRequestType & 0xFE) == 0xC0 && q->bRequest == DEMANDE_MS && q->wIndex == 5) {
        reponse = &ms_proprietes;
        envoi.wLength = sizeof ms_proprietes;
    } else return USB_SUCCESS;
    const usb_device_t pc = usb_FindDevice(NULL, NULL, USB_SKIP_HUBS);
    // la bibliotheque raccourcit elle-meme si le PC en veut moins ; en cas d'echec, elle refuse la demande
    if (!pc || usb_ScheduleDefaultControlTransfer(pc, &envoi, reponse, envoye, NULL) != USB_SUCCESS) return USB_SUCCESS;
    return USB_IGNORE;
}

static usb_error_t evenement(usb_event_t e, void *d, usb_callback_data_t *x) {
    (void)x;
    if (e == USB_DEFAULT_SETUP_EVENT) return demande(d);
    if (e == USB_DEVICE_CONNECTED_EVENT && !(usb_GetRole() & USB_ROLE_DEVICE)) usb_ResetDevice(d);
    else if (e == USB_DEVICE_ENABLED_EVENT) appareil = d;
    else if (e == USB_HOST_CONFIGURE_EVENT) a_regler = true;
    else if (e == USB_DEVICE_DISCONNECTED_EVENT || e == USB_DEVICE_DISABLED_EVENT) appareil = NULL;
    return USB_SUCCESS;
}

#define DMA_FINI (REG(0x14C) & 0x80)

// Envoie un paquet au PC par le FIFO 3, sans usbdrvce : la puce n'a qu'un DMA, et le decodeur s'en sert pour recevoir.
// Faux = pas maintenant (paquet precedent pas encore pris, ou bloc qui n'arrive pas) : a retenter.
static bool emettre(const uint8_t *donnees, uint8_t n) {
    if (!(REG(0x121) & 0x08)) return false;
    // un bloc met 0,5 ms a arriver : on attend sa fin
    const bool reception = EN_COURS;
    if (reception) for (uint16_t i = 1000; !DMA_FINI; i--) if (!i) return false;
    REG(0x14C) = 0x80;
    REG(0x1C0) = 1 << 3;
    *(volatile uint24_t *)0xE201C9 = n;
    *(const uint8_t *volatile *)0xE201CC = donnees;
    REG(0x1C8) = 2;         // memoire vers FIFO
    REG(0x1C8) = 3;
    for (uint16_t i = 1000; !DMA_FINI && i; i--);
    // le signal de fin reste leve pour le bloc recu juste avant : le decodeur ne l'a pas encore compte
    if (!reception) REG(0x14C) = 0x80;
    REG(0x1C0) = reception;
    return true;
}

// usb_HandleEvents jette les paquets d'image presents dans le FIFO : une image qui arrive a cet instant serait
// decalee de 64 octets, pour toujours. On ne l'appelle donc que si un evenement la concerne vraiment.
static bool evenement_en_attente(void) {
    return (REG(0x144) & 0x3F)      // requetes du PC sur l'endpoint 0
        || (REG(0x14C) & 0x07)      // reset, veille, reveil
        || (REG(0x0C0) & 0x02);     // debranchement, changement de role
}

// ---- touches envoyees au PC ----
static bool captees, a_dire;
static uint8_t touches[8];      // 0xA6, puis les 7 groupes de keypadc
static uint8_t config_clavier, inter_clavier, verrou_on;

static void capter(bool oui) {
    if (oui == captees) return;
    captees = oui;
    if (oui) {
        config_clavier = kb_Config;
        inter_clavier = kb_EnableInt;
        kb_EnableInt = 0;
        verrou_on = *(volatile uint8_t *)0xF0002C;
        kb_DisableOnLatch();    // un ancien appui sur [on] ne doit pas compter
        kb_ClearOnLatch();
        touches[0] = 0xA6;
        memset(touches + 1, 0, 7);
        a_dire = true;
    } else {
        kb_Config = config_clavier;
        kb_IntAcknowledge = 0xFF;
        kb_EnableInt = inter_clavier;
        *(volatile uint8_t *)0xF0002C = verrou_on;
        os_GetCSC();
    }
}

// Faux = quitter : [on], ou annul garde 3 s si jamais [on] n'etait pas vu
static bool lire_touches(void) {
    static uint8_t repos, seconde, tenue;
    uint8_t lues[8];
    // Un balayage complet, sans interruption : le systeme balaie aussi le clavier de son cote, et arrete le notre.
    __asm__ volatile("di");
    kb_Config = MODE_2_SINGLE;
    for (uint16_t i = 10000; kb_Config && i; i--);
    for (uint8_t i = 1; i < 8; i++) lues[i] = kb_Data[i];
    __asm__ volatile("ei");
    if (repos) repos--;         // rebond des contacts
    else if (memcmp(lues + 1, touches + 1, 7)) {
        memcpy(touches + 1, lues + 1, 7);
        a_dire = true;
        repos = 2;
    }
    if (!(touches[6] & kb_Clear)) tenue = 0;
    else if (rtc_Seconds != seconde) { seconde = rtc_Seconds; tenue++; }
    return !kb_On && tenue < 4;
}

// Faux = quitter
static bool clavier(void) {
    if (captees) return lire_touches();
    const uint8_t t = os_GetCSC();
    if (t == sk_Up) lcd_BacklightLevel = lcd_BacklightLevel > 16 ? lcd_BacklightLevel - 16 : 0;
    // jamais tout a fait noir : on ne retrouverait plus la touche
    if (t == sk_Down) lcd_BacklightLevel = lcd_BacklightLevel < 208 ? lcd_BacklightLevel + 16 : 224;
    return t != sk_Clear;
}

// usbdrvce ne previent pas quand le PC disparait : il laisse cette interruption desactivee. On lit donc l'etat du port.
// Faux plusieurs fois de suite seulement : un parasite ne doit pas couper le direct.
static bool cable_retire(void) {
    static bool vu;
    static uint8_t absent;
    if (REG(0x082) & 0x02) { vu = true; absent = 0; return false; }     // tension du PC presente
    if (!vu || ++absent < 8) return false;
    vu = false;
    absent = 0;
    return true;
}

static void envoyer_somme(void) {
    static uint8_t r[64] = {0xA5};
    uint24_t a = 0, b = 0;
    for (const uint8_t *p = VRAM; p != VRAM + TAILLE_VRAM; p++) { a += *p; b += a; }
    memcpy(r + 1, &a, 3);
    memcpy(r + 4, &b, 3);
    // le PC vient chercher toutes les 2 ms ; s'il a disparu, tant pis
    for (uint8_t i = 50; i && !emettre(r, sizeof r); i--) delay(1);
}

// Ecrit par le PC avec les operations ordinaires du decodeur, juste apres la file de reception.
#define SESSION ((volatile session_t *)0xD0A800)
typedef struct {
    uint8_t ouverte;
    uint8_t options;
    char texte[62];         // bilan de la session, affiche a la fin
} session_t;
#define SURVEILLEE 1        // le PC donne signe de vie au moins deux fois par seconde
#define TOUCHES 2           // le PC veut les touches

#define SILENCE_MAX 4       // secondes sans nouvelles du PC
#define ATTENTE_MAX 300     // secondes sans cable avant de quitter, pour la batterie

static page_t page = DIRECT;    // au lancement, rien de l'accueil n'est encore dessine
static uint8_t temps;

static void montrer(page_t p, const char *message) {
    capter(false);
    accueil(p, message, page == DIRECT);
    page = p;
    temps = 0;
    batterie(boot_GetBatteryStatus(), boot_BatteryCharging());      // apres : la page n'attend pas la mesure
}

int main(void) {
    const uint32_t timing = lcd_Timing1;
    const uint24_t controle = lcd_Control;
    const uint8_t lumiere = lcd_BacklightLevel;
    os_DisableAPD();
    lcd_Init();
    colonnes(true);
    lcd_Control = (controle & ~0x3000) | 0x2000;    // signal au debut de la zone visible
    memset((void *)SESSION, 0, sizeof(session_t));
    // TI-83 Premium CE et 82 Advanced : touches en francais
    langue = os_GetSystemInfo()->hardwareType == 1 ? FRANCAIS : ANGLAIS;
    montrer(SANS_CABLE, "");
    bool usb = usb_Init(evenement, NULL, &descriptors, USB_DEFAULT_INIT_FLAGS) == USB_SUCCESS;
    if (!usb) montrer(ERREUR, "");
    bool regle = false;
    uint8_t calme = 0, seconde = rtc_Seconds;
    uint24_t silence = 0;       // secondes depuis la derniere image, ou depuis que le cable manque
    while (clavier()) {
        if (rtc_Seconds != seconde) {
            seconde = rtc_Seconds;
            silence++;
            animer(page, ++temps);
        }
        if (!usb) continue;
        if (!appareil) {
            if (regle) {
                regle = false;
                silence = 0;
                montrer(page == DIRECT ? DEBRANCHE : SANS_CABLE, "");
            }
            if (silence > ATTENTE_MAX) break;
            usb_HandleEvents();
            continue;
        }
        if (a_regler) regle = false;
        if (!regle) {
            usb_HandleEvents();
            if (!appareil || !usb_GetDeviceEndpoint(appareil, 0x01) || !usb_GetDeviceEndpoint(appareil, 0x84)) continue;
            FIFO0_CFG = 0;
            FIFO0_CFG = 0x2A;       // actif, bulk, 3 blocs : 8 fois plus rapide que le reglage d'usbdrvce
            preparer();             // file de reception vide, meme apres un rebranchement
            regle = true;
            a_regler = false;
            calme = 0;
            silence = 0;
            SESSION->ouverte = 0;
            montrer(BRANCHE, "");
        }
        if (cable_retire()) {
            // tout repart de zero, comme au lancement : le PC nous redecouvrira au rebranchement
            montrer(page == DIRECT ? DEBRANCHE : SANS_CABLE, "");
            oublier_bloc();
            usb_Cleanup();
            appareil = NULL;
            regle = a_regler = false;
            silence = 0;
            usb = usb_Init(evenement, NULL, &descriptors, USB_DEFAULT_INIT_FLAGS) == USB_SUCCESS;
            if (!usb) montrer(ERREUR, "");
            continue;
        }
        uint8_t r = traiter();
        if (r == 1 || r == 2) silence = 0;
        if (r == 1) {
            // a l'ouverture, le PC redessine tout l'ecran : rien a effacer ici
            if (SESSION->ouverte && page != DIRECT) page = DIRECT;
            else if (!SESSION->ouverte && page == DIRECT) {
                SESSION->texte[sizeof SESSION->texte - 1] = 0;
                montrer(TERMINE, (const char *)SESSION->texte);
            }
        }
        if (page == DIRECT && (SESSION->options & SURVEILLEE) && silence >= SILENCE_MAX) {
            SESSION->ouverte = 0;
            montrer(MUET, "");
        }
        if (r == 2) envoyer_somme();
        capter(page == DIRECT && (SESSION->options & TOUCHES));
        if (captees && a_dire && emettre(touches, sizeof touches)) a_dire = false;
        // 3 = bloc commence mais pas fini : la bibliotheque effacerait le signal de fin du DMA et on l'attendrait
        // toujours. Apres ~0,3 s de silence au milieu d'un bloc, le PC a abandonne.
        calme = r == 3 ? calme + 1 : 0;
        if (calme > 20) { oublier_bloc(); calme = 0; r = 0; }
        if (r == 0 && evenement_en_attente()) usb_HandleEvents();
    }
    capter(false);
    usb_Cleanup();
    lcd_BacklightLevel = lumiere;
    lcd_Control = controle;
    lcd_Timing1 = timing;
    colonnes(false);
    lcd_Cleanup();
    os_EnableAPD();
    os_ClrHome();
    return 0;
}
