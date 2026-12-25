//! Typed Slot Descriptor Block fields (STD-32 §4.2.5).
//!
//! [`Sdb::from_descrambled`] reads the 37 descrambled SDB bits. Bit 0 is C (the carrier holds the
//! PCCH) and bits 1–4 the type. Bits 5–36 depend on the type:
//!
//! | Type | Bits 5–36 |
//! |---|---|
//! | $0 unassigned | 5–8 PCCH_Interleave code, 9–12 BCCH_Interleave code, 13–16 unknown, 17–28 PCCH carrier, 29–36 unknown (US layout, STD-32 leaves them unused) |
//! | $1 BCCH | 5–8, 9–12 interleave codes, 13–20 FN, 21 constant 1, 22–36 SN |
//! | $2 CCCH | 5–8, 9–12 interleave codes, 13–20, 21–28, 29–36 partial IDs of PTU 0, 1, 2 |
//! | $3 TCCH | 5–12 unknown, 13–20 FN, 21 constant 1, 22–36 SN |
//! | $4 DCCH, $9 TCH + ACCH single user | 5–28 Layer-3 ID, 29–32 zero, 33–36 time alignment |
//! | $8 TCH + ACCH multi-user | 5–28 talker ID, 29–32 supervision, 33–36 time alignment |
//! | $A PCH | 5–7 flags, 8–12 down-counter, 13–17 small field, 18 constant 1, 19–36 zero |
//! | $B uplink access (US) | 5–7 flags, 8–12 counter, 13–17 small field, 18–36 a 19-bit value |
//!
//! Time alignment is in steps of 62.5 µs. On US iDEN it sits in bits 33–36, as STD-32's figure
//! draws it, and equals the Immediate Assignment's time alignment.

use serde::Serialize;

use dimrs_coding::sdb::{SDB_TYPE_BITS, SDB_TYPE_START, SdbBits};

use crate::L2Error;
use crate::pcch_schedule::{INTERLEAVE_BY_CODE, interleave_code};

/// SDB type nibble, bits 1–4 (STD-32 §4.2.5). Wire values are the discriminants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[repr(u8)]
pub enum SdbType {
    Unassigned = 0x0,
    Bcch = 0x1,
    Ccch = 0x2,
    Tcch = 0x3,
    Dcch = 0x4,
    Reserved5 = 0x5,
    Reserved6 = 0x6,
    Reserved7 = 0x7,
    TchMultiUser = 0x8,
    TchSingleUser = 0x9,
    Pch = 0xA,
    UplinkAccess = 0xB,
    ReservedC = 0xC,
    ReservedD = 0xD,
    ReservedE = 0xE,
    Test = 0xF,
}

impl SdbType {
    pub const ALL: [Self; 16] = [
        Self::Unassigned,
        Self::Bcch,
        Self::Ccch,
        Self::Tcch,
        Self::Dcch,
        Self::Reserved5,
        Self::Reserved6,
        Self::Reserved7,
        Self::TchMultiUser,
        Self::TchSingleUser,
        Self::Pch,
        Self::UplinkAccess,
        Self::ReservedC,
        Self::ReservedD,
        Self::ReservedE,
        Self::Test,
    ];

    pub const fn from_nibble(nibble: u8) -> Self {
        Self::ALL[(nibble & ((1 << SDB_TYPE_BITS) - 1)) as usize]
    }

    /// The type nibble is never scrambled, so raw and descrambled bits give the same type.
    pub fn of(bits: &SdbBits) -> Self {
        Self::from_nibble(dimrs_coding::sdb::sdb_type(bits))
    }

    pub const fn wire(self) -> u8 {
        self as u8
    }
}

/// PCCH_Interleave and BCCH_Interleave from the two 4-bit interleave codes (Table 4.2.2.3-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct PcchInterleaves {
    pub pcch_interleave: u8,
    pub bcch_interleave: u8,
}

impl PcchInterleaves {
    pub fn codes(&self) -> Result<(u8, u8), L2Error> {
        Ok((
            interleave_code(self.pcch_interleave)?,
            interleave_code(self.bcch_interleave)?,
        ))
    }
}

/// SDB $0 on US iDEN: a description of the serving cell's PCCH.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct UnassignedSdb {
    pub interleaves: PcchInterleaves,
    /// Bits 13–16, meaning unknown.
    pub bits13_16: u8,
    pub pcch_carrier: u16,
    /// Bits 29–36, meaning unknown.
    pub bits29_36: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct BcchSdb {
    pub interleaves: PcchInterleaves,
    /// FN, bits 13–20.
    pub frame_number: u8,
    /// Bit 21, always 1 on air ("%1" in STD-32).
    pub bit21: bool,
    /// SN, bits 22–36. A 15-bit field, so a corrupt value can exceed the SN range.
    pub slot_number: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CcchSdb {
    pub interleaves: PcchInterleaves,
    /// Partial ID of PTU 0, 1 and 2. See [`crate::ccch`].
    pub partial_ids: [u8; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct TcchSdb {
    /// Bits 5–12, meaning unknown.
    pub bits5_12: u8,
    pub frame_number: u8,
    pub bit21: bool,
    pub slot_number: u16,
}

/// SDB $4 DCCH and $9 single-user TCH.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct DedicatedSdb {
    /// Layer-3 ID, equal to the Immediate Assignment's Random Reference.
    pub l3_id: u32,
    /// Bits 29–32, zero on air.
    pub bits29_32: u8,
    /// Time alignment in steps of 62.5 µs.
    pub time_alignment: u8,
}

/// SDB $8 multi-user TCH.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct TchMultiUserSdb {
    /// Individual ID IE octets 2–4 of the talker, 0 when the talker is on another cell.
    pub talker_id: u32,
    /// Supervision nibble (Table 4.2.5.8-1).
    pub supervision: u8,
    /// Time alignment in steps of 62.5 µs.
    pub time_alignment: u8,
}

/// SDB $A PCH, which is not in STD-32.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct PchSdb {
    /// Bits 5–7.
    pub flags: u8,
    /// Bits 8–12, a per-slot down-counter.
    pub counter: u8,
    /// Bits 13–17.
    pub bits13_17: u8,
    /// Bit 18, 1 on packet carriers.
    pub bit18: bool,
    /// Bits 19–36, zero on air.
    pub bits19_36: u32,
}

/// SDB $B uplink access on US iDEN, reserved in STD-32.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct UplinkAccessSdb {
    /// Bits 5–7.
    pub flags: u8,
    /// Bits 8–12.
    pub counter: u8,
    /// Bits 13–17.
    pub bits13_17: u8,
    /// Bits 18–36, repeated in two consecutive slots.
    pub value: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SdbPayload {
    Unassigned(UnassignedSdb),
    Bcch(BcchSdb),
    Ccch(CcchSdb),
    Tcch(TcchSdb),
    Dcch(DedicatedSdb),
    TchMultiUser(TchMultiUserSdb),
    TchSingleUser(DedicatedSdb),
    Pch(PchSdb),
    UplinkAccess(UplinkAccessSdb),
    /// $5–$7, $C–$F: the raw 32-bit payload.
    Reserved {
        sdb_type: SdbType,
        payload: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Sdb {
    /// C bit: the carrier holds the PCCH.
    pub c: bool,
    pub payload: SdbPayload,
}

const C_BIT: usize = 0;
const PAYLOAD_START: usize = 5;
const PAYLOAD_BITS: usize = 32;
const PCCH_CODE_START: usize = 5;
const BCCH_CODE_START: usize = 9;
const CODE_BITS: usize = 4;
const FN_START: usize = 13;
const FN_BITS: usize = 8;
const CONSTANT_BIT: usize = 21;
const SN_START: usize = 22;
const SN_BITS: usize = 15;
const PARTIAL_ID_START: usize = 13;
const PARTIAL_ID_BITS: usize = 8;
const ID_START: usize = 5;
const ID_BITS: usize = 24;
const NIBBLE_29_START: usize = 29;
const NIBBLE_BITS: usize = 4;
const TA_START: usize = 33;
const UNASSIGNED_BITS13_16_START: usize = 13;
const UNASSIGNED_CARRIER_START: usize = 17;
const CARRIER_BITS: usize = 12;
const UNASSIGNED_BITS29_36_START: usize = 29;
const BYTE_BITS: usize = 8;
const TCCH_BITS5_12_START: usize = 5;
const FLAGS_START: usize = 5;
const FLAGS_BITS: usize = 3;
const COUNTER_START: usize = 8;
const COUNTER_BITS: usize = 5;
const SMALL_FIELD_START: usize = 13;
const SMALL_FIELD_BITS: usize = 5;
const PCH_BIT18: usize = 18;
const PCH_TAIL_START: usize = 19;
const PCH_TAIL_BITS: usize = 18;
const ACCESS_VALUE_START: usize = 18;
const ACCESS_VALUE_BITS: usize = 19;

impl Sdb {
    pub fn from_descrambled(bits: &SdbBits) -> Self {
        let field = |start, len| bits.uint(start, len) as u32;
        let interleaves = || PcchInterleaves {
            pcch_interleave: INTERLEAVE_BY_CODE[field(PCCH_CODE_START, CODE_BITS) as usize],
            bcch_interleave: INTERLEAVE_BY_CODE[field(BCCH_CODE_START, CODE_BITS) as usize],
        };
        let dedicated = || DedicatedSdb {
            l3_id: field(ID_START, ID_BITS),
            bits29_32: field(NIBBLE_29_START, NIBBLE_BITS) as u8,
            time_alignment: field(TA_START, NIBBLE_BITS) as u8,
        };
        let sdb_type = SdbType::of(bits);
        let payload = match sdb_type {
            SdbType::Unassigned => SdbPayload::Unassigned(UnassignedSdb {
                interleaves: interleaves(),
                bits13_16: field(UNASSIGNED_BITS13_16_START, NIBBLE_BITS) as u8,
                pcch_carrier: field(UNASSIGNED_CARRIER_START, CARRIER_BITS) as u16,
                bits29_36: field(UNASSIGNED_BITS29_36_START, BYTE_BITS) as u8,
            }),
            SdbType::Bcch => SdbPayload::Bcch(BcchSdb {
                interleaves: interleaves(),
                frame_number: field(FN_START, FN_BITS) as u8,
                bit21: bits[CONSTANT_BIT] == 1,
                slot_number: field(SN_START, SN_BITS) as u16,
            }),
            SdbType::Ccch => SdbPayload::Ccch(CcchSdb {
                interleaves: interleaves(),
                partial_ids: std::array::from_fn(|p| {
                    field(PARTIAL_ID_START + PARTIAL_ID_BITS * p, PARTIAL_ID_BITS) as u8
                }),
            }),
            SdbType::Tcch => SdbPayload::Tcch(TcchSdb {
                bits5_12: field(TCCH_BITS5_12_START, BYTE_BITS) as u8,
                frame_number: field(FN_START, FN_BITS) as u8,
                bit21: bits[CONSTANT_BIT] == 1,
                slot_number: field(SN_START, SN_BITS) as u16,
            }),
            SdbType::Dcch => SdbPayload::Dcch(dedicated()),
            SdbType::TchSingleUser => SdbPayload::TchSingleUser(dedicated()),
            SdbType::TchMultiUser => SdbPayload::TchMultiUser(TchMultiUserSdb {
                talker_id: field(ID_START, ID_BITS),
                supervision: field(NIBBLE_29_START, NIBBLE_BITS) as u8,
                time_alignment: field(TA_START, NIBBLE_BITS) as u8,
            }),
            SdbType::Pch => SdbPayload::Pch(PchSdb {
                flags: field(FLAGS_START, FLAGS_BITS) as u8,
                counter: field(COUNTER_START, COUNTER_BITS) as u8,
                bits13_17: field(SMALL_FIELD_START, SMALL_FIELD_BITS) as u8,
                bit18: bits[PCH_BIT18] == 1,
                bits19_36: field(PCH_TAIL_START, PCH_TAIL_BITS),
            }),
            SdbType::UplinkAccess => SdbPayload::UplinkAccess(UplinkAccessSdb {
                flags: field(FLAGS_START, FLAGS_BITS) as u8,
                counter: field(COUNTER_START, COUNTER_BITS) as u8,
                bits13_17: field(SMALL_FIELD_START, SMALL_FIELD_BITS) as u8,
                value: field(ACCESS_VALUE_START, ACCESS_VALUE_BITS),
            }),
            sdb_type => SdbPayload::Reserved {
                sdb_type,
                payload: field(PAYLOAD_START, PAYLOAD_BITS),
            },
        };
        Self {
            c: bits[C_BIT] == 1,
            payload,
        }
    }

    /// Fields the type does not define are zero.
    pub fn to_descrambled(&self) -> Result<SdbBits, L2Error> {
        let mut bits = SdbBits::zeros();
        bits.set(C_BIT, self.c);
        bits.set_uint(
            SDB_TYPE_START,
            SDB_TYPE_BITS,
            u64::from(self.sdb_type().wire()),
        );
        let interleaves = |bits: &mut SdbBits, il: PcchInterleaves| -> Result<(), L2Error> {
            let (pcch, bcch) = il.codes()?;
            bits.set_uint(PCCH_CODE_START, CODE_BITS, u64::from(pcch));
            bits.set_uint(BCCH_CODE_START, CODE_BITS, u64::from(bcch));
            Ok(())
        };
        let dedicated = |bits: &mut SdbBits, d: DedicatedSdb| {
            bits.set_uint(ID_START, ID_BITS, u64::from(d.l3_id));
            bits.set_uint(NIBBLE_29_START, NIBBLE_BITS, u64::from(d.bits29_32));
            bits.set_uint(TA_START, NIBBLE_BITS, u64::from(d.time_alignment));
        };
        match self.payload {
            SdbPayload::Unassigned(u) => {
                interleaves(&mut bits, u.interleaves)?;
                bits.set_uint(
                    UNASSIGNED_BITS13_16_START,
                    NIBBLE_BITS,
                    u64::from(u.bits13_16),
                );
                bits.set_uint(
                    UNASSIGNED_CARRIER_START,
                    CARRIER_BITS,
                    u64::from(u.pcch_carrier),
                );
                bits.set_uint(
                    UNASSIGNED_BITS29_36_START,
                    BYTE_BITS,
                    u64::from(u.bits29_36),
                );
            }
            SdbPayload::Bcch(b) => {
                interleaves(&mut bits, b.interleaves)?;
                bits.set_uint(FN_START, FN_BITS, u64::from(b.frame_number));
                bits.set(CONSTANT_BIT, b.bit21);
                bits.set_uint(SN_START, SN_BITS, u64::from(b.slot_number));
            }
            SdbPayload::Ccch(c) => {
                interleaves(&mut bits, c.interleaves)?;
                for (p, id) in c.partial_ids.iter().enumerate() {
                    bits.set_uint(
                        PARTIAL_ID_START + PARTIAL_ID_BITS * p,
                        PARTIAL_ID_BITS,
                        u64::from(*id),
                    );
                }
            }
            SdbPayload::Tcch(t) => {
                bits.set_uint(TCCH_BITS5_12_START, BYTE_BITS, u64::from(t.bits5_12));
                bits.set_uint(FN_START, FN_BITS, u64::from(t.frame_number));
                bits.set(CONSTANT_BIT, t.bit21);
                bits.set_uint(SN_START, SN_BITS, u64::from(t.slot_number));
            }
            SdbPayload::Dcch(d) | SdbPayload::TchSingleUser(d) => dedicated(&mut bits, d),
            SdbPayload::TchMultiUser(t) => {
                bits.set_uint(ID_START, ID_BITS, u64::from(t.talker_id));
                bits.set_uint(NIBBLE_29_START, NIBBLE_BITS, u64::from(t.supervision));
                bits.set_uint(TA_START, NIBBLE_BITS, u64::from(t.time_alignment));
            }
            SdbPayload::Pch(p) => {
                bits.set_uint(FLAGS_START, FLAGS_BITS, u64::from(p.flags));
                bits.set_uint(COUNTER_START, COUNTER_BITS, u64::from(p.counter));
                bits.set_uint(SMALL_FIELD_START, SMALL_FIELD_BITS, u64::from(p.bits13_17));
                bits.set(PCH_BIT18, p.bit18);
                bits.set_uint(PCH_TAIL_START, PCH_TAIL_BITS, u64::from(p.bits19_36));
            }
            SdbPayload::UplinkAccess(a) => {
                bits.set_uint(FLAGS_START, FLAGS_BITS, u64::from(a.flags));
                bits.set_uint(COUNTER_START, COUNTER_BITS, u64::from(a.counter));
                bits.set_uint(SMALL_FIELD_START, SMALL_FIELD_BITS, u64::from(a.bits13_17));
                bits.set_uint(ACCESS_VALUE_START, ACCESS_VALUE_BITS, u64::from(a.value));
            }
            SdbPayload::Reserved { payload, .. } => {
                bits.set_uint(PAYLOAD_START, PAYLOAD_BITS, u64::from(payload));
            }
        }
        Ok(bits)
    }

    pub fn sdb_type(&self) -> SdbType {
        match self.payload {
            SdbPayload::Unassigned(_) => SdbType::Unassigned,
            SdbPayload::Bcch(_) => SdbType::Bcch,
            SdbPayload::Ccch(_) => SdbType::Ccch,
            SdbPayload::Tcch(_) => SdbType::Tcch,
            SdbPayload::Dcch(_) => SdbType::Dcch,
            SdbPayload::TchMultiUser(_) => SdbType::TchMultiUser,
            SdbPayload::TchSingleUser(_) => SdbType::TchSingleUser,
            SdbPayload::Pch(_) => SdbType::Pch,
            SdbPayload::UplinkAccess(_) => SdbType::UplinkAccess,
            SdbPayload::Reserved { sdb_type, .. } => sdb_type,
        }
    }

    pub fn interleaves(&self) -> Option<PcchInterleaves> {
        match self.payload {
            SdbPayload::Unassigned(s) => Some(s.interleaves),
            SdbPayload::Bcch(s) => Some(s.interleaves),
            SdbPayload::Ccch(s) => Some(s.interleaves),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sdb(bits: &str) -> Sdb {
        Sdb::from_descrambled(&bits.parse().unwrap())
    }

    #[test]
    fn bcch_fields_read_fn_and_sn() {
        let s = sdb("1000101010011001111001010110111000000");
        assert!(s.c);
        assert_eq!(
            s.payload,
            SdbPayload::Bcch(BcchSdb {
                interleaves: PcchInterleaves {
                    pcch_interleave: 6,
                    bcch_interleave: 4
                },
                frame_number: 60,
                bit21: true,
                slot_number: 11712,
            })
        );
    }

    #[test]
    fn multi_user_tch_reads_talker_supervision_and_ta() {
        let s = sdb("1100000010010001101000101011000110010");
        assert_eq!(
            s.payload,
            SdbPayload::TchMultiUser(TchMultiUserSdb {
                talker_id: 0x12_3456,
                supervision: 3,
                time_alignment: 2,
            })
        );
    }

    #[test]
    fn reserved_types_keep_the_raw_payload() {
        let s = sdb("0011111111111111111111111111111111111");
        assert_eq!(s.sdb_type(), SdbType::Reserved7);
        assert_eq!(
            s.payload,
            SdbPayload::Reserved {
                sdb_type: SdbType::Reserved7,
                payload: u32::MAX
            }
        );
        assert_eq!(s.interleaves(), None);
    }

    /// One block of each type.
    const EVERY_TYPE: [&str; 11] = [
        "1000001010011000100010101100100000000",
        "1000101010011001111001010110111000000",
        "1001001010011010010010101010000011111",
        "1001100000000001111001011000011011100",
        "1010001011101010001100001100100000001",
        "1010111111111111111111111111111111111",
        "1100000010010001101000101011000110010",
        "1100101011101010001100001100100000010",
        "0101000000100000001000000000000000000",
        "0101100000001000100011100000110001011",
        "1111111111111111111111111111111111111",
    ];

    #[test]
    fn every_type_round_trips_through_the_bits() {
        let mut types = Vec::new();
        for descrambled in EVERY_TYPE {
            let bits: SdbBits = descrambled.parse().unwrap();
            let sdb = Sdb::from_descrambled(&bits);
            assert_eq!(
                sdb.to_descrambled().unwrap(),
                bits,
                "{descrambled} {:?}",
                sdb.sdb_type()
            );
            types.push(sdb.sdb_type());
        }
        types.sort_unstable();
        assert_eq!(
            types,
            [
                SdbType::Unassigned,
                SdbType::Bcch,
                SdbType::Ccch,
                SdbType::Tcch,
                SdbType::Dcch,
                SdbType::Reserved5,
                SdbType::TchMultiUser,
                SdbType::TchSingleUser,
                SdbType::Pch,
                SdbType::UplinkAccess,
                SdbType::Test,
            ]
        );
    }

    #[test]
    fn an_interleave_without_a_code_cannot_be_encoded() {
        let sdb = Sdb {
            c: true,
            payload: SdbPayload::Bcch(BcchSdb {
                interleaves: PcchInterleaves {
                    pcch_interleave: 6,
                    bcch_interleave: 11,
                },
                frame_number: 0,
                bit21: true,
                slot_number: 0,
            }),
        };
        assert_eq!(
            sdb.to_descrambled(),
            Err(L2Error::InterleaveNotCoded { interleave: 11 })
        );
    }

    #[test]
    fn type_round_trips_through_the_nibble() {
        for (n, t) in SdbType::ALL.iter().enumerate() {
            assert_eq!(SdbType::from_nibble(n as u8), *t);
            assert_eq!(t.wire(), n as u8);
        }
    }
}
