use std::{fmt, num::IntErrorKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Operation {
    And,
    Or,
    Xor,
    #[default]
    Nop,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Register {
    #[default]
    A,
    B,
    C,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    Decimal,
    Binary,
    Hex,
}

impl Base {
    pub fn radix(self) -> u32 {
        match self {
            Self::Decimal => 10,
            Self::Binary => 2,
            Self::Hex => 16,
        }
    }

    pub fn format(self, value: u64) -> String {
        match self {
            Self::Decimal => value.to_string(),
            Self::Binary => format!("{value:b}"),
            Self::Hex => format!("{value:X}"),
        }
    }

    pub fn parse(self, input: &str) -> Result<u64, CalcError> {
        let input = input.trim();
        if input.is_empty() {
            return Ok(0);
        }
        if !input.chars().all(|c| c.is_digit(self.radix())) {
            return Err(CalcError::InvalidDigit(self));
        }
        u64::from_str_radix(input, self.radix()).map_err(|error| match error.kind() {
            IntErrorKind::PosOverflow => CalcError::Overflow,
            _ => CalcError::InvalidDigit(self),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalcError {
    InvalidDigit(Base),
    Overflow,
    ShiftRange,
    NibbleRange,
    ReadOnly,
}

impl fmt::Display for CalcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidDigit(Base::Decimal) => "Use decimal digits 0-9 (unsigned).",
            Self::InvalidDigit(Base::Binary) => "Use binary digits 0 and 1.",
            Self::InvalidDigit(Base::Hex) => "Use hexadecimal digits 0-9 and A-F (no 0x prefix).",
            Self::Overflow => "Error: Overflow. The value must fit in 64 unsigned bits.",
            Self::ShiftRange => "Shift value must be between 1 and 63.",
            Self::NibbleRange => "Use one hexadecimal digit (0-F) per nibble.",
            Self::ReadOnly => "C is a read-only result. Select A or B to edit bits or nibbles.",
        })
    }
}

impl std::error::Error for CalcError {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Calculator {
    pub a: u64,
    pub b: u64,
    pub operation: Operation,
    pub active: Register,
}

impl Calculator {
    pub fn result(self) -> u64 {
        match self.operation {
            Operation::And => self.a & self.b,
            Operation::Or => self.a | self.b,
            Operation::Xor => self.a ^ self.b,
            Operation::Nop => 0,
        }
    }

    pub fn value(self, register: Register) -> u64 {
        match register {
            Register::A => self.a,
            Register::B => self.b,
            Register::C => self.result(),
        }
    }

    pub fn set(&mut self, register: Register, value: u64) -> Result<(), CalcError> {
        match register {
            Register::A => self.a = value,
            Register::B => self.b = value,
            Register::C => return Err(CalcError::ReadOnly),
        }
        Ok(())
    }

    pub fn input(&mut self, register: Register, base: Base, input: &str) -> Result<(), CalcError> {
        self.set(register, base.parse(input)?)
    }

    pub fn input_nibble(&mut self, nibble: u32, input: &str) -> Result<(), CalcError> {
        if nibble >= 16 {
            return Err(CalcError::Overflow);
        }
        let input = input.trim();
        if input.len() > 1 {
            return Err(CalcError::NibbleRange);
        }
        let digit = Base::Hex.parse(input)?;
        let shift = nibble * 4;
        let value = (self.value(self.active) & !(0xFu64 << shift)) | (digit << shift);
        self.set(self.active, value)
    }

    pub fn toggle_bit(&mut self, bit: u32) -> Result<(), CalcError> {
        let mask = 1u64.checked_shl(bit).ok_or(CalcError::Overflow)?;
        self.set(self.active, self.value(self.active) ^ mask)
    }

    pub fn invert(&mut self, register: Register) -> Result<(), CalcError> {
        self.set(register, !self.value(register))
    }

    pub fn shift(&mut self, register: Register, count: u32, left: bool) -> Result<(), CalcError> {
        if !(1..=63).contains(&count) {
            return Err(CalcError::ShiftRange);
        }
        let value = self.value(register);
        if left && value > (u64::MAX >> count) {
            return Err(CalcError::Overflow);
        }
        self.set(register, if left { value << count } else { value >> count })
    }
}
