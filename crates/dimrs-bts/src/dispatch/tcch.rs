use dimrs_l2::MessageSegments;
use dimrs_l2::ccch::UNITS_PER_SLOT;
use dimrs_l2::segment_assembler::{MAX_SEGMENTS, PDU_OCTETS};

use crate::BtsError;
use crate::config::BtsConfig;
use crate::control::DEDICATED_INTERLEAVE;

pub(crate) struct TcchCycle {
    units: [[u8; PDU_OCTETS]; MAX_SEGMENTS],
    count: usize,
    next: [usize; DEDICATED_INTERLEAVE as usize],
}

impl TcchCycle {
    pub fn new(config: &BtsConfig) -> Result<Self, BtsError> {
        let message = config.tcch_system_information()?.encode()?;
        let segments = MessageSegments::new(&message, 0, 0)?;
        let mut cycle = Self {
            units: [[0; PDU_OCTETS]; MAX_SEGMENTS],
            count: segments.len(),
            next: [0; DEDICATED_INTERLEAVE as usize],
        };
        for (unit, segment) in cycle.units.iter_mut().zip(segments) {
            *unit = segment.to_pdu();
        }
        Ok(cycle)
    }

    pub fn next(&mut self, offset: u8) -> [[u8; PDU_OCTETS]; UNITS_PER_SLOT] {
        let index = &mut self.next[usize::from(offset)];
        std::array::from_fn(|_| {
            let unit = self.units[*index];
            *index = (*index + 1) % self.count;
            unit
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dimrs_l2::SegmentAssembler;
    use dimrs_l2::segment_assembler::Segment;

    use super::*;

    #[test]
    fn concurrent_channels_each_receive_every_system_information_segment() {
        let config = BtsConfig::parse(
            include_str!("../../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap();
        let expected = config.tcch_system_information().unwrap().encode().unwrap();
        let mut cycle = TcchCycle::new(&config).unwrap();
        let mut assemblers = [SegmentAssembler::new(), SegmentAssembler::new()];
        let mut recovered = [false; 2];
        for _ in 0..MAX_SEGMENTS {
            for (index, offset) in [2, 3].into_iter().enumerate() {
                for unit in cycle.next(offset) {
                    if let Some(message) = assemblers[index].push(&Segment::parse(&unit).unwrap()) {
                        assert_eq!(&message.octets()[..expected.len()], expected);
                        assert!(
                            message.octets()[expected.len()..]
                                .iter()
                                .all(|&octet| octet == 0)
                        );
                        recovered[index] = true;
                    }
                }
            }
        }
        assert!(recovered.into_iter().all(|complete| complete));
    }
}
