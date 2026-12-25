// TI-SCREEN turbo : usbdrvce s'occupe du branchement, decodeur.fasmg recoit et dessine.
#include <string.h>
#include <tice.h>
#include <usbdrvce.h>
#include <lcddrvce.h>
#include "usb_header.h"
#include "decodeur.h"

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
static uint8_t retour[64];
static volatile bool envoye;

static usb_error_t evenement(usb_event_t e, void *d, usb_callback_data_t *x) {
    (void)x;
    if (e == USB_DEVICE_CONNECTED_EVENT && !(usb_GetRole() & USB_ROLE_DEVICE)) usb_ResetDevice(d);
    else if (e == USB_DEVICE_ENABLED_EVENT) appareil = d;
    else if (e == USB_DEVICE_DISCONNECTED_EVENT || e == USB_DEVICE_DISABLED_EVENT) appareil = NULL;
    return USB_SUCCESS;
}

static usb_error_t parti(usb_endpoint_t e, usb_transfer_status_t s, size_t n, usb_transfer_data_t *d) {
    (void)e; (void)s; (void)n; (void)d;
    envoye = true;
    return USB_SUCCESS;
}

// usb_HandleEvents jette les paquets d'image presents dans le FIFO : une image qui arrive a cet instant serait
// decalee de 64 octets, pour toujours. On ne l'appelle donc que si un evenement la concerne vraiment.
static bool evenement_en_attente(void) {
    return (REG(0x144) & 0x3F)      // requetes du PC sur l'endpoint 0
        || (REG(0x14C) & 0x07)      // reset, veille, reveil
        || (REG(0x0C0) & 0x02);     // debranchement, changement de role
}

static void envoyer_somme(usb_endpoint_t ep) {
    uint24_t a = 0, b = 0;
    for (const uint8_t *p = VRAM; p != VRAM + TAILLE_VRAM; p++) { a += *p; b += a; }
    retour[0] = 0xA5;
    memcpy(retour + 1, &a, 3);
    memcpy(retour + 4, &b, 3);
    envoye = false;
    if (usb_ScheduleTransfer(ep, retour, 64, parti, NULL) != USB_SUCCESS) return;
    while (!envoye && appareil && !os_GetCSC()) usb_HandleEvents();
}

int main(void) {
    os_ClrHome();
    os_PutStrFull("TI-SCREEN turbo : en attente");
    const uint32_t timing = lcd_Timing1;
    const uint24_t controle = lcd_Control;
    bool tourne = false;
    lcd_Init();
    if (usb_Init(evenement, NULL, &descriptors, USB_DEFAULT_INIT_FLAGS) == USB_SUCCESS) {
        bool regle = false;
        uint8_t calme = 0;
        usb_endpoint_t ep_in = NULL;
        while (!os_GetCSC()) {
            if (!appareil) { regle = false; usb_HandleEvents(); continue; }
            if (!regle) {
                usb_HandleEvents();
                if (!appareil || !usb_GetDeviceEndpoint(appareil, 0x01) || !(ep_in = usb_GetDeviceEndpoint(appareil, 0x84))) continue;
                usb_SetEndpointFlags(ep_in, USB_MANUAL_TERMINATE);
                FIFO0_CFG = 0;
                FIFO0_CFG = 0x2A;       // actif, bulk, 3 blocs : 8 fois plus rapide que le reglage d'usbdrvce
                preparer();             // file de reception vide, meme apres un rebranchement
                regle = true;
                if (!tourne) {
                    memset(VRAM, 0, TAILLE_VRAM);
                    colonnes(true);
                    lcd_Control = (controle & ~0x3000) | 0x2000;    // signal au debut de la zone visible
                    tourne = true;
                }
            }
            uint8_t r = traiter();
            if (r == 2) envoyer_somme(ep_in);
            // 3 = bloc commence mais pas fini : la bibliotheque effacerait le signal de fin du DMA et on l'attendrait
            // toujours. Apres ~0,3 s de silence au milieu d'un bloc, le PC a abandonne.
            calme = r == 3 ? calme + 1 : 0;
            if (calme > 20) { oublier_bloc(); calme = 0; r = 0; }
            if (r == 0 && evenement_en_attente()) usb_HandleEvents();
        }
    }
    usb_Cleanup();
    lcd_Control = controle;
    lcd_Timing1 = timing;
    colonnes(false);
    lcd_Cleanup();
    os_ClrHome();
    return 0;
}
