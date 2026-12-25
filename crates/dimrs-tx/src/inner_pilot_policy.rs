//! Which form a transmitted slot puts at positions 49 and 57 of sub-carriers 1 and 2.
//!
//! STD-32 Table 3.3-3B makes those four cells downlink pilots. US iDEN instead sends QPSK copies,
//! at the 16QAM corner amplitude, of the slot's steal code at 49 and of the cell's color code at
//! 57 in some slot types.
//!
//! [`InnerPilotPolicy::default`] sends code copies in the unassigned and traffic slot types and
//! STD-32 pilots everywhere else. Some networks send STD-32 pilots in the unassigned slots too.
//! [`InnerPilotPolicy::all_std32`] puts STD-32 pilots in every slot, and
//! [`InnerPilotPolicy::all_code_copies`] puts copies in every slot.

use dimrs_coding::ColorCode;
use dimrs_coding::maps::StealCode;
use dimrs_l2::SdbType;
use dimrs_phy::InnerPilots;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InnerPilotForm {
    /// STD-32 downlink pilots (Table 3.3-3B).
    Std32,
    /// QPSK copies of the slot's steal code at 49 and of the cell's color code at 57.
    CodeCopies,
}

const SDB_TYPES: usize = SdbType::ALL.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InnerPilotPolicy {
    by_sdb_type: [InnerPilotForm; SDB_TYPES],
}

impl InnerPilotPolicy {
    pub const fn uniform(form: InnerPilotForm) -> Self {
        Self {
            by_sdb_type: [form; SDB_TYPES],
        }
    }

    /// STD-32 pilots on every slot type, as some networks transmit.
    pub const fn all_std32() -> Self {
        Self::uniform(InnerPilotForm::Std32)
    }

    pub const fn all_code_copies() -> Self {
        Self::uniform(InnerPilotForm::CodeCopies)
    }

    pub const fn with_form(mut self, sdb_type: SdbType, form: InnerPilotForm) -> Self {
        self.by_sdb_type[sdb_type.wire() as usize] = form;
        self
    }

    pub const fn form(&self, sdb_type: SdbType) -> InnerPilotForm {
        self.by_sdb_type[sdb_type.wire() as usize]
    }

    pub const fn inner_pilots(
        &self,
        sdb_type: SdbType,
        steal_code: StealCode,
        color_code: ColorCode,
    ) -> InnerPilots {
        match self.form(sdb_type) {
            InnerPilotForm::Std32 => InnerPilots::Std32,
            InnerPilotForm::CodeCopies => InnerPilots::CodeCopies {
                steal_code,
                color_code,
            },
        }
    }
}

impl Default for InnerPilotPolicy {
    fn default() -> Self {
        Self::all_std32()
            .with_form(SdbType::Unassigned, InnerPilotForm::CodeCopies)
            .with_form(SdbType::TchMultiUser, InnerPilotForm::CodeCopies)
            .with_form(SdbType::TchSingleUser, InnerPilotForm::CodeCopies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_policy_puts_code_copies_in_unassigned_and_traffic_slots_only() {
        let policy = InnerPilotPolicy::default();
        for sdb_type in SdbType::ALL {
            let want = match sdb_type {
                SdbType::Unassigned | SdbType::TchMultiUser | SdbType::TchSingleUser => {
                    InnerPilotForm::CodeCopies
                }
                _ => InnerPilotForm::Std32,
            };
            assert_eq!(policy.form(sdb_type), want, "SDB {sdb_type:?}");
        }
    }

    #[test]
    fn the_default_policy_names_the_codes_of_a_traffic_slot_and_std32_of_a_control_slot() {
        let policy = InnerPilotPolicy::default();
        let cc = ColorCode::new(12).unwrap();
        assert_eq!(
            policy.inner_pilots(SdbType::TchSingleUser, StealCode::StolenLast, cc),
            InnerPilots::CodeCopies {
                steal_code: StealCode::StolenLast,
                color_code: cc,
            }
        );
        assert_eq!(
            policy.inner_pilots(SdbType::Bcch, StealCode::NoSteal, cc),
            InnerPilots::Std32
        );
    }

    #[test]
    fn the_uniform_policies_override_every_slot_type() {
        for sdb_type in SdbType::ALL {
            assert_eq!(
                InnerPilotPolicy::all_std32().form(sdb_type),
                InnerPilotForm::Std32
            );
            assert_eq!(
                InnerPilotPolicy::all_code_copies().form(sdb_type),
                InnerPilotForm::CodeCopies
            );
        }
    }

    #[test]
    fn with_form_changes_one_slot_type_and_leaves_the_rest() {
        let policy =
            InnerPilotPolicy::default().with_form(SdbType::Unassigned, InnerPilotForm::Std32);
        assert_eq!(policy.form(SdbType::Unassigned), InnerPilotForm::Std32);
        assert_eq!(
            policy.form(SdbType::TchSingleUser),
            InnerPilotForm::CodeCopies
        );
        assert_eq!(policy.form(SdbType::Pch), InnerPilotForm::Std32);
    }
}
