//! Slot number and color code, the two identifiers that seed the scrambler (STD-32 §4.2.2.2,
//! §4.2.6.3, §4.2.6.6).

use crate::CodingError;

/// Slot number SN within the frame, 0..30239 (STD-32 §4.2.2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SlotNumber(u16);

impl SlotNumber {
    /// Slots per frame number period (STD-32 §4.2.2.2).
    pub const COUNT: u16 = 30240;

    pub fn new(sn: u32) -> Result<Self, CodingError> {
        if sn >= u32::from(Self::COUNT) {
            return Err(CodingError::SlotNumberOutOfRange { sn });
        }
        Ok(Self(sn as u16))
    }

    pub const fn get(self) -> u16 {
        self.0
    }

    /// Scrambler seed 2·SN + 1 (STD-32 §4.2.6.3). Fits in 16 bits since SN < 30240.
    pub const fn scrambler_seed(self) -> u16 {
        2 * self.0 + 1
    }

    pub const fn wrapping_add(self, slots: u16) -> Self {
        Self(((self.0 as u32 + slots as u32) % Self::COUNT as u32) as u16)
    }
}

impl std::fmt::Display for SlotNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// 4-bit color code (STD-32 §4.2.6.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColorCode(u8);

impl ColorCode {
    pub const COUNT: u8 = 16;

    pub fn new(cc: u8) -> Result<Self, CodingError> {
        if cc >= Self::COUNT {
            return Err(CodingError::ColorCodeOutOfRange { cc });
        }
        Ok(Self(cc))
    }

    pub const fn get(self) -> u8 {
        self.0
    }

    /// Scrambler seed 2·CC + 1 (STD-32 §4.2.6.3).
    pub const fn scrambler_seed(self) -> u16 {
        2 * self.0 as u16 + 1
    }
}

impl std::fmt::Display for ColorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_number_rejects_values_past_the_frame() {
        assert!(SlotNumber::new(30239).is_ok());
        assert_eq!(
            SlotNumber::new(30240),
            Err(CodingError::SlotNumberOutOfRange { sn: 30240 })
        );
    }

    #[test]
    fn slot_number_seed_and_wrap() {
        let sn = SlotNumber::new(30239).unwrap();
        assert_eq!(sn.scrambler_seed(), 60479);
        assert_eq!(sn.wrapping_add(2).get(), 1);
    }

    #[test]
    fn color_code_rejects_five_bit_values() {
        assert_eq!(ColorCode::new(12).unwrap().scrambler_seed(), 25);
        assert_eq!(
            ColorCode::new(16),
            Err(CodingError::ColorCodeOutOfRange { cc: 16 })
        );
    }
}
