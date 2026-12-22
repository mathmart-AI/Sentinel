//! Pair capacities by battery, not by WMI result order. Do not mix units
//! across pack types or sum capacities from different sets of devices.
use std::collections::BTreeMap;

pub fn health(design: &[(String, u64)], full: &[(String, u64)]) -> Option<Vec<u32>> {
    let valid = |n: u64| (1..u32::MAX as u64).contains(&n);
    let convert = |rows: &[(String, u64)]| {
        let map = rows
            .iter()
            .filter(|(id, n)| !id.is_empty() && valid(*n))
            .map(|(id, n)| (id.to_uppercase(), *n))
            .collect::<BTreeMap<_, _>>();
        (map.len() == rows.len() && !map.is_empty()).then_some(map)
    };
    let nominal = convert(design)?;
    let actual = convert(full)?;
    if nominal.len() != actual.len() {
        return None;
    }
    nominal
        .iter()
        .map(|(id, n)| {
            let measured = actual.get(id)?;
            let percent = (measured * 100 + n / 2) / n;
            if percent > 150 {
                return None;
            }
            Some(percent as u32)
        })
        .collect()
}

#[test]
fn capacities_require_matching_nonzero_packs() {
    let design = [("A".into(), 60000), ("B".into(), 50000)];
    assert_eq!(
        health(&design, &[("b".into(), 45000), ("a".into(), 36000)]),
        Some(vec![60, 90])
    );
    for measurements in [
        [("A".into(), 1), ("b".into(), 0)],
        [("C".into(), 45000), ("B".into(), 45000)],
        [("A".into(), 45000), ("a".into(), 25000)],
        [("a".into(), u32::MAX as u64), ("b".into(), 45000)],
        [("A".into(), 40000), ("B".into(), 4900000)],
    ] {
        assert_eq!(health(&design, &measurements), None);
    }
    assert!(health(&design, &[]).is_none());
}
