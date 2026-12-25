use std::time::Duration;

use sdr_hal::TxRadioHealth;

#[derive(Default)]
pub(super) struct SendTiming {
    pub clock_query: Duration,
    pub write: Duration,
    pub sleep_overshoot: Duration,
    pub estimated_lead_ms: Option<f64>,
}

#[derive(Default)]
pub(super) struct TxDiagnostics {
    pub synthesis: Duration,
    pub clock_query: Duration,
    pub write: Duration,
    pub sleep_overshoot: Duration,
    pub minimum_lead_ms: Option<f64>,
    previous: TxRadioHealth,
}

impl TxDiagnostics {
    pub fn observe(&mut self, synthesis: Duration, timing: SendTiming) {
        self.synthesis = self.synthesis.max(synthesis);
        self.clock_query = self.clock_query.max(timing.clock_query);
        self.write = self.write.max(timing.write);
        self.sleep_overshoot = self.sleep_overshoot.max(timing.sleep_overshoot);
        if let Some(lead) = timing.estimated_lead_ms {
            self.minimum_lead_ms = Some(self.minimum_lead_ms.map_or(lead, |old| old.min(lead)));
        }
    }

    pub fn fault_delta(&mut self, health: TxRadioHealth) -> TxRadioHealth {
        fn delta(current: u64, previous: u64) -> u64 {
            current.checked_sub(previous).unwrap_or(current)
        }
        let result = TxRadioHealth {
            underflows: delta(health.underflows, self.previous.underflows),
            late_packets: delta(health.late_packets, self.previous.late_packets),
            dropped_packets: delta(health.dropped_packets, self.previous.dropped_packets),
            sequence_errors: delta(health.sequence_errors, self.previous.sequence_errors),
            ..Default::default()
        };
        self.previous = health;
        result
    }

    pub fn reset_timings(&mut self) {
        *self = Self {
            previous: self.previous,
            ..Default::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_cumulative_faults_do_not_repeat_and_counter_resets_are_counted() {
        let mut diagnostics = TxDiagnostics::default();
        let mut health = TxRadioHealth {
            underflows: 2,
            late_packets: 33,
            ..Default::default()
        };
        assert_eq!(diagnostics.fault_delta(health).late_packets, 33);
        let repeated = diagnostics.fault_delta(health);
        assert_eq!(repeated.underflows, 0);
        assert_eq!(repeated.late_packets, 0);
        diagnostics.reset_timings();
        health.sequence_errors = 1;
        let sequence = diagnostics.fault_delta(health);
        assert_eq!(sequence.sequence_errors, 1);
        assert_eq!(sequence.late_packets, 0);
        health.late_packets = 1;
        assert_eq!(diagnostics.fault_delta(health).late_packets, 1);
    }
}
