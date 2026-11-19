use std::{
    cell::Cell,
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};

use hex_calculator::{Base, CalcError, Calculator, Operation, Register};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::*,
        Input::KeyboardAndMouse::{EnableWindow, GetKeyState, SetFocus, VK_CONTROL},
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const WIDTH: i32 = 768;
const HEIGHT: i32 = 197;
const GOLD: COLORREF = rgb(255, 229, 125);
const BACKGROUND: COLORREF = rgb(213, 217, 215);
const BLUE: COLORREF = rgb(0, 0, 240);
const RED: COLORREF = rgb(220, 0, 0);
const CLASS: &str = "RustHexCalculator";

const FIELDS: [(u16, Register, Base); 9] = [
    (1001, Register::A, Base::Decimal),
    (1000, Register::A, Base::Binary),
    (1002, Register::A, Base::Hex),
    (1003, Register::B, Base::Decimal),
    (1004, Register::B, Base::Binary),
    (1005, Register::B, Base::Hex),
    (1006, Register::C, Base::Decimal),
    (1007, Register::C, Base::Binary),
    (1008, Register::C, Base::Hex),
];
const OPERATIONS: [(u16, Operation, &str); 4] = [
    (1059, Operation::And, "A && B"),
    (1060, Operation::Or, "A | B"),
    (1061, Operation::Xor, "A ^ B"),
    (1062, Operation::Nop, "NOP"),
];

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn last_error(context: &str) -> String {
    format!("{context}: {}", std::io::Error::last_os_error())
}

struct App {
    window: HWND,
    calculator: Cell<Calculator>,
    updating: Cell<bool>,
    error: Cell<Option<(Register, CalcError)>>,
    tooltip: HWND,
    tooltip_text: Vec<Vec<u16>>,
    gold_brush: HBRUSH,
    background_brush: HBRUSH,
    edit_font: HFONT,
    label_font: HFONT,
    heading_font: HFONT,
    equation_font: HFONT,
    button_font: HFONT,
    bit_font: HFONT,
}

impl App {
    unsafe fn create(window: HWND) -> Result<Box<Self>, String> {
        let mut app = Box::new(Self {
            window,
            calculator: Cell::new(Calculator::default()),
            updating: Cell::new(false),
            error: Cell::new(None),
            tooltip: null_mut(),
            tooltip_text: Vec::new(),
            gold_brush: CreateSolidBrush(GOLD),
            background_brush: CreateSolidBrush(BACKGROUND),
            edit_font: font("MS Sans Serif", -11, 400),
            label_font: font("MS Sans Serif", -19, 700),
            heading_font: font("Tahoma", -12, 700),
            equation_font: font("MS Sans Serif", -16, 700),
            button_font: font("MS Sans Serif", -13, 400),
            bit_font: font("Tahoma", -10, 400),
        });
        if [
            app.gold_brush,
            app.background_brush,
            app.edit_font,
            app.label_font,
            app.heading_font,
            app.equation_font,
            app.button_font,
            app.bit_font,
        ]
        .iter()
        .any(|handle| handle.is_null())
        {
            return Err(last_error("Cannot create calculator drawing resources"));
        }
        let common = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_WIN95_CLASSES,
        };
        if InitCommonControlsEx(&common) == 0 {
            return Err(last_error("Cannot initialize Windows controls"));
        }
        app.tooltip = CreateWindowExW(
            WS_EX_TOPMOST,
            wide("tooltips_class32").as_ptr(),
            null(),
            WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            window,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if app.tooltip.is_null() {
            return Err(last_error("Cannot create tooltips"));
        }
        SendMessageW(app.tooltip, TTM_SETMAXTIPWIDTH, 0, 360);

        for column in 0..64 {
            let bit = 63 - column;
            let child = app.control(
                "BUTTON",
                &format!("Bit {bit}"),
                BS_OWNERDRAW as u32,
                0,
                (column * 12, 0, 12, 27),
                (4001 + bit) as u16,
            )?;
            SendMessageW(child, WM_SETFONT, app.bit_font as usize, 0);
            app.add_tooltip(
                child,
                &format!("Bit {bit}: click to toggle in the selected input (A or B)."),
            )?;
        }
        for column in 0..16 {
            let child = app.edit(
                (1034 - column) as u16,
                (column * 48, 27, 48, 23),
                false,
                true,
            )?;
            app.add_tooltip(child, "Hexadecimal nibble of the selected row, most significant first. Type 0-F to edit A or B directly. C is read-only.")?;
        }
        for (index, (id, register, base)) in FIELDS.iter().enumerate() {
            let (x, width) = match base {
                Base::Decimal => (48, 132),
                Base::Binary => (204, 390),
                Base::Hex => (618, 114),
            };
            let y = [66, 92, 131][index / 3];
            let child = app.edit(*id, (x, y, width, 23), *register == Register::C, false)?;
            let help = if *register == Register::C {
                "C is the result of the selected operation. Select this row to display C in the LEDs and nibble strip. Ctrl+C copies the result."
            } else {
                "Enter an unsigned 64-bit number in this base. Other bases and C update immediately. Select A or B to edit its LEDs or hexadecimal nibbles. Ctrl+A selects all; Ctrl+V pastes."
            };
            app.add_tooltip(child, help)?;
        }
        for (id, label, rect, help) in [
            (
                1035,
                "<<",
                (180, 66, 24, 26),
                "A = A << Shift-Value. Overflow leaves A unchanged.",
            ),
            (
                1036,
                ">>",
                (594, 66, 24, 26),
                "A = A >> Shift-Value (logical right shift).",
            ),
            (
                1071,
                "<<",
                (180, 92, 24, 26),
                "B = B << Shift-Value. Overflow leaves B unchanged.",
            ),
            (
                1072,
                ">>",
                (594, 92, 24, 26),
                "B = B >> Shift-Value (logical right shift).",
            ),
            (1063, "~", (732, 66, 21, 26), "A = ~A. Invert all 64 bits."),
            (1075, "~", (732, 92, 21, 26), "B = ~B. Invert all 64 bits."),
        ] {
            let child = app.control(
                "BUTTON",
                label,
                WS_TABSTOP | BS_PUSHBUTTON as u32,
                0,
                rect,
                id,
            )?;
            app.add_tooltip(child, help)?;
        }
        for (index, (id, _, label)) in OPERATIONS.iter().enumerate() {
            let child = app.control(
                "BUTTON",
                label,
                WS_TABSTOP | BS_OWNERDRAW as u32,
                0,
                (48 + index as i32 * 48, 164, 45, 20),
                *id,
            )?;
            SendMessageW(child, WM_SETFONT, app.button_font as usize, 0);
            app.add_tooltip(
                child,
                match id {
                    1059 => "C = A & B. Bitwise AND.",
                    1060 => "C = A | B. Bitwise OR.",
                    1061 => "C = A ^ B. Bitwise XOR.",
                    _ => "C = 0. No operation.",
                },
            )?;
        }
        let shift = app.edit(1080, (570, 164, 24, 20), false, false)?;
        SetWindowTextW(shift, wide("1").as_ptr());
        app.add_tooltip(shift, "Number of bits to shift (1 through 63).")?;
        app.control("STATIC", "", 0, 0, (24, 184, 720, 13), 1090)?;
        Ok(app)
    }

    unsafe fn control(
        &self,
        class: &str,
        text: &str,
        style: u32,
        extended: u32,
        rect: (i32, i32, i32, i32),
        id: u16,
    ) -> Result<HWND, String> {
        let child = CreateWindowExW(
            extended,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            rect.0,
            rect.1,
            rect.2,
            rect.3,
            self.window,
            id as usize as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        if child.is_null() {
            return Err(last_error(&format!("Cannot create control {id}")));
        }
        SendMessageW(child, WM_SETFONT, self.edit_font as usize, 0);
        Ok(child)
    }

    unsafe fn edit(
        &self,
        id: u16,
        rect: (i32, i32, i32, i32),
        readonly: bool,
        centered: bool,
    ) -> Result<HWND, String> {
        let alignment = if centered { ES_CENTER } else { ES_RIGHT };
        let nibble = (1019..=1034).contains(&id);
        let style = WS_TABSTOP
            | alignment as u32
            | ES_AUTOHSCROLL as u32
            | if nibble { ES_UPPERCASE as u32 } else { 0 }
            | if readonly { ES_READONLY as u32 } else { 0 };
        let child = self.control("EDIT", "0", style, WS_EX_CLIENTEDGE, rect, id)?;
        SendMessageW(child, EM_SETLIMITTEXT, if nibble { 1 } else { 80 }, 0);
        if SetWindowSubclass(child, Some(edit_proc), 1, 0) == 0 {
            return Err(last_error("Cannot initialize edit keyboard support"));
        }
        Ok(child)
    }

    unsafe fn add_tooltip(&mut self, child: HWND, text: &str) -> Result<(), String> {
        self.tooltip_text.push(wide(text));
        let mut tool: TTTOOLINFOW = zeroed();
        // The unthemed common-controls DLL uses TOOLINFO v2, without lpReserved.
        tool.cbSize = std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32;
        tool.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
        tool.hwnd = self.window;
        tool.uId = child as usize;
        tool.lpszText = self.tooltip_text.last_mut().unwrap().as_mut_ptr();
        if SendMessageW(self.tooltip, TTM_ADDTOOLW, 0, &tool as *const _ as isize) == 0 {
            return Err(format!(
                "Cannot attach tooltip to control {}",
                GetDlgCtrlID(child)
            ));
        }
        Ok(())
    }

    unsafe fn field(&self, id: u16) -> HWND {
        GetDlgItem(self.window, id as i32)
    }

    unsafe fn refresh(&self, skip: Option<u16>) {
        self.updating.set(true);
        let calc = self.calculator.get();
        for (id, register, base) in FIELDS {
            if skip != Some(id) {
                SetWindowTextW(
                    self.field(id),
                    wide(&base.format(calc.value(register))).as_ptr(),
                );
            }
        }
        let displayed = calc.value(calc.active);
        for nibble in 0..16 {
            let id = 1019 + nibble as u16;
            let child = self.field(id);
            SendMessageW(
                child,
                EM_SETREADONLY,
                (calc.active == Register::C) as usize,
                0,
            );
            if skip != Some(id) {
                let text = format!("{:X}", (displayed >> (nibble * 4)) & 15);
                SetWindowTextW(child, wide(&text).as_ptr());
            }
        }
        for bit in 0..64 {
            let on = displayed & (1u64 << bit) != 0;
            let child = self.field(4001 + bit);
            EnableWindow(child, (calc.active != Register::C) as i32);
            SetWindowTextW(
                child,
                wide(&format!("{:?} bit {bit}: {}", calc.active, u8::from(on))).as_ptr(),
            );
            InvalidateRect(child, null(), 0);
        }
        for (id, _, _) in OPERATIONS {
            InvalidateRect(self.field(id), null(), 0);
        }
        self.update_status();
        self.updating.set(false);
        InvalidateRect(self.window, null(), 0);
    }

    unsafe fn update_status(&self) {
        let text = self
            .error
            .get()
            .map(|(row, error)| format!("{row:?}: {error}"))
            .unwrap_or_default();
        SetWindowTextW(self.field(1090), wide(&text).as_ptr());
    }

    unsafe fn command(&self, id: u16, notification: u16) {
        if self.updating.get() {
            return;
        }
        if let Some((_, register, base)) = FIELDS.iter().find(|field| field.0 == id) {
            if notification as u32 == EN_SETFOCUS {
                let mut calc = self.calculator.get();
                calc.active = *register;
                self.calculator.set(calc);
                self.refresh(Some(id));
            } else if notification as u32 == EN_CHANGE && *register != Register::C {
                let mut calc = self.calculator.get();
                calc.active = *register;
                let result = calc.input(*register, *base, &window_text(self.field(id)));
                self.commit(calc, *register, result, Some(id));
            }
            return;
        }
        if (1019..=1034).contains(&id) {
            let mut calc = self.calculator.get();
            if notification as u32 == EN_CHANGE && calc.active != Register::C {
                let result = calc.input_nibble(u32::from(id - 1019), &window_text(self.field(id)));
                self.commit(calc, calc.active, result, Some(id));
            }
            return;
        }
        if id == 1080 {
            if notification as u32 == EN_CHANGE {
                if self.shift_count().is_err() {
                    self.error
                        .set(Some((self.calculator.get().active, CalcError::ShiftRange)));
                } else if self
                    .error
                    .get()
                    .is_some_and(|(_, error)| error == CalcError::ShiftRange)
                {
                    self.error.set(None);
                }
                self.update_status();
            }
            return;
        }
        if notification as u32 != BN_CLICKED {
            return;
        }
        if let Some((_, operation, _)) = OPERATIONS.iter().find(|op| op.0 == id) {
            let mut calc = self.calculator.get();
            calc.operation = *operation;
            self.calculator.set(calc);
            self.refresh(None);
            return;
        }
        if (4001..=4064).contains(&id) {
            let mut calc = self.calculator.get();
            let bit = u32::from(id - 4001);
            let result = calc.toggle_bit(bit);
            self.commit(calc, calc.active, result, None);
            return;
        }
        match id {
            1035 | 1036 | 1071 | 1072 | 1063 | 1075 => {
                let register = if matches!(id, 1035 | 1036 | 1063) {
                    Register::A
                } else {
                    Register::B
                };
                let mut calc = self.calculator.get();
                calc.active = register;
                let result = if matches!(id, 1063 | 1075) {
                    calc.invert(register)
                } else {
                    self.shift_count()
                        .and_then(|count| calc.shift(register, count, matches!(id, 1035 | 1071)))
                };
                self.commit(calc, register, result, None);
                if result == Err(CalcError::ShiftRange) {
                    MessageBoxW(
                        self.window,
                        wide(&CalcError::ShiftRange.to_string()).as_ptr(),
                        wide("Shift-Value Error").as_ptr(),
                        MB_OK | MB_ICONWARNING,
                    );
                    SetFocus(self.field(1080));
                    SendMessageW(self.field(1080), EM_SETSEL, 0, -1);
                }
            }
            _ => {}
        }
    }

    unsafe fn shift_count(&self) -> Result<u32, CalcError> {
        window_text(self.field(1080))
            .parse::<u32>()
            .ok()
            .filter(|count| (1..=63).contains(count))
            .ok_or(CalcError::ShiftRange)
    }

    unsafe fn commit(
        &self,
        calc: Calculator,
        register: Register,
        result: Result<(), CalcError>,
        skip: Option<u16>,
    ) {
        match result {
            Ok(()) => {
                self.calculator.set(calc);
                self.error.set(None);
            }
            Err(error) => {
                self.error.set(Some((register, error)));
                if skip.is_some() {
                    self.update_status();
                    return;
                }
            }
        }
        self.refresh(skip);
    }

    unsafe fn paint(&self) {
        let mut paint: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(self.window, &mut paint);
        let bounds = RECT {
            left: 0,
            top: 0,
            right: WIDTH,
            bottom: HEIGHT,
        };
        FillRect(dc, &bounds, self.background_brush);
        SetBkMode(dc, TRANSPARENT as i32);
        SelectObject(dc, self.heading_font);
        SetTextColor(dc, BLUE);
        for (x, label) in [(48, "dec"), (204, "bin"), (618, "hex")] {
            text(dc, x + 4, 53, &format!("input {label}"));
            text(dc, x + 4, 118, &format!("result {label}"));
        }
        text(dc, 498, 168, "Shift-Value:");
        SelectObject(dc, self.label_font);
        SetTextColor(dc, rgb(0, 0, 0));
        for (row, y) in [("A", 65), ("B", 91), ("C", 130)] {
            text(dc, 26, y, row);
        }
        SelectObject(dc, self.equation_font);
        text(dc, 25, 162, "C=");
        let y = match self.calculator.get().active {
            Register::A => 73,
            Register::B => 99,
            Register::C => 138,
        };
        let marker = RECT {
            left: 7,
            top: y,
            right: 20,
            bottom: y + 13,
        };
        let brush = CreateSolidBrush(RED);
        FillRect(dc, &marker, brush);
        DeleteObject(brush);
        EndPaint(self.window, &paint);
    }

    unsafe fn draw_control(&self, item: &DRAWITEMSTRUCT) {
        let id = item.CtlID as u16;
        let dc = item.hDC;
        let mut rect = item.rcItem;
        if (4001..=4064).contains(&id) {
            let bit = id - 4001;
            let calc = self.calculator.get();
            let on = calc.value(calc.active) & (1u64 << bit) != 0;
            FillRect(dc, &rect, self.background_brush);
            let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
            let old_pen = SelectObject(dc, GetStockObject(DC_PEN));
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
            Ellipse(dc, 1, 1, 11, 11);
            let highlight = if on {
                rgb(255, 248, 204)
            } else {
                rgb(225, 230, 234)
            };
            SetDCBrushColor(dc, highlight);
            SetDCPenColor(dc, highlight);
            Ellipse(dc, 3, 3, 6, 5);
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
            SelectObject(dc, self.bit_font);
            SetTextColor(dc, rgb(40, 48, 55));
            SetBkMode(dc, TRANSPARENT as i32);
            rect.top = 13;
            let label = wide(&bit.to_string());
            DrawTextW(
                dc,
                label.as_ptr(),
                -1,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            if item.itemState & ODS_FOCUS != 0 {
                DrawFocusRect(dc, &item.rcItem);
            }
            return;
        }
        let selected = OPERATIONS
            .iter()
            .any(|op| op.0 == id && op.1 == self.calculator.get().operation);
        let brush = CreateSolidBrush(if selected {
            rgb(255, 255, 0)
        } else {
            rgb(205, 205, 205)
        });
        FillRect(dc, &rect, brush);
        DeleteObject(brush);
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
        SelectObject(dc, self.button_font);
        SetTextColor(dc, if selected { RED } else { rgb(64, 64, 64) });
        let label = window_text(item.hwndItem);
        let label = if id == 1059 { "A & B" } else { &label };
        let label = wide(label);
        DrawTextW(
            dc,
            label.as_ptr(),
            -1,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        if item.itemState & ODS_FOCUS != 0 {
            InflateRect(&mut rect, -3, -3);
            DrawFocusRect(dc, &rect);
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            for object in [
                self.gold_brush,
                self.background_brush,
                self.edit_font,
                self.label_font,
                self.heading_font,
                self.equation_font,
                self.button_font,
                self.bit_font,
            ] {
                if !object.is_null() {
                    DeleteObject(object);
                }
            }
        }
    }
}

unsafe fn font(face: &str, height: i32, weight: i32) -> HFONT {
    CreateFontW(
        height,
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
        DEFAULT_QUALITY as u32,
        DEFAULT_PITCH as u32,
        wide(face).as_ptr(),
    )
}

unsafe fn text(dc: HDC, x: i32, y: i32, value: &str) {
    let value = wide(value);
    TextOutW(dc, x, y, value.as_ptr(), value.len() as i32 - 1);
}

unsafe fn window_text(window: HWND) -> String {
    let length = GetWindowTextLengthW(window).max(0) as usize;
    let mut buffer = vec![0; length + 1];
    let copied = GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32);
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

unsafe extern "system" fn edit_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass: usize,
    _data: usize,
) -> LRESULT {
    if message == WM_KEYDOWN && wparam == b'A' as usize && GetKeyState(VK_CONTROL as i32) < 0 {
        SendMessageW(window, EM_SETSEL, 0, -1);
        return 0;
    }
    if message == WM_CHAR && wparam == 1 {
        return 0;
    }
    if (1019..=1034).contains(&GetDlgCtrlID(window))
        && (message == WM_PASTE || (message == WM_CHAR && wparam >= 0x20 && wparam != 0x7F))
    {
        SendMessageW(window, EM_SETSEL, 0, -1);
    }
    DefSubclassProc(window, message, wparam, lparam)
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_CREATE {
        return match App::create(window) {
            Ok(app) => {
                let app = Box::into_raw(app);
                SetWindowLongPtrW(window, GWLP_USERDATA, app as isize);
                (*app).refresh(None);
                0
            }
            Err(error) => {
                show_startup_error(&error);
                -1
            }
        };
    }
    let app = GetWindowLongPtrW(window, GWLP_USERDATA) as *const App;
    if !app.is_null() {
        let app = &*app;
        match message {
            WM_COMMAND => {
                app.command((wparam & 0xFFFF) as u16, ((wparam >> 16) & 0xFFFF) as u16);
                return 0;
            }
            WM_PAINT => {
                app.paint();
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_DRAWITEM => {
                app.draw_control(&*(lparam as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                let dc = wparam as HDC;
                if GetDlgCtrlID(lparam as HWND) == 1090 {
                    SetBkColor(dc, BACKGROUND);
                    SetTextColor(dc, RED);
                    return app.background_brush as isize;
                }
                SetBkColor(dc, GOLD);
                SetTextColor(dc, rgb(0, 0, 0));
                return app.gold_brush as isize;
            }
            WM_SETFOCUS => {
                SetFocus(app.field(1001));
                return 0;
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return 0;
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                drop(Box::from_raw(app as *const App as *mut App));
            }
            _ => {}
        }
    }
    DefWindowProcW(window, message, wparam, lparam)
}

pub fn show_startup_error(error: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(error).as_ptr(),
            wide("Hex Calculator Error").as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn run() -> Result<(), String> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class_name = wide(CLASS);
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class_name.as_ptr(),
            ..zeroed()
        };
        if RegisterClassW(&class) == 0 {
            return Err(last_error("Cannot register calculator window"));
        }
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let extended = WS_EX_CONTROLPARENT | WS_EX_APPWINDOW | WS_EX_DLGMODALFRAME;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: WIDTH,
            bottom: HEIGHT,
        };
        if AdjustWindowRectEx(&mut rect, style, 0, extended) == 0 {
            return Err(last_error("Cannot size calculator window"));
        }
        let window = CreateWindowExW(
            extended,
            class_name.as_ptr(),
            wide("Hex Calculator - Rust").as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            null_mut(),
            null_mut(),
            instance,
            null::<c_void>(),
        );
        if window.is_null() {
            return Err(last_error("Cannot create calculator window"));
        }
        ShowWindow(window, SW_SHOWNORMAL);
        UpdateWindow(window);
        let mut message: MSG = zeroed();
        loop {
            match GetMessageW(&mut message, null_mut(), 0, 0) {
                -1 => return Err(last_error("Windows message loop failed")),
                0 => return Ok(()),
                _ => {
                    if IsDialogMessageW(window, &message) == 0 {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
        }
    }
}
