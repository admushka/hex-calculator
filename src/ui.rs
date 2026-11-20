mod styles;

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};

use hex_calculator::{Base, CalcError, Calculator, Operation, Register};
use styles::Style;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::*,
        HiDpi::*,
        Input::KeyboardAndMouse::{EnableWindow, GetFocus, GetKeyState, SetFocus, VK_CONTROL},
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const RED: COLORREF = rgb(220, 0, 0);
const CLASS: &str = "HexCalculator";
const WINDOW_STYLE: u32 = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
const WINDOW_EXTENDED_STYLE: u32 = WS_EX_CONTROLPARENT | WS_EX_APPWINDOW | WS_EX_DLGMODALFRAME;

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
const OPERATIONS: [(u16, Operation); 4] = [
    (1059, Operation::And),
    (1060, Operation::Or),
    (1061, Operation::Xor),
    (1062, Operation::Nop),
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

#[derive(Clone, Copy)]
struct Dpi(u32);

impl Dpi {
    fn scale(self, value: i32) -> i32 {
        let value = i64::from(value) * i64::from(self.0);
        ((value + value.signum() * 48) / 96) as i32
    }

    fn rect(self, (x, y, width, height): (i32, i32, i32, i32)) -> RECT {
        RECT {
            left: self.scale(x),
            top: self.scale(y),
            right: self.scale(x + width),
            bottom: self.scale(y + height),
        }
    }
}

struct Fonts {
    edit: HFONT,
    label: HFONT,
    heading: HFONT,
    equation: HFONT,
    button: HFONT,
    bit: HFONT,
}

impl Fonts {
    unsafe fn create(dpi: Dpi, style: &dyn Style) -> Result<Self, String> {
        let mut fonts = style.fonts(dpi);
        if fonts.handles().iter().any(|handle| handle.is_null()) {
            return Err(last_error("Cannot create calculator fonts"));
        }
        // Fractional scaling can round each digit up enough to clip a 64-bit value.
        let (_, _, binary_width, _) = style.rect(1000).ok_or("Missing binary field layout")?;
        let (_, _, bit_width, _) = style.rect(4001).ok_or("Missing bit layout")?;
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err(last_error("Cannot measure calculator fonts"));
        }
        let border = if style.edit_ex_style() & WS_EX_CLIENTEDGE != 0 {
            GetSystemMetricsForDpi(SM_CXEDGE, dpi.0)
        } else {
            0
        };
        for (handle, value, available) in [
            (
                &mut fonts.edit,
                "0".repeat(64),
                dpi.scale(binary_width - 2 * style.edit_inset()) - 2 * border,
            ),
            (
                &mut fonts.bit,
                "63".into(),
                dpi.scale(bit_width) - dpi.scale(2),
            ),
        ] {
            let mut spec = LOGFONTW::default();
            if GetObjectW(
                *handle,
                size_of::<LOGFONTW>() as i32,
                (&mut spec as *mut LOGFONTW).cast(),
            ) == 0
            {
                let error = last_error("Cannot read calculator font");
                DeleteDC(dc);
                return Err(error);
            }
            let value = wide(&value);
            loop {
                let old = SelectObject(dc, *handle);
                let mut size = SIZE::default();
                let measured =
                    GetTextExtentPoint32W(dc, value.as_ptr(), value.len() as i32 - 1, &mut size);
                SelectObject(dc, old);
                if measured == 0 {
                    let error = last_error("Cannot measure calculator text");
                    DeleteDC(dc);
                    return Err(error);
                }
                if size.cx <= available {
                    break;
                }
                spec.lfHeight += 1;
                if spec.lfHeight == 0 {
                    DeleteDC(dc);
                    return Err("Cannot fit the font in its control".into());
                }
                DeleteObject(*handle);
                *handle = CreateFontIndirectW(&spec);
                if handle.is_null() {
                    let error = last_error("Cannot resize calculator font");
                    DeleteDC(dc);
                    return Err(error);
                }
            }
        }
        DeleteDC(dc);
        Ok(fonts)
    }

    fn handles(&self) -> [HFONT; 6] {
        [
            self.edit,
            self.label,
            self.heading,
            self.equation,
            self.button,
            self.bit,
        ]
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for handle in self.handles() {
            if !handle.is_null() {
                unsafe {
                    DeleteObject(handle);
                }
            }
        }
    }
}

struct Control {
    window: HWND,
    id: u16,
    rect: (i32, i32, i32, i32),
    is_edit: bool,
}

struct Icons {
    large: HICON,
    small: HICON,
}

impl Icons {
    unsafe fn create(dpi: Dpi) -> Result<Self, String> {
        let instance = GetModuleHandleW(null());
        let load = |metric| {
            let size = GetSystemMetricsForDpi(metric, dpi.0);
            LoadImageW(instance, 1 as _, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) as HICON
        };
        let icons = Self {
            large: load(SM_CXICON),
            small: load(SM_CXSMICON),
        };
        if icons.large.is_null() || icons.small.is_null() {
            return Err(last_error("Cannot load the application icon"));
        }
        Ok(icons)
    }

    unsafe fn apply(&self, window: HWND) {
        SendMessageW(window, WM_SETICON, ICON_BIG as usize, self.large as isize);
        SendMessageW(window, WM_SETICON, ICON_SMALL as usize, self.small as isize);
    }
}

impl Drop for Icons {
    fn drop(&mut self) {
        for icon in [self.large, self.small] {
            if !icon.is_null() {
                unsafe {
                    DestroyIcon(icon);
                }
            }
        }
    }
}

struct App {
    window: HWND,
    style: &'static dyn Style,
    dpi: Cell<Dpi>,
    fonts: RefCell<Fonts>,
    icons: RefCell<Icons>,
    controls: RefCell<Vec<Control>>,
    calculator: Cell<Calculator>,
    updating: Cell<bool>,
    error: Cell<Option<(Register, CalcError)>>,
    tooltip: HWND,
    tooltip_text: Vec<Vec<u16>>,
}

impl App {
    unsafe fn create(window: HWND, style: &'static dyn Style) -> Result<Box<Self>, String> {
        let dpi = Dpi(GetDpiForWindow(window));
        let mut app = Box::new(Self {
            window,
            style,
            dpi: Cell::new(dpi),
            fonts: RefCell::new(Fonts::create(dpi, style)?),
            icons: RefCell::new(Icons::create(dpi)?),
            controls: RefCell::new(Vec::new()),
            calculator: Cell::new(Calculator::default()),
            updating: Cell::new(false),
            error: Cell::new(None),
            tooltip: null_mut(),
            tooltip_text: Vec::new(),
        });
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
        SendMessageW(app.tooltip, TTM_SETMAXTIPWIDTH, 0, dpi.scale(360) as isize);

        for column in 0..64 {
            let bit = 63 - column;
            let child = app.control(
                "BUTTON",
                &format!("Bit {bit}"),
                style.button_style((4001 + bit) as u16),
                0,
                (4001 + bit) as u16,
            )?;
            app.add_tooltip(
                child,
                &format!("Bit {bit}: click to toggle in the selected input (A or B)."),
            )?;
        }
        for column in 0..16 {
            let child = app.edit((1034 - column) as u16, false, true)?;
            app.add_tooltip(child, "Hexadecimal nibble of the selected row, most significant first. Type 0-F to edit A or B directly. C is read-only.")?;
        }
        for (id, register, _) in FIELDS {
            let child = app.edit(id, register == Register::C, false)?;
            let help = if register == Register::C {
                "C is the result of the selected operation. Select this row to display C in the LEDs and nibble strip. Ctrl+C copies the result."
            } else {
                "Enter an unsigned 64-bit number in this base. Other bases and C update immediately. Select A or B to edit its LEDs or hexadecimal nibbles. Ctrl+A selects all; Ctrl+V pastes."
            };
            app.add_tooltip(child, help)?;
        }
        for (id, label, help) in [
            (
                1035,
                "<<",
                "A = A << Shift-Value. Overflow leaves A unchanged.",
            ),
            (1036, ">>", "A = A >> Shift-Value (logical right shift)."),
            (
                1071,
                "<<",
                "B = B << Shift-Value. Overflow leaves B unchanged.",
            ),
            (1072, ">>", "B = B >> Shift-Value (logical right shift)."),
            (1063, "~", "A = ~A. Invert all 64 bits."),
            (1075, "~", "B = ~B. Invert all 64 bits."),
        ] {
            let child = app.control("BUTTON", label, WS_TABSTOP | style.button_style(id), 0, id)?;
            app.add_tooltip(child, help)?;
        }
        for (id, _) in OPERATIONS {
            let child = app.control(
                "BUTTON",
                style.operation_label(id),
                WS_TABSTOP | BS_OWNERDRAW as u32,
                0,
                id,
            )?;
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
        let shift = app.edit(1080, false, false)?;
        SetWindowTextW(shift, wide("1").as_ptr());
        app.add_tooltip(shift, "Number of bits to shift (1 through 63).")?;
        app.control("STATIC", "", 0, 0, 1090)?;
        {
            let mut controls = app.controls.borrow_mut();
            controls.sort_by_key(|control| (control.rect.1, control.rect.0));
            let mut previous = HWND_TOP;
            for control in controls.iter() {
                if SetWindowPos(
                    control.window,
                    previous,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                ) == 0
                {
                    return Err(last_error("Cannot set calculator tab order"));
                }
                previous = control.window;
            }
        }
        app.icons.borrow().apply(window);
        Ok(app)
    }

    unsafe fn control(
        &self,
        class: &str,
        text: &str,
        style: u32,
        extended: u32,
        id: u16,
    ) -> Result<HWND, String> {
        let mut rect = self
            .style
            .rect(id)
            .ok_or_else(|| format!("Missing layout for control {id}"))?;
        if class == "EDIT" {
            let inset = self.style.edit_inset();
            rect = (
                rect.0 + inset,
                rect.1 + inset,
                rect.2 - 2 * inset,
                rect.3 - 2 * inset,
            );
        }
        let pixels = self.dpi.get().rect(rect);
        let child = CreateWindowExW(
            extended,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            pixels.left,
            pixels.top,
            pixels.right - pixels.left,
            pixels.bottom - pixels.top,
            self.window,
            id as usize as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        if child.is_null() {
            return Err(last_error(&format!("Cannot create control {id}")));
        }
        let font = self.style.control_font(id, &self.fonts.borrow());
        SendMessageW(child, WM_SETFONT, font as usize, 0);
        self.controls.borrow_mut().push(Control {
            window: child,
            id,
            rect,
            is_edit: class == "EDIT",
        });
        Ok(child)
    }

    unsafe fn change_dpi(&self, dpi: Dpi, suggested: RECT) -> Result<(), String> {
        let icons = Icons::create(dpi)?;
        let old_fonts = self.fonts.replace(Fonts::create(dpi, self.style)?);
        let old_icons = self.icons.replace(icons);
        self.icons.borrow().apply(self.window);
        drop(old_icons);
        self.dpi.set(dpi);
        for control in self.controls.borrow().iter() {
            let font = self.style.control_font(control.id, &self.fonts.borrow());
            SendMessageW(control.window, WM_SETFONT, font as usize, 0);
            if control.is_edit && self.style.edit_inset() != 0 {
                // WM_SETFONT restores native margins; the modern frame supplies its own padding.
                SendMessageW(
                    control.window,
                    EM_SETMARGINS,
                    (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                    0,
                );
            }
        }
        for control in self.controls.borrow().iter() {
            let rect = dpi.rect(control.rect);
            if SetWindowPos(
                control.window,
                null_mut(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ) == 0
            {
                return Err(last_error("Cannot resize calculator control"));
            }
        }
        SendMessageW(self.tooltip, TTM_SETMAXTIPWIDTH, 0, dpi.scale(360) as isize);
        if SetWindowPos(
            self.window,
            null_mut(),
            suggested.left,
            suggested.top,
            suggested.right - suggested.left,
            suggested.bottom - suggested.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        ) == 0
        {
            return Err(last_error("Cannot resize calculator window"));
        }
        drop(old_fonts);
        RedrawWindow(
            self.window,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
        Ok(())
    }

    unsafe fn edit(&self, id: u16, readonly: bool, centered: bool) -> Result<HWND, String> {
        let alignment = if centered { ES_CENTER } else { ES_RIGHT };
        let nibble = (1019..=1034).contains(&id);
        let style = WS_TABSTOP
            | alignment as u32
            | ES_AUTOHSCROLL as u32
            | if nibble { ES_UPPERCASE as u32 } else { 0 }
            | if readonly { ES_READONLY as u32 } else { 0 };
        let child = self.control("EDIT", "0", style, self.style.edit_ex_style(), id)?;
        if self.style.edit_inset() != 0 {
            SendMessageW(
                child,
                EM_SETMARGINS,
                (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                0,
            );
        }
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
        for (id, _) in OPERATIONS {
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
            .unwrap_or_else(|| self.style.help(self.calculator.get()));
        SetWindowTextW(self.field(1090), wide(&text).as_ptr());
    }

    unsafe fn command(&self, id: u16, notification: u16) {
        if self.updating.get() {
            return;
        }
        if matches!(u32::from(notification), EN_SETFOCUS | EN_KILLFOCUS) {
            InvalidateRect(self.window, null(), 0);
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
        if let Some((_, operation)) = OPERATIONS.iter().find(|op| op.0 == id) {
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
        let dpi = self.dpi.get();
        let fonts = self.fonts.borrow();
        let mut paint: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(self.window, &mut paint);
        let mut bounds = RECT::default();
        GetClientRect(self.window, &mut bounds);
        styles::fill(dc, &bounds, self.style.background());
        SetBkMode(dc, TRANSPARENT as i32);
        self.style.paint(
            dc,
            dpi,
            &fonts,
            self.calculator.get(),
            GetDlgCtrlID(GetFocus()) as u16,
        );
        EndPaint(self.window, &paint);
    }

    unsafe fn draw_control(&self, item: &DRAWITEMSTRUCT) {
        self.style.draw_button(
            item,
            self.dpi.get(),
            &self.fonts.borrow(),
            self.calculator.get(),
        );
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
        OUT_TT_ONLY_PRECIS as u32,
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
        let creation = &*(lparam as *const CREATESTRUCTW);
        let legacy = *(creation.lpCreateParams as *const bool);
        return match App::create(window, styles::choose(legacy)) {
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
            WM_DPICHANGED => {
                if let Err(error) =
                    app.change_dpi(Dpi((wparam & 0xFFFF) as u32), *(lparam as *const RECT))
                {
                    show_startup_error(&error);
                    PostMessageW(window, WM_CLOSE, 0, 0);
                }
                return 0;
            }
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
                let id = GetDlgCtrlID(lparam as HWND) as u16;
                let (background, foreground) = app.style.edit_colors(id, app.calculator.get());
                SetBkColor(dc, background);
                SetTextColor(
                    dc,
                    if id == 1090 && app.error.get().is_some() {
                        RED
                    } else {
                        foreground
                    },
                );
                SetDCBrushColor(dc, background);
                return GetStockObject(DC_BRUSH) as isize;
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

unsafe fn create_window(legacy: bool) -> Result<HWND, String> {
    let style = styles::choose(legacy);
    let (width, height) = style.size();
    let instance = GetModuleHandleW(null());
    let class_name = wide(CLASS);
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hIcon: LoadIconW(instance, 1 as _),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class_name.as_ptr(),
        ..zeroed()
    };
    if RegisterClassW(&class) == 0 {
        return Err(last_error("Cannot register calculator window"));
    }
    let dpi = Dpi(GetDpiForSystem());
    let mut rect = dpi.rect((0, 0, width, height));
    if AdjustWindowRectExForDpi(&mut rect, WINDOW_STYLE, 0, WINDOW_EXTENDED_STYLE, dpi.0) == 0 {
        return Err(last_error("Cannot size calculator window"));
    }
    let window = CreateWindowExW(
        WINDOW_EXTENDED_STYLE,
        class_name.as_ptr(),
        wide("Hex Calculator").as_ptr(),
        WINDOW_STYLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        rect.right - rect.left,
        rect.bottom - rect.top,
        null_mut(),
        null_mut(),
        instance,
        &legacy as *const bool as *const c_void,
    );
    if window.is_null() {
        return Err(last_error("Cannot create calculator window"));
    }
    let dpi = Dpi(GetDpiForWindow(window));
    let mut rect = dpi.rect((0, 0, width, height));
    if AdjustWindowRectExForDpi(&mut rect, WINDOW_STYLE, 0, WINDOW_EXTENDED_STYLE, dpi.0) == 0 {
        let error = last_error("Cannot size calculator for its monitor");
        DestroyWindow(window);
        return Err(error);
    }
    if SetWindowPos(
        window,
        null_mut(),
        0,
        0,
        rect.right - rect.left,
        rect.bottom - rect.top,
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
    ) == 0
    {
        let error = last_error("Cannot apply calculator size");
        DestroyWindow(window);
        return Err(error);
    }
    Ok(window)
}

pub fn run() -> Result<(), String> {
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            return Err(last_error("Cannot enable per-monitor DPI awareness"));
        }
    }
    let mut legacy = false;
    for argument in std::env::args_os().skip(1) {
        if argument == "--legacy" {
            legacy = true;
        } else if argument == "--help" || argument == "-h" {
            unsafe {
                MessageBoxW(
                    null_mut(),
                    wide(
                        "Usage: hex-calculator.exe [--legacy]\n\n\
                     Launch without arguments for the modern interface.\n\
                     Use --legacy for the classic compact interface.\n\n\
                     Both interfaces support the same calculator features.",
                    )
                    .as_ptr(),
                    wide("Hex Calculator").as_ptr(),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
            return Ok(());
        } else {
            return Err(format!(
                "Unknown option: {}\nUsage: hex-calculator.exe [--legacy]",
                argument.to_string_lossy()
            ));
        }
    }
    unsafe {
        let window = create_window(legacy)?;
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
