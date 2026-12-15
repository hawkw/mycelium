use super::*;
use crate::loom::sync::atomic::{AtomicUsize, Ordering};
use mycelium_util::sync::Lazy;

#[test]
fn notify_future() {
    static SCHEDULER: Lazy<StaticScheduler> = Lazy::new(StaticScheduler::new);
    static COMPLETED: AtomicUsize = AtomicUsize::new(0);

    let _trace = crate::util::trace_init();
    let chan = Chan::new(1);

    SCHEDULER.spawn({
        let chan = chan.clone();
        async move {
            chan.wait().await;
            COMPLETED.fetch_add(1, Ordering::SeqCst);
        }
    });

    SCHEDULER.spawn(async move {
        future::yield_now().await;
        chan.wake();
    });

    dbg!(SCHEDULER.tick());

    assert_eq!(COMPLETED.load(Ordering::SeqCst), 1);
}

#[test]
fn notify_external() {
    static SCHEDULER: Lazy<StaticScheduler> = Lazy::new(StaticScheduler::new);
    static COMPLETED: AtomicUsize = AtomicUsize::new(0);

    let _trace = crate::util::trace_init();
    let chan = Chan::new(1);

    SCHEDULER.spawn({
        let chan = chan.clone();
        async move {
            chan.wait().await;
            COMPLETED.fetch_add(1, Ordering::SeqCst);
        }
    });

    std::thread::spawn(move || {
        chan.wake();
    });

    while dbg!(SCHEDULER.tick().completed) < 1 {
        std::thread::yield_now();
    }

    assert_eq!(COMPLETED.load(Ordering::SeqCst), 1);
}

#[derive(Debug)]
struct CountingWaker(std::sync::Arc<AtomicUsize>);

impl ExternalWaker for CountingWaker {
    fn wake(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn local_scheduler_external_waker_notified_on_remote_wake_and_spawn() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<LocalSpawner>();

    let _trace = crate::util::trace_init();
    let wakes = std::sync::Arc::new(AtomicUsize::new(0));
    let completed = std::sync::Arc::new(AtomicUsize::new(0));
    let scheduler = LocalScheduler::with_external_waker(CountingWaker(wakes.clone()));
    let chan = Chan::new(1);

    scheduler.spawn({
        let chan = chan.clone();
        let completed = completed.clone();
        async move {
            chan.wait().await;
            completed.fetch_add(1, Ordering::SeqCst);
        }
    });

    // Initial tick polls the task once and parks it on `chan`.
    let tick = scheduler.tick();
    assert_eq!(tick.completed, 0);
    assert_eq!(wakes.load(Ordering::SeqCst), 0);

    // Waking the task from another thread must invoke the external waker.
    std::thread::spawn(move || {
        chan.wake();
    })
    .join()
    .unwrap();

    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    let tick = scheduler.tick();
    assert_eq!(tick.completed, 1);
    assert_eq!(completed.load(Ordering::SeqCst), 1);

    // Spawning remotely via `LocalSpawner` must also invoke the external waker.
    let spawner = scheduler.spawner();
    std::thread::spawn({
        let completed = completed.clone();
        move || {
            drop(spawner.spawn(async move {
                completed.fetch_add(1, Ordering::SeqCst);
            }));
        }
    })
    .join()
    .unwrap();

    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    let tick = scheduler.tick();
    assert_eq!(tick.completed, 1);
    assert_eq!(completed.load(Ordering::SeqCst), 2);
}
