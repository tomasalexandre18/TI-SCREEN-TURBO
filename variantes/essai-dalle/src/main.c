// Essai : la dalle sait-elle faire defiler l'image en boucle toute seule ? Sans USB. Une touche pour quitter.
#include <string.h>
#include <tice.h>
#include <lcddrvce.h>

#define VRAM ((uint16_t *)0xD40000)
#define COLONNE 240

static void colonnes(bool oui) {
    lcd_SetRamAccessOrder(oui ? LCD_MADCTL_DEFAULT ^ LCD_MV : LCD_MADCTL_DEFAULT);
    lcd_SetColumnAddress(0, oui ? LCD_HEIGHT - 1 : LCD_WIDTH - 1);
    lcd_SetRowAddress(0, oui ? LCD_WIDTH - 1 : LCD_HEIGHT - 1);
}

// attend le prochain debut de zone visible, en gardant une sortie si le signal ne vient jamais
static void attendre(void) {
    lcd_IntAcknowledge = 8;
    for (uint24_t i = 0; i < 100000 && !(lcd_IntStatus & 8); i++) { }
}

int main(void) {
    static const uint16_t C[8] = { 0xF800, 0xFFE0, 0x07E0, 0x07FF, 0x001F, 0xF81F, 0xFFFF, 0x7BEF };
    const uint24_t controle = lcd_Control;
    os_ClrHome();
    lcd_Init();
    // 8 bandes de 40 colonnes, un trait blanc et un escalier noir pour voir l'ordre et les coupures
    for (uint24_t x = 0; x < 320; x++) {
        uint16_t *p = VRAM + x * COLONNE;
        for (uint24_t y = 0; y < COLONNE; y++) p[y] = y < x * 3 / 4 && y + 12 > x * 3 / 4 ? 0 : x % 40 < 2 ? 0xFFFF : C[x / 40];
    }
    colonnes(true);
    lcd_Control = (controle & ~0x3000) | 0x2000;
    lcd_SetScrollArea(0, 320, 0);
    uint24_t s = 0;
    // immobile 1 s, puis 4 colonnes par image, pendant 60 s au plus
    for (uint24_t n = 0; n < 3600 && !os_GetCSC(); n++) {
        if (n >= 60) s = s + 4 >= 320 ? s + 4 - 320 : s + 4;
        attendre();
        lcd_SetScrollAddress(s);
        lcd_Wait();
    }
    lcd_SetScrollAddress(0);
    lcd_SetPartialMode(false);    // mode normal : arrete aussi le defilement
    lcd_Control = controle;
    colonnes(false);
    lcd_Cleanup();
    os_ClrHome();
    return 0;
}
