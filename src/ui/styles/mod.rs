mod legacy;
mod modern;

use super::{font, rgb, text, wide, Base, Calculator, Dpi, Fonts, Register, FIELDS, OPERATIONS};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Controls::*, WindowsAndMessaging::*},
};

pub(super) type Bounds = (i32, i32, i32, i32);

pub(super) fn choose(legacy: bool) -> &'static dyn Style {
    if legacy {
        &legacy::LegacyStyle
    } else {
        &modern::ModernStyle
    }
}

pub(super) trait Style {
    fn size(&self) -> (i32, i32);
    fn rect(&self, id: u16) -> Option<Bounds>;
    unsafe fn fonts(&self, dpi: Dpi) -> Fonts;
    fn background(&self) -> COLORREF;
    fn edit_colors(&self, id: u16, calc: Calculator) -> (COLORREF, COLORREF);
    fn operation_label(&self, id: u16) -> &'static str;
    unsafe fn paint(&self, dc: HDC, dpi: Dpi, fonts: &Fonts, calc: Calculator, focus: u16);
    unsafe fn draw_button(&self, item: &DRAWITEMSTRUCT, dpi: Dpi, fonts: &Fonts, calc: Calculator);

    fn edit_inset(&self) -> i32 {
        0
    }
    fn edit_ex_style(&self) -> u32 {
        WS_EX_CLIENTEDGE
    }
    fn button_style(&self, _id: u16) -> u32 {
        BS_OWNERDRAW as u32
    }
    fn help(&self, _calc: Calculator) -> String {
        String::new()
    }

    fn control_font(&self, id: u16, fonts: &Fonts) -> HFONT {
        if (4001..=4064).contains(&id) {
            fonts.bit
        } else if OPERATIONS.iter().any(|op| op.0 == id) {
            fonts.button
        } else {
            fonts.edit
        }
    }
}

pub(super) unsafe fn fill(dc: HDC, rect: &RECT, color: COLORREF) {
    SetDCBrushColor(dc, color);
    FillRect(dc, rect, GetStockObject(DC_BRUSH));
}

unsafe fn rounded(dc: HDC, rect: RECT, fill_color: COLORREF, border: COLORREF, radius: i32) {
    let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    let pen = SelectObject(dc, GetStockObject(DC_PEN));
    SetDCBrushColor(dc, fill_color);
    SetDCPenColor(dc, border);
    RoundRect(
        dc,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        radius,
        radius,
    );
    SelectObject(dc, pen);
    SelectObject(dc, brush);
}

unsafe fn centered(dc: HDC, value: &str, mut rect: RECT) {
    let value = wide(value);
    DrawTextW(
        dc,
        value.as_ptr(),
        -1,
        &mut rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
}

fn field(id: u16) -> Option<(Register, Base)> {
    FIELDS
        .iter()
        .find(|field| field.0 == id)
        .map(|field| (field.1, field.2))
}
