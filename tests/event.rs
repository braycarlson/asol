use asol::EventKind;

#[test]
fn from_name_accepts_known_kinds() {
    assert_eq!(EventKind::from_name("Create"), Some(EventKind::Create));
    assert_eq!(EventKind::from_name("Delete"), Some(EventKind::Delete));
    assert_eq!(EventKind::from_name("Update"), Some(EventKind::Update));
}

#[test]
fn from_name_rejects_unknown_kinds() {
    assert_eq!(EventKind::from_name(""), None);
    assert_eq!(EventKind::from_name("update"), None);
    assert_eq!(EventKind::from_name("Upsert"), None);
}
