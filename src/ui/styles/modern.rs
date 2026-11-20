use super::*;

const UI_FONT: &str = "Segoe UI";
const BIT_FONT: &str = "Tahoma";
const BIT_WIDTH: i32 = 14;
const NIBBLE_STRIDE: i32 = 58;
const BACKGROUND: COLORREF = rgb(248, 249, 251);
const SURFACE: COLORREF = rgb(255, 255, 255);
const TEXT: COLORREF = rgb(38, 51, 65);
const MUTED: COLORREF = rgb(102, 117, 137);
const BORDER: COLORREF = rgb(208, 215, 225);
const GOLD: COLORREF = rgb(225, 187, 67);
const SELECTED: COLORREF = rgb(255, 250, 236);
const READONLY: COLORREF = rgb(241, 244, 248);

pub(super) struct ModernStyle;

impl ModernStyle {
    fn row_y(register: Register) -> i32 {
        match register {
            Register::A => 134,
            Register::B => 170,
            Register::C => 206,
        }
    }

    unsafe fn edit_frame(&self, dc: HDC, dpi: Dpi, id: u16, calc: Calculator, focus: u16) {
        if let Some(bounds) = self.rect(id) {
            let (background, _) = self.edit_colors(id, calc);
            let border = if id == focus { GOLD } else { BORDER };
            rounded(dc, dpi.rect(bounds), background, border, dpi.scale(5));
        }
    }
}

impl Style for ModernStyle {
    fn size(&self) -> (i32, i32) {
        (960, 320)
    }

    fn rect(&self, id: u16) -> Option<Bounds> {
        if (4001..=4064).contains(&id) {
            let column = i32::from(4064 - id);
            return Some((
                16 + column / 4 * NIBBLE_STRIDE + column % 4 * BIT_WIDTH,
                10,
                BIT_WIDTH,
                32,
            ));
        }
        if (1019..=1034).contains(&id) {
            return Some((17 + i32::from(1034 - id) * NIBBLE_STRIDE, 44, 54, 28));
        }
        if let Some((register, base)) = field(id) {
            let (x, width) = match base {
                Base::Decimal => (156, 156),
                Base::Binary => (324, 444),
                Base::Hex => (780, 152),
            };
            return Some((x, Self::row_y(register), width, 28));
        }
        Some(match id {
            1035 => (56, 134, 24, 28),
            1036 => (86, 134, 24, 28),
            1063 => (116, 134, 24, 28),
            1071 => (56, 170, 24, 28),
            1072 => (86, 170, 24, 28),
            1075 => (116, 170, 24, 28),
            1059..=1062 => (16 + i32::from(id - 1059) * 64, 254, 64, 28),
            1080 => (368, 254, 44, 28),
            1090 => (16, 294, 928, 20),
            _ => return None,
        })
    }

    unsafe fn fonts(&self, dpi: Dpi) -> Fonts {
        Fonts {
            edit: font(UI_FONT, dpi.scale(-12), 400),
            label: font(UI_FONT, dpi.scale(-16), 600),
            heading: font(UI_FONT, dpi.scale(-12), 600),
            equation: font(UI_FONT, dpi.scale(-13), 400),
            button: font(UI_FONT, dpi.scale(-13), 400),
            bit: font(BIT_FONT, dpi.scale(-10), 400),
        }
    }

    fn background(&self) -> COLORREF {
        BACKGROUND
    }
    fn edit_inset(&self) -> i32 {
        5
    }
    fn edit_ex_style(&self) -> u32 {
        0
    }
    fn operation_label(&self, id: u16) -> &'static str {
        match id {
            1059 => "AND",
            1060 => "OR",
            1061 => "XOR",
            _ => "NOP",
        }
    }
    fn help(&self, calc: Calculator) -> String {
        if calc.active == Register::C {
            "C is read-only. Select A or B to edit bits and nibbles.".into()
        } else {
            format!("Click a bit or edit a nibble to change {:?}.", calc.active)
        }
    }
    fn control_font(&self, id: u16, fonts: &Fonts) -> HFONT {
        match id {
            4001..=4064 => fonts.bit,
            1035 | 1036 | 1071 | 1072 | 1063 | 1075 | 1059..=1062 => fonts.button,
            1090 => fonts.equation,
            _ => fonts.edit,
        }
    }
    fn edit_colors(&self, id: u16, calc: Calculator) -> (COLORREF, COLORREF) {
        if id == 1090 {
            return (BACKGROUND, MUTED);
        }
        let register = field(id)
            .map(|field| field.0)
            .or_else(|| (1019..=1034).contains(&id).then_some(calc.active));
        match register {
            Some(Register::C) => (READONLY, MUTED),
            Some(row) if row == calc.active => (SELECTED, TEXT),
            _ => (SURFACE, TEXT),
        }
    }

    unsafe fn paint(&self, dc: HDC, dpi: Dpi, fonts: &Fonts, calc: Calculator, focus: u16) {
        SelectObject(dc, fonts.equation);
        SetTextColor(dc, MUTED);
        let action = if calc.active == Register::C {
            "Viewing"
        } else {
            "Editing"
        };
        text(
            dc,
            dpi.scale(16),
            dpi.scale(84),
            &format!("{action} {:?}", calc.active),
        );
        rounded(
            dc,
            dpi.rect((16, 108, 928, 132)),
            SURFACE,
            BORDER,
            dpi.scale(6),
        );
        fill(
            dc,
            &dpi.rect((17, Self::row_y(calc.active) - 2, 926, 32)),
            SELECTED,
        );
        fill(
            dc,
            &dpi.rect((16, Self::row_y(calc.active) + 2, 3, 24)),
            GOLD,
        );
        SelectObject(dc, fonts.heading);
        SetTextColor(dc, MUTED);
        for (x, label) in [(156, "DECIMAL"), (324, "BINARY"), (780, "HEX")] {
            text(dc, dpi.scale(x + 5), dpi.scale(114), label);
        }
        SelectObject(dc, fonts.label);
        SetTextColor(dc, TEXT);
        for row in [Register::A, Register::B, Register::C] {
            text(
                dc,
                dpi.scale(28),
                dpi.scale(Self::row_y(row) + 4),
                &format!("{row:?}"),
            );
        }
        for (id, _, _) in FIELDS {
            self.edit_frame(dc, dpi, id, calc, focus);
        }
        for id in 1019..=1034 {
            self.edit_frame(dc, dpi, id, calc, focus);
        }
        self.edit_frame(dc, dpi, 1080, calc, focus);
        SelectObject(dc, fonts.equation);
        SetTextColor(dc, MUTED);
        text(dc, dpi.scale(300), dpi.scale(260), "Shift bits");
    }

    unsafe fn draw_button(&self, item: &DRAWITEMSTRUCT, dpi: Dpi, fonts: &Fonts, calc: Calculator) {
        let id = item.CtlID as u16;
        let dc = item.hDC;
        fill(dc, &item.rcItem, BACKGROUND);
        SetBkMode(dc, TRANSPARENT as i32);
        if (4001..=4064).contains(&id) {
            let bit = id - 4001;
            let on = calc.value(calc.active) & (1u64 << bit) != 0;
            SelectObject(dc, fonts.bit);
            SetTextColor(dc, TEXT);
            let mut label = item.rcItem;
            label.bottom = dpi.scale(16);
            centered(dc, &bit.to_string(), label);
            let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
            let pen = SelectObject(dc, GetStockObject(DC_PEN));
            let mut circle = item.rcItem;
            circle.top += dpi.scale(17);
            circle.bottom = circle.top + circle.right - circle.left;
            if item.itemState & ODS_FOCUS != 0 {
                let focus_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
                SetDCPenColor(dc, GOLD);
                Ellipse(dc, circle.left, circle.top, circle.right, circle.bottom);
                SelectObject(dc, focus_brush);
            }
            let inset = dpi.scale(1).max(1);
            InflateRect(&mut circle, -inset, -inset);
            SetDCBrushColor(dc, if on { GOLD } else { rgb(235, 239, 244) });
            SetDCPenColor(
                dc,
                if on {
                    rgb(184, 145, 39)
                } else {
                    rgb(164, 177, 194)
                },
            );
            Ellipse(dc, circle.left, circle.top, circle.right, circle.bottom);
            SelectObject(dc, pen);
            SelectObject(dc, brush);
            return;
        } else {
            let selected = OPERATIONS
                .iter()
                .any(|op| op.0 == id && op.1 == calc.operation);
            let pressed = item.itemState & ODS_SELECTED != 0;
            let focused = item.itemState & ODS_FOCUS != 0;
            let fill_color = if selected {
                GOLD
            } else if pressed {
                READONLY
            } else {
                SURFACE
            };
            rounded(
                dc,
                item.rcItem,
                fill_color,
                if focused { GOLD } else { BORDER },
                dpi.scale(5),
            );
            SelectObject(dc, fonts.button);
            SetTextColor(dc, TEXT);
            let label = match id {
                1035 | 1071 => "<<",
                1036 | 1072 => ">>",
                1063 | 1075 => "~",
                _ => self.operation_label(id),
            };
            centered(dc, label, item.rcItem);
        }
        if item.itemState & ODS_FOCUS != 0 {
            let mut rect = item.rcItem;
            InflateRect(&mut rect, dpi.scale(-3), dpi.scale(-3));
            DrawFocusRect(dc, &rect);
        }
    }
}
