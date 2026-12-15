use super::*;
use crate::util::test::{assert_future, assert_send_sync, NopRawMutex};

#[cfg(all(not(loom), feature = "alloc"))]
mod alloc_tests;

#[cfg(any(loom, feature = "alloc"))]
mod loom;

#[test]
fn wait_queue_is_send_and_sync() {
    assert_send_sync::<WaitQueue>();
}

#[test]
fn wait_is_send_and_sync() {
    assert_send_sync::<Wait<'_>>();
}

#[test]
fn wait_future_is_future() {
    // WaitQueue with default raw mutex
    assert_future::<Wait<'_>>();
    // WaitQueue with overridden raw mutex
    assert_future::<Wait<'_, NopRawMutex>>();
}
