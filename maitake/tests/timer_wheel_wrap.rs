use futures_util::{pin_mut, task::noop_waker};
use maitake::time::{Clock, Timer};
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

static NOW: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    NOW.load(Ordering::SeqCst)
}

/// This test ensures that wrapped deadlines in slot zero do not get rescheduled
/// repeatedly.
///
/// `Wheel::next_slot_distance` encodes a wrapped slot as `SLOTS + slot`.
/// Previously, `Wheel::next_deadline` computed skipped rotations with
/// `distance.saturating_sub(SLOTS)`, which yielded `0` for slot 0 and placed
/// the reconstructed deadline at the start of the *current* rotation (in the
/// past). `Timer::turn` then saw an expired slot, popped the still-pending
/// sleep, and re-inserted it into the same slot in a spin loop until wall time
/// caught up.
///
/// This test starts halfway through top-level slot 62 with a synthetic 1ns
/// clock, schedules a 2s sleep that lands in slot 0 of the next rotation, and
/// checks that `Timer::turn` reports a positive wait without spinning and
/// expires the sleep once the clock reaches the deadline.
///
/// This was discovered and fixed in the wild in [this
/// PR](https://github.com/elodin-sys/elodin/pull/742).
#[test]
fn top_level_slot_zero_wrap_stays_in_the_next_rotation() {
    // Each top-level slot spans 2^30 ticks. Start halfway through slot 62 and
    // schedule two seconds ahead so the deadline lands in slot 0 of the next
    // rotation.
    const TOP_LEVEL_SLOT_TICKS: u64 = 1 << 30;
    const START: u64 = 62 * TOP_LEVEL_SLOT_TICKS + TOP_LEVEL_SLOT_TICKS / 2;
    const TIMEOUT_TICKS: u64 = 2_000_000_000;

    NOW.store(START, Ordering::SeqCst);
    let timer = Timer::new(Clock::new(Duration::from_nanos(1), now));
    timer.turn();

    let sleep = timer.sleep(Duration::from_secs(2));
    pin_mut!(sleep);
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);
    assert_eq!(sleep.as_mut().poll(&mut cx), Poll::Pending);

    let turn = timer.turn();
    let until_next = turn
        .time_to_next_deadline()
        .expect("registered sleep should provide a deadline");
    assert!(until_next > Duration::ZERO);
    assert!(until_next <= Duration::from_secs(2));

    NOW.store(START + TIMEOUT_TICKS, Ordering::SeqCst);
    let turn = timer.turn();
    assert_eq!(turn.expired, 1);
    assert_eq!(sleep.as_mut().poll(&mut cx), Poll::Ready(()));
}
