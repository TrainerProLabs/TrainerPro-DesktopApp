//! Repeat structure survives flattening: compiled WorkoutSpec repeats and
//! ZWO `IntervalsT` blocks are recorded on the executable workout, and a
//! parsed block becomes a WorkoutSpec `repeat` again on import.

use tp_core::build::{from_workout_spec, to_zwo};
use tp_core::model::{ExecutableWorkout, RepeatBlock, SegmentRepeat, WorkoutSegment};
use tp_core::parse::parse_zwo;
use tp_core::workout_spec::{
    CyclingPowerTarget, CyclingStep, WorkoutFormat, WorkoutPrescription, WorkoutSpec,
    WORKOUT_SPEC_VERSION,
};

fn definition(steps: Vec<CyclingStep>) -> WorkoutSpec {
    WorkoutSpec {
        format: WorkoutFormat::WorkoutSpec,
        version: WORKOUT_SPEC_VERSION,
        title: "Repeats".into(),
        description: String::new(),
        training_focus: None,
        prescription: WorkoutPrescription::Cycling { steps },
    }
}

fn steady(duration_seconds: u32, percent: f64) -> CyclingStep {
    CyclingStep::Steady {
        duration_seconds,
        power: CyclingPowerTarget::PercentFtp { percent },
        cadence: None,
        cues: vec![],
    }
}

fn cycling_steps(definition: &WorkoutSpec) -> &[CyclingStep] {
    match &definition.prescription {
        WorkoutPrescription::Cycling { steps } => steps,
        other => panic!("expected cycling, got {other:?}"),
    }
}

fn import_zwo(xml: &str) -> (ExecutableWorkout, WorkoutSpec) {
    let parsed = parse_zwo(xml).expect("valid ZWO").workout;
    let definition = WorkoutSpec::from_executable(parsed.clone()).expect("normalizes");
    (parsed, definition)
}

#[test]
fn compile_records_each_repeat_with_nested_blocks_per_parent_rep() {
    let workout = definition(vec![
        steady(300, 50.0),
        CyclingStep::Repeat {
            count: 3,
            steps: vec![
                steady(120, 60.0),
                CyclingStep::Repeat {
                    count: 2,
                    steps: vec![steady(30, 120.0), steady(30, 50.0)],
                },
            ],
        },
        steady(300, 50.0),
    ])
    .compile()
    .unwrap();

    assert_eq!(workout.segments.len(), 1 + 3 * 5 + 1);
    assert_eq!(
        workout.repeat_blocks,
        vec![
            RepeatBlock {
                first_segment_index: 1,
                segments_per_rep: 5,
                rep_count: 3
            },
            RepeatBlock {
                first_segment_index: 2,
                segments_per_rep: 2,
                rep_count: 2
            },
            RepeatBlock {
                first_segment_index: 7,
                segments_per_rep: 2,
                rep_count: 2
            },
            RepeatBlock {
                first_segment_index: 12,
                segments_per_rep: 2,
                rep_count: 2
            },
        ]
    );
    assert!(workout.repeat_blocks_are_valid());

    assert_eq!(workout.segment_repeat(0), None);
    assert_eq!(
        workout.segment_repeat(6),
        Some(SegmentRepeat {
            block_index: 0,
            rep_number: 2,
            rep_count: 3
        })
    );
    // Inside the nested repeat, the innermost block wins.
    assert_eq!(
        workout.segment_repeat(4),
        Some(SegmentRepeat {
            block_index: 1,
            rep_number: 2,
            rep_count: 2
        })
    );
    assert_eq!(
        workout.segment_repeat(12),
        Some(SegmentRepeat {
            block_index: 3,
            rep_number: 1,
            rep_count: 2
        })
    );
    assert_eq!(workout.segment_repeat(16), None);
}

#[test]
fn intervals_t_imports_as_a_repeat_and_compiles_back_to_the_same_blocks() {
    let xml = include_str!("../../../samples/sweetspot_3x10.zwo");
    let (parsed, definition) = import_zwo(xml);

    assert_eq!(
        parsed.repeat_blocks,
        vec![RepeatBlock {
            first_segment_index: 1,
            segments_per_rep: 2,
            rep_count: 3
        }]
    );
    let steps = cycling_steps(&definition);
    assert_eq!(steps.len(), 3, "warm-up, repeat, cool-down: {steps:?}");
    let CyclingStep::Repeat { count, steps: rep } = &steps[1] else {
        panic!("expected a repeat, got {:?}", steps[1]);
    };
    assert_eq!((*count, rep.len()), (3, 2));

    let compiled = definition.compile().unwrap();
    assert_eq!(compiled.segments, parsed.segments);
    assert_eq!(compiled.repeat_blocks, parsed.repeat_blocks);
    assert_eq!(compiled.text_events, parsed.text_events);
}

#[test]
fn imported_repeat_exports_as_intervals_t_again() {
    let xml = r#"<workout_file><name>Over-unders</name><workout>
        <SteadyState Duration="300" Power="0.5"/>
        <IntervalsT Repeat="4" OnDuration="60" OffDuration="120" OnPower="1.1" OffPower="0.55" Cadence="95" CadenceResting="85"/>
    </workout></workout_file>"#;
    let (parsed, definition) = import_zwo(xml);

    let emitted = to_zwo(&from_workout_spec(&definition).unwrap()).unwrap();
    assert!(
        emitted.xml.contains("<IntervalsT Repeat=\"4\""),
        "{}",
        emitted.xml
    );
    let reparsed = parse_zwo(&emitted.xml).unwrap().workout;
    assert_eq!(reparsed.segments, parsed.segments);
    assert_eq!(reparsed.repeat_blocks, parsed.repeat_blocks);
}

#[test]
fn intervals_t_whose_reps_differ_in_cues_stays_flat() {
    // The cue lands in the first rep only, which a WorkoutSpec repeat
    // cannot express, so the block is kept as plain steps.
    let xml = r#"<workout_file><name>Intervals</name><workout>
        <IntervalsT Repeat="3" OnDuration="30" OffDuration="60" OnPower="1.2" OffPower="0.5">
            <textevent timeoffset="5" message="Go!"/>
        </IntervalsT>
    </workout></workout_file>"#;
    let (parsed, definition) = import_zwo(xml);

    let steps = cycling_steps(&definition);
    assert_eq!(steps.len(), 6);
    assert!(steps
        .iter()
        .all(|step| !matches!(step, CyclingStep::Repeat { .. })));
    let compiled = definition.compile().unwrap();
    assert_eq!(compiled.segments, parsed.segments);
    assert!(compiled.repeat_blocks.is_empty());
}

#[test]
fn single_rep_intervals_t_stays_flat() {
    let xml = r#"<workout_file><name>Intervals</name><workout>
        <IntervalsT Repeat="1" OnDuration="90" OffDuration="120" OnPower="0.9" OffPower="0.55"/>
    </workout></workout_file>"#;
    let (_, definition) = import_zwo(xml);
    assert_eq!(cycling_steps(&definition).len(), 2);
}

#[test]
fn blocks_outside_the_segments_are_rejected() {
    let workout = ExecutableWorkout {
        name: "Broken".into(),
        description: String::new(),
        segments: vec![WorkoutSegment::FreeRide {
            duration_s: 60,
            cadence_rpm: None,
        }],
        text_events: vec![],
        repeat_blocks: vec![RepeatBlock {
            first_segment_index: 0,
            segments_per_rep: 1,
            rep_count: 2,
        }],
    };
    assert!(!workout.repeat_blocks_are_valid());
    assert!(WorkoutSpec::from_executable(workout).is_err());
}
