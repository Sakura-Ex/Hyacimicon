//! 独立运行的分配统计，不在计时程序或引擎中安装分配器。
mod benchmark;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

struct Counter;
#[global_allocator]
static ALLOCATOR: Counter = Counter;
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

fn record(size: usize) {
    CALLS.fetch_add(1, Relaxed);
    BYTES.fetch_add(size, Relaxed);
}

// SAFETY: 所有指针、布局和大小原样交给 System，计数只执行无分配的原子加法。
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(size);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn main() {
    benchmark::suite(std::env::args().nth(1).as_deref(), |name, n, run| {
        run(1);
        CALLS.store(0, Relaxed);
        BYTES.store(0, Relaxed);
        run(n);
        let calls = CALLS.load(Relaxed) as f64 / f64::from(n);
        let bytes = BYTES.load(Relaxed) as f64 / f64::from(n);
        println!("{name}: {calls:.2} allocations/op, {bytes:.0} bytes/op");
    });
}
