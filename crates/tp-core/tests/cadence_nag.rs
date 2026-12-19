//! When the rider is nagged about cadence, driven as the player runtime does:
//! one step per engine tick of riding.

use tp_core::cadence_nag::CadenceNagDirection::{self, TooFast, TooSlow};
use tp_core::cadence_nag::{CadenceMargin, CadenceNagRule, CadenceNagTick, CadenceNagger};
use tp_core::consts::ENGINE_TICK_MS;

const TARGET_RPM: u16 = 90;
/// With the default 7 rpm margins: nags at 83 and 97, recovers at 86 and 94.
const LOW_LIMIT_RPM: u16 = 83;
const HIGH_LIMIT_RPM: u16 = 97;
const LONG_INTERVAL_MS: u64 = 600_000;
const SETTLE_S: f64 = 5.0;

fn rule() -> CadenceNagRule {
    CadenceNagRule {
        below_target: CadenceMargin::Rpm(7.0),
        above_target: CadenceMargin::Rpm(7.0),
        first_nag_delay_ms: 3_000,
        repeat_interval_ms: 8_000,
        max_nags: Some(3),
    }
}

/// A ride through one long interval, noting when each nag came.
struct Ride {
    nagger: CadenceNagger,
    rule: Option<CadenceNagRule>,
    target_rpm: Option<u16>,
    interval_remaining_ms: u64,
    ridden_ms: u64,
    nags: Vec<(f64, CadenceNagDirection)>,
}

impl Ride {
    fn new(rule: CadenceNagRule) -> Self {
        Self {
            nagger: CadenceNagger::default(),
            rule: Some(rule),
            target_rpm: Some(TARGET_RPM),
            interval_remaining_ms: LONG_INTERVAL_MS,
            ridden_ms: 0,
            nags: Vec::new(),
        }
    }

    /// Already past the settling time, on target.
    fn settled(rule: CadenceNagRule) -> Self {
        let mut ride = Self::new(rule);
        ride.hold(TARGET_RPM, SETTLE_S);
        ride.ridden_ms = 0;
        ride
    }

    fn hold(&mut self, cadence_rpm: impl Into<Option<u16>>, seconds: f64) -> &mut Self {
        let cadence_rpm = cadence_rpm.into();
        for _ in 0..(seconds * 1_000.0) as u64 / ENGINE_TICK_MS {
            self.ridden_ms += ENGINE_TICK_MS;
            self.interval_remaining_ms = self.interval_remaining_ms.saturating_sub(ENGINE_TICK_MS);
            let nag = self.nagger.step(
                self.rule.as_ref(),
                CadenceNagTick {
                    elapsed_ms: ENGINE_TICK_MS,
                    cadence_rpm,
                    target_cadence_rpm: self.target_rpm,
                    interval_remaining_ms: self.interval_remaining_ms,
                },
            );
            if let Some(direction) = nag {
                self.nags.push((self.ridden_ms as f64 / 1_000.0, direction));
            }
        }
        self
    }
}

#[test]
fn both_limits_nag_after_the_delay_and_repeat_up_to_the_maximum() {
    for (cadence_rpm, direction) in [(LOW_LIMIT_RPM, TooSlow), (HIGH_LIMIT_RPM, TooFast)] {
        let mut ride = Ride::settled(rule());
        ride.hold(cadence_rpm, 60.0);
        assert_eq!(
            ride.nags,
            [(3.0, direction), (11.0, direction), (19.0, direction)]
        );
    }
}

#[test]
fn just_inside_either_limit_never_nags() {
    let mut ride = Ride::settled(rule());
    ride.hold(LOW_LIMIT_RPM + 1, 60.0)
        .hold(HIGH_LIMIT_RPM - 1, 60.0);
    assert_eq!(ride.nags, []);
}

#[test]
fn no_maximum_keeps_nagging() {
    let mut ride = Ride::settled(CadenceNagRule {
        max_nags: None,
        ..rule()
    });
    ride.hold(LOW_LIMIT_RPM, 3.0 + 8.0 * 9.0);
    assert_eq!(ride.nags.len(), 10);
}

#[test]
fn each_side_has_its_own_limit_in_rpm_or_percent_of_target() {
    let percent = CadenceNagRule {
        below_target: CadenceMargin::PercentOfTarget(10.0),
        above_target: CadenceMargin::PercentOfTarget(20.0),
        ..rule()
    };
    for (cadence_rpm, expected) in [
        (82, None),
        (81, Some(TooSlow)),
        (107, None),
        (108, Some(TooFast)),
    ] {
        let mut ride = Ride::settled(percent);
        ride.hold(cadence_rpm, 4.0);
        let nagged = ride.nags.first().map(|(_, direction)| *direction);
        assert_eq!(nagged, expected, "at {cadence_rpm} rpm");
    }
}

#[test]
fn a_short_dip_is_forgiven_once_the_rider_recovers() {
    let mut ride = Ride::settled(rule());
    for _ in 0..5 {
        ride.hold(LOW_LIMIT_RPM, 2.75).hold(86, 0.25);
    }
    assert_eq!(ride.nags, []);
}

#[test]
fn hovering_at_the_limit_holds_the_count_before_the_first_nag() {
    let mut ride = Ride::settled(rule());
    ride.hold(LOW_LIMIT_RPM, 2.0)
        .hold(LOW_LIMIT_RPM + 1, 10.0)
        .hold(LOW_LIMIT_RPM, 1.0);
    assert_eq!(ride.nags, [(13.0, TooSlow)]);
}

#[test]
fn nagging_continues_until_recovery_not_just_inside_the_limit() {
    let mut ride = Ride::settled(rule());
    ride.hold(LOW_LIMIT_RPM, 3.0).hold(85, 8.0);
    assert_eq!(ride.nags, [(3.0, TooSlow), (11.0, TooSlow)]);

    // 86 is within 5 % of 90: over, and the next dip starts from scratch.
    ride.hold(86, 0.25).hold(85, 30.0);
    assert_eq!(ride.nags.len(), 2);
    ride.hold(LOW_LIMIT_RPM, 3.0);
    assert_eq!(ride.nags.len(), 3);
}

#[test]
fn recovering_past_the_target_ends_the_nagging_too() {
    // 96 is more than 5 % above target but under the high limit: the rider is
    // no longer too slow, and not yet too fast.
    let mut ride = Ride::settled(rule());
    ride.hold(LOW_LIMIT_RPM, 3.0).hold(96, 30.0);
    assert_eq!(ride.nags, [(3.0, TooSlow)]);
}

#[test]
fn recovery_stays_two_rpm_inside_a_tight_limit() {
    // A 3 rpm margin nags at 87, where 5 % of target would already be "back".
    let tight = CadenceNagRule {
        below_target: CadenceMargin::Rpm(3.0),
        ..rule()
    };
    let mut ride = Ride::settled(tight);
    ride.hold(87, 3.0).hold(88, 8.0);
    assert_eq!(ride.nags, [(3.0, TooSlow), (11.0, TooSlow)]);
    ride.hold(89, 0.25).hold(88, 30.0);
    assert_eq!(ride.nags.len(), 2);
}

#[test]
fn holding_the_target_always_counts_as_recovered() {
    // 3 % of 40 rpm is a 1.2 rpm margin, less than the 2 rpm recovery gap.
    let mut ride = Ride::settled(CadenceNagRule {
        below_target: CadenceMargin::PercentOfTarget(3.0),
        ..rule()
    });
    ride.target_rpm = Some(40);
    ride.hold(38, 3.0).hold(40, 0.25).hold(39, 30.0);
    assert_eq!(ride.nags, [(3.0, TooSlow)]);
}

#[test]
fn crossing_from_too_slow_to_too_fast_starts_over() {
    let mut ride = Ride::settled(rule());
    ride.hold(LOW_LIMIT_RPM, 3.0).hold(HIGH_LIMIT_RPM, 11.0);
    assert_eq!(ride.nags, [(3.0, TooSlow), (6.0, TooFast), (14.0, TooFast)]);

    // Time spent too slow does not count towards a first too-fast nag.
    let mut ride = Ride::settled(rule());
    ride.hold(LOW_LIMIT_RPM, 2.75).hold(HIGH_LIMIT_RPM, 3.0);
    assert_eq!(ride.nags, [(5.75, TooFast)]);
}

#[test]
fn the_start_of_an_interval_and_a_resume_are_quiet() {
    let mut ride = Ride::new(rule());
    ride.hold(LOW_LIMIT_RPM, 10.0);
    assert_eq!(ride.nags, [(SETTLE_S + 3.0, TooSlow)]);

    ride.nagger.restart();
    ride.hold(LOW_LIMIT_RPM, 8.0);
    assert_eq!(ride.nags[1..], [(10.0 + SETTLE_S + 3.0, TooSlow)]);
}

#[test]
fn the_last_seconds_of_an_interval_are_quiet() {
    // The third second off target would land with exactly 7 s remaining.
    let mut ride = Ride::settled(rule());
    ride.interval_remaining_ms = 10_000;
    ride.hold(LOW_LIMIT_RPM, 10.0);
    assert_eq!(ride.nags, []);

    let mut ride = Ride::settled(rule());
    ride.interval_remaining_ms = 10_000 + ENGINE_TICK_MS;
    ride.hold(LOW_LIMIT_RPM, 10.0);
    assert_eq!(ride.nags, [(3.0, TooSlow)]);
}

#[test]
fn nothing_to_judge_means_no_nag_and_a_fresh_count() {
    type Interruption = fn(&mut Ride);
    let cases: [(&str, Interruption); 4] = [
        ("nagger off", |ride| {
            ride.rule = None;
            ride.hold(LOW_LIMIT_RPM, 20.0);
        }),
        ("no cadence target", |ride| {
            ride.target_rpm = None;
            ride.hold(LOW_LIMIT_RPM, 20.0);
        }),
        ("no cadence reading", |ride| {
            ride.hold(None, 20.0);
        }),
        ("not pedalling", |ride| {
            ride.hold(29, 20.0);
        }),
    ];
    for (case, interrupt) in cases {
        let mut ride = Ride::settled(rule());
        ride.hold(LOW_LIMIT_RPM, 2.75);
        interrupt(&mut ride);
        ride.rule = Some(rule());
        ride.target_rpm = Some(TARGET_RPM);
        ride.hold(LOW_LIMIT_RPM, 2.75);
        assert_eq!(ride.nags, [], "{case}: the count must start over");
        ride.hold(LOW_LIMIT_RPM, 0.25);
        assert_eq!(ride.nags.len(), 1, "{case}: and nag again when due");
    }
}

#[test]
fn the_slowest_real_pedalling_still_nags() {
    let mut ride = Ride::settled(rule());
    ride.hold(30, 3.0);
    assert_eq!(ride.nags, [(3.0, TooSlow)]);
}
