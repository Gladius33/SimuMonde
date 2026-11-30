//! Enforce the historical inventory denominator and evidence discipline.

#[test]
fn historical_test_inventory_is_complete() {
    let table = include_str!("../../../fixtures/reference-test-inventory-v0.4.126.tsv");
    let mut lines = table.lines();
    assert_eq!(lines.next(), Some("id\tstatus\tevidence\ttitle"));
    let mut count = 0;
    for line in lines {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 4);
        count += 1;
        assert_eq!(fields[0].parse::<usize>().unwrap(), count);
        assert!(!fields[3].is_empty());
        match fields[1] {
            "unassessed" => assert_eq!(fields[2], "-"),
            "partial" | "verified" => assert!(fields[2].contains("#")),
            _ => panic!("unknown parity status"),
        }
    }
    assert_eq!(count, 320);
}
