use super::*;

const FONT_FACE: &str = "Microsoft Sans Serif";
const COMPACT_FONT_FACE: &str = "Tahoma";
const BACKGROUND: COLORREF = rgb(213, 217, 215);
const GOLD: COLORREF = rgb(255, 229, 125);
const BLUE: COLORREF = rgb(0, 0, 240);
const RED: COLORREF = rgb(220, 0, 0);

pub(super) struct LegacyStyle;

impl Style for LegacyStyle {
    fn size(&self) -> (i32, i32) {
        (768, 197)
    }

    fn rect(&self, id: u16) -> Option<Bounds> {
        if (4001..=4064).contains(&id) {
            return Some((i32::from(4064 - id) * 12, 0, 12, 27));
        }
        if (1019..=1034).contains(&id) {
            return Some((i32::from(1034 - id) * 48, 27, 48, 23));
        }
        if let Some((register, base)) = field(id) {
            let (x, width) = match base {
                Base::Decimal => (48, 132),
                Base::Binary => (204, 390),
                Base::Hex => (618, 114),
            };
            let y = match register {
                Register::A => 66,
                Register::B => 92,
                Register::C => 131,
            };
            return Some((x, y, width, 23));
        }
        Some(match id {
            1035 => (180, 66, 24, 26),
            1036 => (594, 66, 24, 26),
            1071 => (180, 92, 24, 26),
            1072 => (594, 92, 24, 26),
            1063 => (732, 66, 21, 26),
            1075 => (732, 92, 21, 26),
            1059..=1062 => (48 + i32::from(id - 1059) * 48, 164, 45, 20),
            1080 => (570, 164, 24, 20),
            1090 => (24, 184, 720, 13),
            _ => return None,
        })
    }

    unsafe fn fonts(&self, dpi: Dpi) -> Fonts {
        Fonts {
            edit: font(FONT_FACE, dpi.scale(-11), 400),
            label: font(FONT_FACE, dpi.scale(-19), 700),
            heading: font(COMPACT_FONT_FACE, dpi.scale(-12), 700),
            equation: font(FONT_FACE, dpi.scale(-16), 700),
            button: font(FONT_FACE, dpi.scale(-13), 400),
            bit: font(COMPACT_FONT_FACE, dpi.scale(-10), 400),
        }
    }

    fn background(&self) -> COLORREF {
        BACKGROUND
    }
    fn edit_colors(&self, id: u16, _calc: Calculator) -> (COLORREF, COLORREF) {
        if id == 1090 {
            (BACKGROUND, RED)
        } else {
            (GOLD, rgb(0, 0, 0))
        }
    }
    fn operation_label(&self, id: u16) -> &'static str {
        match id {
            1059 => "A && B",
            1060 => "A | B",
            1061 => "A ^ B",
            _ => "NOP",
        }
    }
    fn button_style(&self, id: u16) -> u32 {
        if (4001..=4064).contains(&id) || OPERATIONS.iter().any(|op| op.0 == id) {
            BS_OWNERDRAW as u32
        } else {
            BS_PUSHBUTTON as u32
        }
    }

    unsafe fn paint(&self, dc: HDC, dpi: Dpi, fonts: &Fonts, calc: Calculator, _focus: u16) {
        SelectObject(dc, fonts.heading);
        SetTextColor(dc, BLUE);
        for (x, label) in [(48, "dec"), (204, "bin"), (618, "hex")] {
            text(
                dc,
                dpi.scale(x + 4),
                dpi.scale(53),
                &format!("input {label}"),
            );
            text(
                dc,
                dpi.scale(x + 4),
                dpi.scale(118),
                &format!("result {label}"),
            );
        }
        text(dc, dpi.scale(498), dpi.scale(168), "Shift-Value:");
        SelectObject(dc, fonts.label);
        SetTextColor(dc, rgb(0, 0, 0));
        for (row, y) in [("A", 65), ("B", 91), ("C", 130)] {
            text(dc, dpi.scale(26), dpi.scale(y), row);
        }
        SelectObject(dc, fonts.equation);
        text(dc, dpi.scale(25), dpi.scale(162), "C=");
        let y = match calc.active {
            Register::A => 73,
            Register::B => 99,
            Register::C => 138,
        };
        fill(dc, &dpi.rect((7, y, 13, 13)), RED);
    }

    unsafe fn draw_button(&self, item: &DRAWITEMSTRUCT, dpi: Dpi, fonts: &Fonts, calc: Calculator) {
        let id = item.CtlID as u16;
        let dc = item.hDC;
        let mut rect = item.rcItem;
        if (4001..=4064).contains(&id) {
            let bit = id - 4001;
            let on = calc.value(calc.active) & (1u64 << bit) != 0;
            fill(dc, &rect, BACKGROUND);
            let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
            let pen = SelectObject(dc, GetStockObject(DC_PEN));
            SetDCBrushColor(
                dc,
                if on {
                    rgb(255, 213, 82)
                } else {
                    rgb(183, 192, 199)
                },
            );
            SetDCPenColor(
                dc,
                if on {
                    rgb(151, 110, 20)
                } else {
                    rgb(108, 120, 130)
                },
            );
            Ellipse(dc, dpi.scale(1), dpi.scale(1), dpi.scale(11), dpi.scale(11));
            let highlight = if on {
                rgb(255, 248, 204)
            } else {
                rgb(225, 230, 234)
            };
            SetDCBrushColor(dc, highlight);
            SetDCPenColor(dc, highlight);
            Ellipse(dc, dpi.scale(3), dpi.scale(3), dpi.scale(6), dpi.scale(5));
            SelectObject(dc, pen);
            SelectObject(dc, brush);
            SelectObject(dc, fonts.bit);
            SetTextColor(dc, rgb(40, 48, 55));
            SetBkMode(dc, TRANSPARENT as i32);
            rect.top = dpi.scale(13);
            centered(dc, &bit.to_string(), rect);
            if item.itemState & ODS_FOCUS != 0 {
                DrawFocusRect(dc, &item.rcItem);
            }
            return;
        }
        let selected = OPERATIONS
            .iter()
            .any(|op| op.0 == id && op.1 == calc.operation);
        fill(
            dc,
            &rect,
            if selected {
                rgb(255, 255, 0)
            } else {
                rgb(205, 205, 205)
            },
        );
        DrawEdge(
            dc,
            &mut rect,
            if item.itemState & ODS_SELECTED != 0 {
                EDGE_SUNKEN
            } else {
                EDGE_RAISED
            },
            BF_RECT,
        );
        SetBkMode(dc, TRANSPARENT as i32);
        SelectObject(dc, fonts.button);
        SetTextColor(dc, if selected { RED } else { rgb(64, 64, 64) });
        centered(
            dc,
            if id == 1059 {
                "A & B"
            } else {
                self.operation_label(id)
            },
            rect,
        );
        if item.itemState & ODS_FOCUS != 0 {
            InflateRect(&mut rect, dpi.scale(-3), dpi.scale(-3));
            DrawFocusRect(dc, &rect);
        }
    }
}
