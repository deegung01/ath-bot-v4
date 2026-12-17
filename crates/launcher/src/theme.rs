//! theme.rs — Win32 GDI color tokens, brushes, pens, and fonts.
//! Follows the Deep Slate Dark Theme standard.

#![allow(dead_code)]

use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, HBRUSH, HFONT, HPEN, PS_SOLID,
};

#[inline(always)]
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

// Deep Slate Dark Theme tokens
pub const COL_BG: u32 = rgb(0x0E, 0x11, 0x17);
pub const COL_CARD: u32 = rgb(0x16, 0x1B, 0x22);
pub const COL_CARD_EDGE: u32 = rgb(0x2B, 0x31, 0x3A);
pub const COL_BTN_PRESS: u32 = rgb(0x21, 0x26, 0x2D);
pub const COL_FIELD: u32 = rgb(0x1E, 0x24, 0x2C);
pub const COL_FIELD_INK: u32 = rgb(0xF0, 0xF6, 0xFC);
pub const COL_TEXT: u32 = rgb(0xF0, 0xF6, 0xFC);
pub const COL_TEXT_MUTED: u32 = rgb(0x8B, 0x94, 0x9E);
pub const COL_TERRACOTTA: u32 = rgb(0x38, 0xB6, 0xFF); // Tech Cyan #38B6FF
pub const COL_TERRA_DEEP: u32 = rgb(0x1F, 0x6F, 0xEB);
pub const COL_ON_TERRA: u32 = rgb(0x0E, 0x11, 0x17);
pub const COL_DANGER: u32 = rgb(0xF6, 0x46, 0x5D);
pub const COL_RING: u32 = rgb(0x38, 0xB6, 0xFF);

pub const COL_LOG_BG: u32 = rgb(0x12, 0x16, 0x1A);
pub const COL_LOG_TEXT: u32 = rgb(0xF0, 0xF6, 0xFC);
pub const COL_LOG_GREEN: u32 = rgb(0x0E, 0xCB, 0x81);
pub const COL_LOG_AMBER: u32 = rgb(0xF3, 0xBA, 0x2F);
pub const COL_LOG_EDGE: u32 = rgb(0x2B, 0x31, 0x3A);

pub const COL_LED_ON: u32 = rgb(0x0E, 0xCB, 0x81); // Emerald Green
pub const COL_LED_OFF: u32 = COL_DANGER;           // Coral Red
pub const COL_LED_IDLE: u32 = rgb(0x6E, 0x76, 0x81); // Slate Gray

#[derive(Clone, Copy)]
pub struct ThemeGdi {
    pub br_bg: HBRUSH,
    pub br_card: HBRUSH,
    pub br_card_edge: HBRUSH,
    pub br_btn_press: HBRUSH,
    pub br_field: HBRUSH,
    pub br_log_bg: HBRUSH,
    pub br_primary: HBRUSH,
    pub br_danger: HBRUSH,
    pub br_led_on: HBRUSH,
    pub br_led_off: HBRUSH,
    pub br_led_idle: HBRUSH,

    pub pen_edge: HPEN,
    pub pen_focus: HPEN,
    pub pen_danger: HPEN,
    pub pen_primary: HPEN,

    pub font_main: HFONT,
    pub font_bold: HFONT,
    pub font_title: HFONT,
    pub font_mono: HFONT,
}

impl ThemeGdi {
    pub unsafe fn new() -> Self {
        let br_bg = CreateSolidBrush(COL_BG);
        let br_card = CreateSolidBrush(COL_CARD);
        let br_card_edge = CreateSolidBrush(COL_CARD_EDGE);
        let br_btn_press = CreateSolidBrush(COL_BTN_PRESS);
        let br_field = CreateSolidBrush(COL_FIELD);
        let br_log_bg = CreateSolidBrush(COL_LOG_BG);
        let br_primary = CreateSolidBrush(COL_TERRACOTTA);
        let br_danger = CreateSolidBrush(COL_DANGER);
        let br_led_on = CreateSolidBrush(COL_LED_ON);
        let br_led_off = CreateSolidBrush(COL_LED_OFF);
        let br_led_idle = CreateSolidBrush(COL_LED_IDLE);

        let pen_edge = CreatePen(PS_SOLID as i32, 1, COL_CARD_EDGE);
        let pen_focus = CreatePen(PS_SOLID as i32, 1, COL_RING);
        let pen_danger = CreatePen(PS_SOLID as i32, 1, COL_DANGER);
        let pen_primary = CreatePen(PS_SOLID as i32, 1, COL_TERRACOTTA);

        // Fonts: Segoe UI for UI, Consolas for terminal logs
        let font_main = create_ui_font(15, 400, "Segoe UI");
        let font_bold = create_ui_font(15, 600, "Segoe UI");
        let font_title = create_ui_font(18, 700, "Segoe UI");
        let font_mono = create_ui_font(13, 400, "Consolas");

        Self {
            br_bg,
            br_card,
            br_card_edge,
            br_btn_press,
            br_field,
            br_log_bg,
            br_primary,
            br_danger,
            br_led_on,
            br_led_off,
            br_led_idle,
            pen_edge,
            pen_focus,
            pen_danger,
            pen_primary,
            font_main,
            font_bold,
            font_title,
            font_mono,
        }
    }

    pub unsafe fn cleanup(&self) {
        let brushes = [
            self.br_bg,
            self.br_card,
            self.br_card_edge,
            self.br_btn_press,
            self.br_field,
            self.br_log_bg,
            self.br_primary,
            self.br_danger,
            self.br_led_on,
            self.br_led_off,
            self.br_led_idle,
        ];
        for b in brushes {
            if b != 0 {
                DeleteObject(b);
            }
        }
        let pens = [
            self.pen_edge,
            self.pen_focus,
            self.pen_danger,
            self.pen_primary,
        ];
        for p in pens {
            if p != 0 {
                DeleteObject(p);
            }
        }
        let fonts = [
            self.font_main,
            self.font_bold,
            self.font_title,
            self.font_mono,
        ];
        for f in fonts {
            if f != 0 {
                DeleteObject(f);
            }
        }
    }
}

pub unsafe fn create_ui_font(height: i32, weight: i32, face: &str) -> HFONT {
    use windows_sys::Win32::Graphics::Gdi::{
        CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
        VARIABLE_PITCH,
    };
    let mut font_name: [u16; 32] = [0; 32];
    for (i, c) in face.encode_utf16().take(31).enumerate() {
        font_name[i] = c;
    }

    CreateFontW(
        -height,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        VARIABLE_PITCH as u32,
        font_name.as_ptr(),
    )
}
