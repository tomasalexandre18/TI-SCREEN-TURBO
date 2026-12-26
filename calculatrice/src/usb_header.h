#pragma once
#include <usbdrvce.h>

static usb_device_descriptor_t device_descriptor = {
    .bLength            = sizeof(usb_device_descriptor_t),
    .bDescriptorType    = USB_DEVICE_DESCRIPTOR,
    .bcdUSB             = 0x0200,      // USB 2.0
    .bDeviceClass       = 0x00,        // défini par interface
    .bDeviceSubClass    = 0x00,
    .bDeviceProtocol    = 0x00,
    .bMaxPacketSize0    = 64,
    .idVendor           = 0x1337,      // custom vendor ID
    .idProduct          = 0x0001,      // custom product ID
    .bcdDevice          = 0x0607,      // a changer avec les reponses « MSFT100 » : Windows les retient par version
    .iManufacturer      = 1,           // index chaîne #1
    .iProduct           = 2,           // index chaîne #2
    .iSerialNumber      = 0,           // pas de numéro de série
    .bNumConfigurations = 1            // une configuration disponible
};

/**
 * Configuration USB avec une interface et deux endpoints :
 * - Endpoint 1 OUT pour recevoir les données vidéo
 * - Endpoint 4 IN pour les touches et les sommes de contrôle
 */
static struct {
    usb_configuration_descriptor_t config;
    usb_interface_descriptor_t interface;
    usb_endpoint_descriptor_t ep_video_out; // receive video data
    usb_endpoint_descriptor_t ep_info_in; // touches, sommes
} __attribute__((packed)) configuration = {
    .config = {
        .bLength = sizeof(usb_configuration_descriptor_t),
        .bDescriptorType = USB_CONFIGURATION_DESCRIPTOR,
        .wTotalLength = sizeof(configuration), // total length of configuration + interface + endpoints
        .bNumInterfaces = 1,
        .bConfigurationValue = 1,
        .iConfiguration = 0,
        .bmAttributes = 0x80,
        .bMaxPower = 50
    },
    .interface = {
        .bLength = sizeof(usb_interface_descriptor_t),
        .bDescriptorType = USB_INTERFACE_DESCRIPTOR,
        .bInterfaceNumber = 0,
        .bAlternateSetting = 0,
        .bNumEndpoints = 2,  // VIDEO OUT + INFO IN
        .bInterfaceClass = 0xFF, // Vendor specific
        .bInterfaceSubClass = 0,
        .bInterfaceProtocol = 0,
        .iInterface = 0
    },
    .ep_video_out = {
        .bLength = sizeof(usb_endpoint_descriptor_t),
        .bDescriptorType = USB_ENDPOINT_DESCRIPTOR,
        .bEndpointAddress = 0x01, // OUT endpoint 1 = FIFO 0 : les FIFO 1 et 2 restent libres pour lui servir de blocs
        .bmAttributes = USB_BULK_TRANSFER,  // isocronous not working with the current usb stack
        .wMaxPacketSize = 64,
        .bInterval = 0
    },
    .ep_info_in = {
        .bLength = sizeof(usb_endpoint_descriptor_t),
        .bDescriptorType = USB_ENDPOINT_DESCRIPTOR,
        .bEndpointAddress = 0x84, // IN endpoint 4 (bit7=IN)
        // et pas bulk : le PC demanderait sans arret, et l'USB est partage entre les deux sens
        .bmAttributes = USB_INTERRUPT_TRANSFER,
        .wMaxPacketSize = 64,
        .bInterval = 2      // ms
    }
};

// Array de configurations
static const usb_configuration_descriptor_t *const configurations[] = {
    &configuration.config
};

// ---- STRINGS ----
// sans le zero final : il compterait comme un caractere
#define get_string_descriptor(var_name, str) \
struct { \
uint8_t   bLength; \
uint8_t   bDescriptorType; \
uint16_t  bString[sizeof(str)/sizeof(uint16_t) - 1]; \
} __attribute__((packed)) static var_name = { \
.bLength = sizeof(var_name), \
.bDescriptorType = USB_STRING_DESCRIPTOR, \
.bString = str \
}

get_string_descriptor(langids,      u"\u0409");    // anglais : la langue que Windows demande
get_string_descriptor(product,      u"TI-SCREEN");
get_string_descriptor(manufacturer, u"TI-SCREEN-TURBO");

// ---- WINUSB SANS PILOTE A INSTALLER (Microsoft OS Descriptors 1.0) ----
// Windows demande la chaine 0xEE, puis avec DEMANDE_MS le pilote voulu (4) et ses reglages (5).
#define DEMANDE_MS 0x01

static uint8_t ms_os_string[] = {
    0x12, 0x03, 'M',0, 'S',0, 'F',0, 'T',0, '1',0, '0',0, '0',0, DEMANDE_MS, 0x00
};

static uint8_t ms_compat_id[] = {
    0x28, 0x00, 0x00, 0x00,  // dwLength = 40
    0x00, 0x01,              // bcdVersion = 1.00
    0x04, 0x00,              // wIndex = Compatible ID
    0x01,                    // bCount = 1 fonction
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00,                    // bFirstInterfaceNumber
    0x01,                    // reserve (doit etre 1)
    'W','I','N','U','S','B',0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00
};

// l'identifiant par lequel les programmes du PC trouvent l'appareil
static struct {
    uint32_t taille;
    uint16_t version, index, nombre;
    uint32_t taille_propriete, genre;       // 7 = liste de textes
    uint16_t taille_nom;
    uint16_t nom[21];
    uint32_t taille_valeur;
    uint16_t valeur[40];                    // deux zeros a la fin
} __attribute__((packed)) ms_proprietes = {
    146, 0x0100, 5, 1, 136, 7,
    42, u"DeviceInterfaceGUIDs",
    80, u"{C9ED1F8E-AFC3-4F08-B87E-463F6CDAD5D7}"
};
_Static_assert(sizeof ms_os_string == 18 && sizeof ms_compat_id == 40 && sizeof ms_proprietes == 146, "tailles MS OS");

static const usb_string_descriptor_t *const strings[] = {
    (const usb_string_descriptor_t *)&manufacturer,
    (const usb_string_descriptor_t *)&product
};

// ---- DESCRIPTEURS STANDARDS ----
static usb_standard_descriptors_t descriptors = {
    .device = &device_descriptor,
    .configurations = configurations,
    .langids = (const usb_string_descriptor_t *)&langids,
    .numStrings = 2,
    .strings = strings
};
