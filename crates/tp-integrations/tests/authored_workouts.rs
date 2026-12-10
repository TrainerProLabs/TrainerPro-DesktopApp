use tp_integrations::garmin::workouts::*;
#[test]
fn cycling_authoring_preserves_relative_ranges_repeats_and_cadence() {
    let w = CyclingWorkout {
        name: "Threshold".into(),
        description: "Synthetic".into(),
        steps: vec![CyclingStep::Repeat {
            count: 2,
            steps: vec![CyclingStep::Timed {
                seconds: 60,
                power: Some(CyclingPower::PercentFtp {
                    low: 90.0,
                    high: 100.0,
                }),
                cadence: Some((85, 95)),
                notes: Some("Smooth circles".into()),
            }],
        }],
    };
    let mut body = w.payload().unwrap();
    assert_eq!(body["sportType"]["sportTypeId"], 2);
    let step = &body["workoutSegments"][0]["workoutSteps"][0]["workoutSteps"][0];
    assert_eq!(step["targetValueOne"], 90.0);
    assert_eq!(step["targetValueUnit"]["unitId"], 253);
    assert_eq!(step["secondaryTargetValueTwo"], 95);
    assert_eq!(step["description"], "Smooth circles");
    assert_eq!(body["estimatedDurationInSecs"], 120);
    assert!(w.matches(&body).unwrap());
    body["workoutSegments"][0]["workoutSteps"][0]["workoutSteps"][0]["description"] =
        serde_json::json!("Smooth circles, edited");
    assert!(!w.matches(&body).unwrap());
    body["workoutSegments"][0]["workoutSteps"][0]["workoutSteps"][0]["description"] =
        serde_json::json!("Smooth circles");
    assert!(w.matches(&body).unwrap());
    body["workoutSegments"][0]["workoutSteps"][0]["workoutSteps"][0]["targetValueUnit"]["factor"] =
        serde_json::json!(0.1);
    assert!(!w.matches(&body).unwrap());
    body["workoutSegments"][0]["workoutSteps"][0]["workoutSteps"][0]["targetValueUnit"] =
        serde_json::Value::Null;
    assert!(!w.matches(&body).unwrap());
    let invalid = CyclingWorkout {
        steps: vec![CyclingStep::Timed {
            seconds: 60,
            power: Some(CyclingPower::PercentFtp {
                low: f64::NAN,
                high: 100.0,
            }),
            cadence: None,
            notes: None,
        }],
        ..w
    };
    assert!(invalid.payload().is_err());
}

#[test]
fn cycling_steps_without_notes_accept_absent_or_empty_remote_descriptions() {
    let w = CyclingWorkout {
        name: "Endurance".into(),
        description: "Synthetic".into(),
        steps: vec![CyclingStep::Timed {
            seconds: 600,
            power: None,
            cadence: None,
            notes: None,
        }],
    };
    let mut body = w.payload().unwrap();
    assert!(body["workoutSegments"][0]["workoutSteps"][0]
        .get("description")
        .is_none());
    body["workoutSegments"][0]["workoutSteps"][0]["description"] = serde_json::json!("");
    assert!(w.matches(&body).unwrap());
    body["workoutSegments"][0]["workoutSteps"][0]["description"] =
        serde_json::json!("added remotely");
    assert!(!w.matches(&body).unwrap());
    let stored: CyclingWorkout = serde_json::from_str(
        r#"{"name":"legacy","description":"","steps":[{"type":"timed","seconds":60,"power":null,"cadence":null}]}"#,
    )
    .unwrap();
    assert!(matches!(
        stored.steps[0],
        CyclingStep::Timed { notes: None, .. }
    ));
}

fn strength() -> StrengthWorkout {
    StrengthWorkout {
        name: "HYROX class".into(),
        description: "Race simulation.\n\nHarness delivery synthetic".into(),
        notes: "1 km run, then SkiErg 1000 m.".into(),
        estimated_seconds: 3600,
    }
}
/// Synthetic readback shaped like Garmin Connect's response for a one-step strength
/// workout: generated IDs, a zero estimate and a leftover end-condition value.
fn strength_readback() -> serde_json::Value {
    serde_json::json!({
        "workoutId": 1, "ownerId": 2, "workoutName": "HYROX class",
        "description": "Race simulation.\n\nHarness delivery synthetic",
        "sportType": {"sportTypeId": 5, "sportTypeKey": "strength_training", "displayOrder": 3},
        "estimatedDurationInSecs": 0,
        "workoutSegments": [{
            "segmentOrder": 1,
            "sportType": {"sportTypeId": 5, "sportTypeKey": "strength_training", "displayOrder": 3},
            "workoutSteps": [{
                "type": "ExecutableStepDTO", "stepId": 3, "stepOrder": 1,
                "stepType": {"stepTypeId": 3, "stepTypeKey": "interval", "displayOrder": 3},
                "description": "1 km run, then SkiErg 1000 m.",
                "endCondition": {"conditionTypeId": 1, "conditionTypeKey": "lap.button", "displayOrder": 1, "displayable": true},
                "endConditionValue": 10,
                "targetType": {"workoutTargetTypeId": 1, "workoutTargetTypeKey": "no.target", "displayOrder": 1},
                "secondaryTargetType": null, "zoneNumber": null,
                "category": "CARDIO", "exerciseName": ""
            }]
        }]
    })
}

#[test]
fn strength_authoring_is_one_lap_button_step_with_notes() {
    let workout = AuthoredWorkout::Strength(strength());
    let body = workout.payload().unwrap();
    assert_eq!(body["sportType"]["sportTypeId"], 5);
    assert_eq!(body["sportType"]["sportTypeKey"], "strength_training");
    assert_eq!(body["estimatedDurationInSecs"], 3600);
    let steps = body["workoutSegments"][0]["workoutSteps"]
        .as_array()
        .unwrap();
    assert_eq!(steps.len(), 1);
    let step = &steps[0];
    assert_eq!(step["stepType"]["stepTypeKey"], "interval");
    assert_eq!(step["endCondition"]["conditionTypeId"], 1);
    assert_eq!(step["endCondition"]["conditionTypeKey"], "lap.button");
    assert!(step.get("endConditionValue").is_none());
    assert_eq!(step["targetType"]["workoutTargetTypeKey"], "no.target");
    assert_eq!(step["category"], "CARDIO");
    assert_eq!(step["exerciseName"], "");
    assert_eq!(step["description"], "1 km run, then SkiErg 1000 m.");
    assert_eq!(workout.name(), "HYROX class");
    assert!(workout.matches(&body).unwrap());
    assert!(workout.matches(&strength_readback()).unwrap());
}

#[test]
fn strength_readback_rejects_changed_structure_notes_or_identity() {
    let workout = strength();
    let step = "/workoutSegments/0/workoutSteps/0";
    for (pointer, value) in [
        ("/workoutName", serde_json::json!("Other")),
        ("/description", serde_json::json!("Edited")),
        ("/sportType/sportTypeId", serde_json::json!(1)),
        (
            "/workoutSegments/0/sportType/sportTypeId",
            serde_json::json!(1),
        ),
        (
            &format!("{step}/description") as &str,
            serde_json::json!("Edited notes"),
        ),
        (
            &format!("{step}/endCondition/conditionTypeId"),
            serde_json::json!(2),
        ),
        (&format!("{step}/stepType/stepTypeId"), serde_json::json!(1)),
        (&format!("{step}/category"), serde_json::json!("SQUAT")),
        (
            &format!("{step}/exerciseName"),
            serde_json::json!("BACK_SQUAT"),
        ),
        (
            &format!("{step}/targetType/workoutTargetTypeId"),
            serde_json::json!(4),
        ),
        (
            &format!("{step}/secondaryTargetType"),
            serde_json::json!({"workoutTargetTypeId": 4}),
        ),
        (&format!("{step}/type"), serde_json::json!("RepeatGroupDTO")),
        (&format!("{step}/stepOrder"), serde_json::json!(2)),
        (&format!("{step}/zoneNumber"), serde_json::json!(3)),
        ("/workoutSegments/0/segmentOrder", serde_json::json!(2)),
    ] {
        let mut actual = strength_readback();
        *actual.pointer_mut(pointer).unwrap() = value;
        assert!(!workout.matches(&actual).unwrap(), "{pointer}");
    }
    let mut two_steps = strength_readback();
    let copy = two_steps["workoutSegments"][0]["workoutSteps"][0].clone();
    two_steps["workoutSegments"][0]["workoutSteps"]
        .as_array_mut()
        .unwrap()
        .push(copy);
    assert!(!workout.matches(&two_steps).unwrap());
    let mut two_segments = strength_readback();
    let segment = two_segments["workoutSegments"][0].clone();
    two_segments["workoutSegments"]
        .as_array_mut()
        .unwrap()
        .push(segment);
    assert!(!workout.matches(&two_segments).unwrap());
}

#[test]
fn strength_limits_reject_instead_of_truncating() {
    let notes_at_limit = "n".repeat(512);
    let mut ok = strength();
    ok.notes = notes_at_limit;
    ok.name = "n".repeat(255);
    assert!(ok.payload().is_ok());
    ok.name = "é".repeat(127);
    ok.description = "d".repeat(4096);
    assert!(ok.payload().is_ok());
    for change in [
        |w: &mut StrengthWorkout| w.name = " ".into(),
        |w: &mut StrengthWorkout| w.name = "n".repeat(256),
        |w: &mut StrengthWorkout| w.description = "d".repeat(4097),
        |w: &mut StrengthWorkout| w.notes = " \n".into(),
        |w: &mut StrengthWorkout| w.notes = "n".repeat(513),
        |w: &mut StrengthWorkout| w.estimated_seconds = 0,
    ] {
        let mut workout = strength();
        change(&mut workout);
        assert!(workout.payload().is_err());
        assert!(workout.matches(&strength_readback()).is_err());
    }
}

#[test]
fn strength_workouts_serialize_under_the_shared_sport_tag() {
    let workout = AuthoredWorkout::Strength(strength());
    let value = serde_json::to_value(&workout).unwrap();
    assert_eq!(value["sport"], "strength");
    assert_eq!(value["workout"]["estimated_seconds"], 3600);
    assert_eq!(
        serde_json::from_value::<AuthoredWorkout>(value).unwrap(),
        workout
    );
}
