#pragma once

#include <stdint.h>

// {7E9B4C20-5A12-4F8B-9C41-3D2A8B6F0E11}
// 与 crates/bot-desktop/src/vhid_protocol.rs 逐字节完全一致
#define BZVHID_DOS_DEVICE_NAME   L"\\DosDevices\\BzVirtualHid"
#define BZVHID_WIN32_DEVICE_NAME L"\\\\.\\BzVirtualHid"

#define BZVHID_REPORT_ID_REL_MOUSE 1
#define BZVHID_REPORT_ID_ABS_MOUSE 2
#define BZVHID_REPORT_ID_KEYBOARD  3

#ifndef CTL_CODE
#define CTL_CODE(DeviceType, Function, Method, Access) \
    (((DeviceType) << 16) | ((Access) << 14) | ((Function) << 2) | (Method))
#endif

#define FILE_DEVICE_UNKNOWN 0x00000022
#define METHOD_BUFFERED     0
#define FILE_READ_ACCESS    0x0001
#define FILE_WRITE_ACCESS   0x0002

#define IOCTL_BZVHID_SUBMIT_REPORT CTL_CODE(FILE_DEVICE_UNKNOWN, 0x801, METHOD_BUFFERED, FILE_WRITE_ACCESS)
#define IOCTL_BZVHID_RELEASE_ALL   CTL_CODE(FILE_DEVICE_UNKNOWN, 0x802, METHOD_BUFFERED, FILE_WRITE_ACCESS)
#define IOCTL_BZVHID_HEARTBEAT     CTL_CODE(FILE_DEVICE_UNKNOWN, 0x803, METHOD_BUFFERED, FILE_WRITE_ACCESS)
#define IOCTL_BZVHID_GET_STATUS    CTL_CODE(FILE_DEVICE_UNKNOWN, 0x804, METHOD_BUFFERED, FILE_READ_ACCESS)

#pragma pack(push, 1)
typedef struct _BZVHID_REL_MOUSE_REPORT {
    uint8_t report_id; // = 1
    uint8_t buttons;   // bit0:L, bit1:R, bit2:M, bit3:X1, bit4:X2
    int16_t dx;
    int16_t dy;
    int8_t  wheel;
    int8_t  hwheel;
} BZVHID_REL_MOUSE_REPORT;

typedef struct _BZVHID_ABS_MOUSE_REPORT {
    uint8_t  report_id; // = 2
    uint8_t  buttons;
    uint16_t x;         // 0..=32767
    uint16_t y;         // 0..=32767
} BZVHID_ABS_MOUSE_REPORT;

typedef struct _BZVHID_KEYBOARD_REPORT {
    uint8_t report_id;   // = 3
    uint8_t modifiers;   // bit0:LCtrl .. bit7:RGui
    uint8_t reserved;    // = 0
    uint8_t keycodes[6]; // USB HID Usage Page 0x07 (6KRO)
} BZVHID_KEYBOARD_REPORT;
#pragma pack(pop)

typedef struct _BZVHID_DRIVER_STATUS {
    uint16_t version_major;
    uint16_t version_minor;
    uint32_t active_handles;
    uint64_t submitted_frames;
    uint32_t watchdog_resets;
    uint32_t reserved;
} BZVHID_DRIVER_STATUS;

// 复合 HID 报告描述符：
// Collection 1 (Report ID=1): Relative Mouse (5 Buttons, 16-bit X/Y, 8-bit Wheel & AC Pan)
// Collection 2 (Report ID=2): Absolute Pointer (5 Buttons, 0..32767 X/Y)
// Collection 3 (Report ID=3): Standard USB HID 6KRO Keyboard
static const uint8_t BZVHID_REPORT_DESCRIPTOR[] = {
    // --- Collection 1: Relative Mouse (Report ID = 1) ---
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x09, 0x02,       // Usage (Mouse)
    0xA1, 0x01,       // Collection (Application)
    0x85, 0x01,       //   Report ID (1)
    0x09, 0x01,       //   Usage (Pointer)
    0xA1, 0x00,       //   Collection (Physical)
    0x05, 0x09,       //     Usage Page (Button)
    0x19, 0x01,       //     Usage Minimum (1)
    0x29, 0x05,       //     Usage Maximum (5)
    0x15, 0x00,       //     Logical Minimum (0)
    0x25, 0x01,       //     Logical Maximum (1)
    0x95, 0x05,       //     Report Count (5)
    0x75, 0x01,       //     Report Size (1)
    0x81, 0x02,       //     Input (Data,Var,Abs)
    0x95, 0x01,       //     Report Count (1)
    0x75, 0x03,       //     Report Size (3)
    0x81, 0x03,       //     Input (Const,Var,Abs)
    0x05, 0x01,       //     Usage Page (Generic Desktop)
    0x09, 0x30,       //     Usage (X)
    0x09, 0x31,       //     Usage (Y)
    0x16, 0x01, 0x80, //     Logical Minimum (-32767)
    0x26, 0xFF, 0x7F, //     Logical Maximum (32767)
    0x75, 0x10,       //     Report Size (16)
    0x95, 0x02,       //     Report Count (2)
    0x81, 0x06,       //     Input (Data,Var,Rel)
    0x09, 0x38,       //     Usage (Wheel)
    0x15, 0x81,       //     Logical Minimum (-127)
    0x25, 0x7F,       //     Logical Maximum (127)
    0x75, 0x08,       //     Report Size (8)
    0x95, 0x01,       //     Report Count (1)
    0x81, 0x06,       //     Input (Data,Var,Rel)
    0x05, 0x0C,       //     Usage Page (Consumer)
    0x0A, 0x38, 0x02, //     Usage (AC Pan)
    0x95, 0x01,       //     Report Count (1)
    0x81, 0x06,       //     Input (Data,Var,Rel)
    0xC0,             //   End Collection
    0xC0,             // End Collection

    // --- Collection 2: Absolute Mouse/Pointer (Report ID = 2) ---
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x09, 0x02,       // Usage (Mouse)
    0xA1, 0x01,       // Collection (Application)
    0x85, 0x02,       //   Report ID (2)
    0x09, 0x01,       //   Usage (Pointer)
    0xA1, 0x00,       //   Collection (Physical)
    0x05, 0x09,       //     Usage Page (Button)
    0x19, 0x01,       //     Usage Minimum (1)
    0x29, 0x05,       //     Usage Maximum (5)
    0x15, 0x00,       //     Logical Minimum (0)
    0x25, 0x01,       //     Logical Maximum (1)
    0x95, 0x05,       //     Report Count (5)
    0x75, 0x01,       //     Report Size (1)
    0x81, 0x02,       //     Input (Data,Var,Abs)
    0x95, 0x01,       //     Report Count (1)
    0x75, 0x03,       //     Report Size (3)
    0x81, 0x03,       //     Input (Const,Var,Abs)
    0x05, 0x01,       //     Usage Page (Generic Desktop)
    0x09, 0x30,       //     Usage (X)
    0x09, 0x31,       //     Usage (Y)
    0x15, 0x00,       //     Logical Minimum (0)
    0x26, 0xFF, 0x7F, //     Logical Maximum (32767)
    0x75, 0x10,       //     Report Size (16)
    0x95, 0x02,       //     Report Count (2)
    0x81, 0x02,       //     Input (Data,Var,Abs)
    0xC0,             //   End Collection
    0xC0,             // End Collection

    // --- Collection 3: Standard 6KRO Keyboard (Report ID = 3) ---
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x09, 0x06,       // Usage (Keyboard)
    0xA1, 0x01,       // Collection (Application)
    0x85, 0x03,       //   Report ID (3)
    0x05, 0x07,       //   Usage Page (Keyboard/Keypad)
    0x19, 0xE0,       //   Usage Minimum (224 / LCtrl)
    0x29, 0xE7,       //   Usage Maximum (231 / RGui)
    0x15, 0x00,       //   Logical Minimum (0)
    0x25, 0x01,       //   Logical Maximum (1)
    0x75, 0x01,       //   Report Size (1)
    0x95, 0x08,       //   Report Count (8)
    0x81, 0x02,       //   Input (Data,Var,Abs)
    0x95, 0x01,       //   Report Count (1)
    0x75, 0x08,       //   Report Size (8)
    0x81, 0x03,       //   Input (Const,Var,Abs)
    0x95, 0x06,       //   Report Count (6)
    0x75, 0x08,       //   Report Size (8)
    0x15, 0x00,       //   Logical Minimum (0)
    0x25, 0xFF,       //   Logical Maximum (255)
    0x05, 0x07,       //   Usage Page (Keyboard/Keypad)
    0x19, 0x00,       //   Usage Minimum (0)
    0x29, 0xFF,       //   Usage Maximum (255)
    0x81, 0x00,       //   Input (Data,Array)
    0xC0              // End Collection
};
