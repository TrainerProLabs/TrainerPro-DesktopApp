//! When to nag the rider about cadence: pure rule, no clocks or I/O.
//!
//! The runtime feeds one [`CadenceNagTick`] per engine tick while riding and
//! calls [`CadenceNagger::restart`] when an interval begins or riding resumes.
//! Nagging starts at a limit but ends only nearer the target, so hovering at
//! the limit neither restarts nor silences it.

use serde::Serialize;

use crate::consts::{
    CADENCE_NAG_MIN_PEDALLING_RPM, CADENCE_NAG_QUIET_END_MS, CADENCE_NAG_RECOVERY_INSIDE_LIMIT_RPM,
    CADENCE_NAG_RECOVERY_TOLERANCE, CADENCE_NAG_SETTLE_MS,
};

const PERCENT_SCALE: f64 = 100.0;

/// Which way the rider has drifted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CadenceNagDirection {
    TooSlow,
    TooFast,
}

/// How far from the target a limit sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CadenceMargin {
    Rpm(f64),
    PercentOfTarget(f64),
}

impl CadenceMargin {
    fn rpm(self, target_rpm: f64) -> f64 {
        match self {
            Self::Rpm(rpm) => rpm,
            Self::PercentOfTarget(percent) => target_rpm * percent / PERCENT_SCALE,
        }
    }
}

/// The rider's choices the rule depends on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CadenceNagRule {
    pub below_target: CadenceMargin,
    pub above_target: CadenceMargin,
    /// Time off target before the first nag.
    pub first_nag_delay_ms: u64,
    /// Time still off target between nags.
    pub repeat_interval_ms: u64,
    /// Nags before giving up until the rider recovers; `None` never gives up.
    pub max_nags: Option<u32>,
}

impl CadenceNagRule {
    /// The direction in which `cadence_rpm` is at or beyond a limit, if any.
    fn beyond_limit(&self, cadence_rpm: f64, target_rpm: f64) -> Option<CadenceNagDirection> {
        if cadence_rpm <= target_rpm - self.below_target.rpm(target_rpm) {
            Some(CadenceNagDirection::TooSlow)
        } else if cadence_rpm >= target_rpm + self.above_target.rpm(target_rpm) {
            Some(CadenceNagDirection::TooFast)
        } else {
            None
        }
    }

    /// Whether a rider who was off in `direction` is back: near enough to the
    /// target, or past it. Never harder than holding the target itself.
    fn recovered(&self, direction: CadenceNagDirection, cadence_rpm: f64, target_rpm: f64) -> bool {
        let (margin, shortfall_rpm) = match direction {
            CadenceNagDirection::TooSlow => (self.below_target, target_rpm - cadence_rpm),
            CadenceNagDirection::TooFast => (self.above_target, cadence_rpm - target_rpm),
        };
        let allowed_rpm = (target_rpm * CADENCE_NAG_RECOVERY_TOLERANCE)
            .min(margin.rpm(target_rpm) - CADENCE_NAG_RECOVERY_INSIDE_LIMIT_RPM)
            .max(0.0);
        shortfall_rpm <= allowed_rpm
    }
}

/// What one engine tick knows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CadenceNagTick {
    pub elapsed_ms: u64,
    pub cadence_rpm: Option<u16>,
    pub target_cadence_rpm: Option<u16>,
    pub interval_remaining_ms: u64,
}

/// Follows one rider through the rule.
#[derive(Debug, Default)]
pub struct CadenceNagger {
    /// Riding time since the interval began or riding resumed.
    settling_ms: u64,
    direction: Option<CadenceNagDirection>,
    /// Time counted towards the next nag.
    off_target_ms: u64,
    nag_count: u32,
}

impl CadenceNagger {
    /// A new interval or a resumed ride: forget the past and let the rider
    /// settle again.
    pub fn restart(&mut self) {
        *self = Self::default();
    }

    /// Advance by one tick of riding; returns a direction when a nag is due.
    /// `rule` is `None` while the nagger is off.
    pub fn step(
        &mut self,
        rule: Option<&CadenceNagRule>,
        tick: CadenceNagTick,
    ) -> Option<CadenceNagDirection> {
        let settled = self.settling_ms >= CADENCE_NAG_SETTLE_MS;
        self.settling_ms = self.settling_ms.saturating_add(tick.elapsed_ms);

        let cadence_rpm = tick
            .cadence_rpm
            .filter(|cadence_rpm| *cadence_rpm >= CADENCE_NAG_MIN_PEDALLING_RPM);
        let (Some(rule), Some(cadence_rpm), Some(target_rpm), true) =
            (rule, cadence_rpm, tick.target_cadence_rpm, settled)
        else {
            self.follow(None);
            return None;
        };
        if tick.interval_remaining_ms <= CADENCE_NAG_QUIET_END_MS {
            return None;
        }

        let (cadence_rpm, target_rpm) = (f64::from(cadence_rpm), f64::from(target_rpm));
        let beyond_limit = rule.beyond_limit(cadence_rpm, target_rpm);
        if beyond_limit.is_some() {
            if beyond_limit != self.direction {
                self.follow(beyond_limit);
            }
        } else if self
            .direction
            .is_some_and(|direction| rule.recovered(direction, cadence_rpm, target_rpm))
        {
            self.follow(None);
        }
        let direction = self.direction?;
        // Until the first nag a dip must reach the limit to count; after it,
        // only recovery ends the nagging.
        if beyond_limit.is_none() && self.nag_count == 0 {
            return None;
        }

        self.off_target_ms = self.off_target_ms.saturating_add(tick.elapsed_ms);
        if rule.max_nags.is_some_and(|max| self.nag_count >= max) {
            return None;
        }
        let due_ms = if self.nag_count == 0 {
            rule.first_nag_delay_ms
        } else {
            rule.repeat_interval_ms
        };
        if self.off_target_ms < due_ms {
            return None;
        }
        self.off_target_ms = 0;
        self.nag_count = self.nag_count.saturating_add(1);
        Some(direction)
    }

    /// Track a new direction, or none, from a clean count.
    fn follow(&mut self, direction: Option<CadenceNagDirection>) {
        self.direction = direction;
        self.off_target_ms = 0;
        self.nag_count = 0;
    }
}
