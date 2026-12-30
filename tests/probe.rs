//! Fold-in export smoke test: the exact `Ratio`/`lint` surfaces are exposed
//! and the con-ron 69.037% / tenths 690 arithmetic is intact.

use verdict_log::{Coverage, Ratio, lint};

#[test]
fn ratio_and_lint_exports() {
    let r = Ratio::new(1_598_150, 2_314_919).unwrap();
    assert_eq!(r.percent().unwrap(), "69.037%");
    assert_eq!(r.percent_tenths().unwrap(), 690);
    assert_eq!(
        Coverage::new(1_598_150, 2_314_919, "declarations")
            .unwrap()
            .percent_fixed(3)
            .as_deref(),
        Some("69.037%")
    );

    let issues = lint::lint_claim("69% checked");
    assert!(!issues.is_empty());
}
