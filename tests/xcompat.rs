#[path = "../src/core.rs"] mod core;
#[test]
fn opens_web_backup() {
    let Ok(raw) = std::fs::read("/tmp/nv/web-backup.json") else { return };
    let b: core::Blob = serde_json::from_slice(&raw).unwrap();
    let (_, _, v) = core::open_with_password("web-made-pass-123", &b).expect("rust opens web blob");
    assert_eq!(v.items[0].name, "From Web");
    assert_eq!(v.items[0].f["totp"], "JBSWY3DPEHPK3PXP");
    assert!(v.items[0].fav);
}
