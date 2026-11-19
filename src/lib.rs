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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_full_unsigned_range_between_all_bases() {
        for value in [0, 1, 0xAA, 0x8000_0000_0000_0001, u64::MAX] {
            for base in [Base::Decimal, Base::Binary, Base::Hex] {
                assert_eq!(base.parse(&base.format(value)), Ok(value));
            }
        }
        assert_eq!(Base::Hex.parse("abcdef"), Ok(0xAB_CDEF));
        assert_eq!(Base::Binary.format(0), "0");
    }

    #[test]
    fn rejects_invalid_and_overflowing_inputs_without_changing_operand() {
        let mut calc = Calculator {
            a: 42,
            ..Calculator::default()
        };
        for (base, text, error) in [
            (Base::Decimal, "18446744073709551616", CalcError::Overflow),
            (Base::Hex, "10000000000000000", CalcError::Overflow),
            (Base::Binary, &"1".repeat(65), CalcError::Overflow),
            (Base::Decimal, "-1", CalcError::InvalidDigit(Base::Decimal)),
            (Base::Decimal, "+1", CalcError::InvalidDigit(Base::Decimal)),
            (Base::Binary, "102", CalcError::InvalidDigit(Base::Binary)),
            (Base::Hex, "0xFF", CalcError::InvalidDigit(Base::Hex)),
            (Base::Hex, "FG", CalcError::InvalidDigit(Base::Hex)),
        ] {
            assert_eq!(calc.input(Register::A, base, text), Err(error));
            assert_eq!(calc.a, 42);
        }
        calc.input(Register::A, Base::Hex, "").unwrap();
        assert_eq!(calc.a, 0);
    }

    #[test]
    fn calculates_bitwise_results_and_nop() {
        let mut calc = Calculator {
            a: 0xF0,
            b: 0xAA,
            ..Calculator::default()
        };
        for (operation, result) in [
            (Operation::And, 0xA0),
            (Operation::Or, 0xFA),
            (Operation::Xor, 0x5A),
            (Operation::Nop, 0),
        ] {
            calc.operation = operation;
            assert_eq!(calc.result(), result);
        }
        calc.a = u64::MAX;
        calc.operation = Operation::Xor;
        assert_eq!(calc.result(), 0xFFFF_FFFF_FFFF_FF55);
    }

    #[test]
    fn shifts_logically_and_preserves_input_on_overflow_or_bad_count() {
        let mut calc = Calculator {
            a: 0x8000_0000_0000_0001,
            b: 1,
            ..Calculator::default()
        };
        assert_eq!(calc.shift(Register::A, 1, true), Err(CalcError::Overflow));
        assert_eq!(calc.a, 0x8000_0000_0000_0001);
        calc.shift(Register::A, 1, false).unwrap();
        assert_eq!(calc.a, 0x4000_0000_0000_0000);
        calc.shift(Register::B, 63, true).unwrap();
        assert_eq!(calc.b, 1 << 63);
        calc.shift(Register::B, 63, false).unwrap();
        assert_eq!(calc.b, 1);
        for count in [0, 64, u32::MAX] {
            assert_eq!(
                calc.shift(Register::B, count, true),
                Err(CalcError::ShiftRange)
            );
            assert_eq!(calc.b, 1);
        }
    }

    #[test]
    fn edits_every_bit_of_selected_operand_but_not_result() {
        let mut calc = Calculator::default();
        for register in [Register::A, Register::B] {
            calc.active = register;
            for bit in 0..64 {
                let before = calc.value(register);
                calc.toggle_bit(bit).unwrap();
                assert_eq!(calc.value(register), before ^ (1u64 << bit));
            }
            assert_eq!(calc.value(register), u64::MAX);
            calc.invert(register).unwrap();
            assert_eq!(calc.value(register), 0);
        }
        calc.active = Register::C;
        assert_eq!(calc.toggle_bit(0), Err(CalcError::ReadOnly));
        assert_eq!(
            calc.input(Register::C, Base::Hex, "FF"),
            Err(CalcError::ReadOnly)
        );
        calc.active = Register::A;
        assert_eq!(calc.toggle_bit(64), Err(CalcError::Overflow));
        assert_eq!(calc.a, 0);
    }

    #[test]
    fn edits_only_the_selected_nibble_and_operand() {
        let mut calc = Calculator {
            a: 0x1234_5678_9ABC_DEF0,
            b: 0xFEDC_BA98_7654_3210,
            ..Calculator::default()
        };
        calc.input_nibble(15, "f").unwrap();
        calc.input_nibble(0, "a").unwrap();
        assert_eq!(calc.a, 0xF234_5678_9ABC_DEFA);
        assert_eq!(calc.b, 0xFEDC_BA98_7654_3210);

        calc.active = Register::B;
        calc.input_nibble(8, "0").unwrap();
        assert_eq!(calc.a, 0xF234_5678_9ABC_DEFA);
        assert_eq!(calc.b, 0xFEDC_BA90_7654_3210);
        calc.input_nibble(0, "F").unwrap();
        assert_eq!(calc.b, 0xFEDC_BA90_7654_321F);
        calc.input_nibble(0, "").unwrap();
        assert_eq!(calc.b, 0xFEDC_BA90_7654_3210);
    }

    #[test]
    fn rejects_invalid_nibble_edits_without_changing_values() {
        let mut calc = Calculator {
            a: 0x12,
            b: 0x34,
            operation: Operation::Or,
            ..Calculator::default()
        };
        let before = calc;
        for (index, input, error) in [
            (0, "G", CalcError::InvalidDigit(Base::Hex)),
            (0, "10", CalcError::NibbleRange),
            (16, "F", CalcError::Overflow),
            (u32::MAX, "F", CalcError::Overflow),
        ] {
            assert_eq!(calc.input_nibble(index, input), Err(error));
            assert_eq!(calc, before);
        }
        calc.active = Register::C;
        let before = calc;
        assert_eq!(calc.input_nibble(0, "F"), Err(CalcError::ReadOnly));
        assert_eq!(calc, before);
    }
}
