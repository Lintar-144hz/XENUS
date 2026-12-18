use xenus_rlib::resource::{ResourceError, ResourceKind, ResourceManager};

#[test]
fn allocates_sequential_xids_and_prevents_stale_or_duplicate_use() {
    let mut mgr = ResourceManager::new(0x0040_0000, 0x0000_0003).unwrap();
    let a = mgr.allocate(ResourceKind::Window).unwrap();
    let b = mgr.allocate(ResourceKind::Pixmap).unwrap();
    assert_ne!(a.raw(), b.raw());
    assert_eq!(a.raw() & !0x0000_0003, 0x0040_0000);
    assert!(mgr.validate(a, ResourceKind::Window).is_ok());
    assert!(matches!(
        mgr.validate(a, ResourceKind::Pixmap),
        Err(ResourceError::WrongKind { .. })
    ));

    assert_eq!(mgr.release(a).unwrap(), ResourceKind::Window);
    assert!(matches!(
        mgr.release(a),
        Err(ResourceError::StaleHandle { .. })
    ));
    let c = mgr.allocate(ResourceKind::Window).unwrap();
    assert_eq!(c.raw(), a.raw());
    assert_ne!(c.generation(), a.generation());
    assert!(matches!(
        mgr.validate(a, ResourceKind::Window),
        Err(ResourceError::StaleHandle { .. }) | Err(ResourceError::WrongGeneration { .. })
    ));
    assert!(mgr.validate(c, ResourceKind::Window).is_ok());
    assert!(mgr.validate(b, ResourceKind::Pixmap).is_ok());
}

#[test]
fn exhausts_and_reuses_released_ids() {
    let mut mgr = ResourceManager::new(0x1000, 0x3).unwrap();
    let first = mgr.allocate(ResourceKind::Window).unwrap();
    let second = mgr.allocate(ResourceKind::Window).unwrap();
    let third = mgr.allocate(ResourceKind::Window).unwrap();
    let fourth = mgr.allocate(ResourceKind::Window).unwrap();
    assert!(matches!(
        mgr.allocate(ResourceKind::Window),
        Err(ResourceError::Exhausted { capacity: 4 })
    ));
    mgr.release(second).unwrap();
    let reused = mgr.allocate(ResourceKind::Window).unwrap();
    assert_eq!(reused.raw(), second.raw());
    assert_ne!(reused.generation(), second.generation());
    for id in [first, third, fourth, reused] {
        mgr.release(id).unwrap();
    }
    assert!(mgr.is_empty());
}

#[test]
fn rejects_invalid_resource_layouts() {
    assert!(matches!(
        ResourceManager::new(0, 0),
        Err(ResourceError::InvalidSetup { .. })
    ));
    assert!(matches!(
        ResourceManager::new(0, 0b1010),
        Err(ResourceError::InvalidSetup { .. })
    ));
    assert!(matches!(
        ResourceManager::new(0x1001, 0x3),
        Err(ResourceError::InvalidSetup { .. })
    ));
}

#[test]
fn connection_identity_rejects_handles_from_another_manager() {
    let mut first = ResourceManager::new(0x0040_0000, 0x0000_0003).unwrap();
    let second = ResourceManager::new(0x0040_0000, 0x0000_0003).unwrap();
    assert_ne!(first.connection_id(), second.connection_id());
    let id = first.allocate(ResourceKind::Window).unwrap();
    assert_eq!(id.connection_id(), first.connection_id());
    assert!(matches!(
        second.validate(id, ResourceKind::Window),
        Err(ResourceError::WrongConnection { .. })
    ));
}

#[test]
fn borrowed_xids_are_validated_but_never_freed() {
    let mut mgr = ResourceManager::new(0x0040_0000, 0x0000_0003).unwrap();
    let foreign = 0x1234_5678;
    let borrowed = mgr.borrow(foreign, ResourceKind::Window).unwrap();
    assert_eq!(borrowed.raw(), foreign);
    assert_eq!(borrowed.connection_id(), mgr.connection_id());
    assert!(borrowed.is_borrowed());
    assert!(mgr.validate(borrowed, ResourceKind::Window).is_ok());
    assert!(matches!(
        mgr.validate(borrowed, ResourceKind::Pixmap),
        Err(ResourceError::WrongKind { .. })
    ));
    assert!(matches!(
        mgr.release(borrowed),
        Err(ResourceError::BorrowedResource { .. })
    ));
    assert!(mgr.validate(borrowed, ResourceKind::Window).is_ok());
    mgr.release_borrowed(borrowed).unwrap();
    assert!(matches!(
        mgr.validate(borrowed, ResourceKind::Window),
        Err(ResourceError::StaleHandle { .. })
    ));
}

#[test]
fn borrowed_xids_reject_zero_and_owned_ids() {
    let mut mgr = ResourceManager::new(0x0040_0000, 0x0000_0003).unwrap();
    assert!(matches!(
        mgr.borrow(0, ResourceKind::Window),
        Err(ResourceError::InvalidBorrowed { .. })
    ));
    let owned = mgr.allocate(ResourceKind::Window).unwrap();
    assert!(matches!(
        mgr.borrow(owned.raw(), ResourceKind::Window),
        Err(ResourceError::AlreadyOwned { .. })
    ));
}

#[test]
fn invalidating_a_connection_invalidates_owned_and_borrowed_handles() {
    let mut mgr = ResourceManager::new(0x0040_0000, 0x0000_0003).unwrap();
    let owned = mgr.allocate(ResourceKind::Window).unwrap();
    let borrowed = mgr.borrow(0x7777, ResourceKind::Pixmap).unwrap();
    assert_eq!(mgr.invalidate_all(), 2);
    assert!(mgr.is_empty());
    assert!(matches!(
        mgr.validate(owned, ResourceKind::Window),
        Err(ResourceError::StaleHandle { .. })
    ));
    assert!(matches!(
        mgr.validate(borrowed, ResourceKind::Pixmap),
        Err(ResourceError::StaleHandle { .. })
    ));
}

#[test]
fn allocator_skips_borrowed_foreign_xids() {
    let mut mgr = ResourceManager::new(0x0040_0000, 0x0000_0003).unwrap();
    let borrowed = mgr.borrow(0x0040_0000, ResourceKind::Window).unwrap();
    let owned = mgr.allocate(ResourceKind::Pixmap).unwrap();
    assert_ne!(owned.raw(), borrowed.raw());
    assert_eq!(owned.raw(), 0x0040_0001);
}

#[test]
fn allocator_does_not_reuse_released_xid_while_borrowed() {
    let mut mgr = ResourceManager::new(0x0040_0000, 0x0000_0003).unwrap();
    let old = mgr.allocate(ResourceKind::Window).unwrap();
    let raw = old.raw();
    mgr.release(old).unwrap();
    let borrowed = mgr.borrow(raw, ResourceKind::Window).unwrap();
    let fresh = mgr.allocate(ResourceKind::Pixmap).unwrap();
    assert_ne!(fresh.raw(), borrowed.raw());
    mgr.release_borrowed(borrowed).unwrap();
}
