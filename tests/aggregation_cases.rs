mod common;
use common::{fixture, run};
use verdict_log::{Cause, Json, Outcome, Status, aggregate};

#[test]
fn twelve_aggregation_cases() {
    let text = fixture("aggregation-cases.json");
    let root = Json::parse(&text).unwrap();
    let cases = root.get("cases").unwrap().as_array().unwrap();
    assert_eq!(cases.len(), 12, "fixture must contain exactly 12 cases");
    let mut names = Vec::new();
    for case in cases {
        let id = case.get("id").unwrap().as_str().unwrap();
        names.push(id.to_string());
        let checks = case.get("checks").unwrap().as_array().unwrap();
        let mut runs = Vec::new();
        for c in checks {
            let status = Status::from_str(c.get("status").unwrap().as_str().unwrap()).unwrap();
            let cause = c
                .get("cause")
                .map(|v| Cause::from_str(v.as_str().unwrap()).unwrap());
            runs.push(run(status, cause));
        }
        let agg = aggregate(&runs).unwrap();
        let expected_outcome =
            Outcome::from_str(case.get("expected_outcome").unwrap().as_str().unwrap()).unwrap();
        let expected_empty = case.get("expected_empty").unwrap().as_bool().unwrap();
        assert_eq!(
            agg.outcome, expected_outcome,
            "outcome mismatch in case {id}"
        );
        assert_eq!(agg.empty, expected_empty, "empty mismatch in case {id}");
        assert_eq!(
            agg.rejected,
            expected_outcome == Outcome::Rejected,
            "rejected flag in case {id}"
        );

        let exp_causes_val = case.get("expected_causes").unwrap().as_array().unwrap();
        let exp_causes: Vec<(Cause, u64)> = exp_causes_val
            .iter()
            .map(|pair| {
                let arr = pair.as_array().unwrap();
                (
                    Cause::from_str(arr[0].as_str().unwrap()).unwrap(),
                    arr[1].as_u64().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            agg.no_verdict_causes, exp_causes,
            "causes mismatch in case {id}"
        );
    }
    assert!(names.contains(&"declined_is_not_rejected".to_string()));
    assert!(names.contains(&"reject_dominates".to_string()));
    assert!(names.contains(&"empty_list".to_string()));
    assert!(names.contains(&"broken_input_is_not_reject".to_string()));
}

#[test]
fn declined_never_rejected_and_reject_dominates() {
    // Case: declined != rejected.
    let a = aggregate(&[
        run(Status::Pass, None),
        run(Status::NoVerdict, Some(Cause::Capacity)),
        run(Status::NoVerdict, Some(Cause::VersionSkew)),
    ])
    .unwrap();
    assert_eq!(a.outcome, Outcome::Incomplete);
    assert!(!a.rejected);

    // Case: reject dominates no-verdict/pending/not-run.
    let b = aggregate(&[
        run(Status::Pass, None),
        run(Status::NoVerdict, Some(Cause::Capacity)),
        run(Status::Reject, None),
        run(Status::Pending, None),
        run(Status::NotRun, Some(Cause::NotRun)),
    ])
    .unwrap();
    assert_eq!(b.outcome, Outcome::Rejected);
    assert!(b.rejected);
    assert_eq!(b.counts.reject, 1);
}

#[test]
fn empty_list_is_never_a_vacuous_pass() {
    let agg = aggregate(&[]).unwrap();
    assert_eq!(agg.outcome, Outcome::Incomplete);
    assert!(agg.empty);
    assert!(!agg.rejected);
    assert_eq!(agg.counts.total(), 0);
}
