//! What one thread has allocated. A reader that asks for more than [`MOST`] ends the test program, with the case named first:
//! a loop that fills a list would otherwise take the machine with it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::io::Write as _;

/// Bytes one case may hold at once.
const MOST: usize = 2 << 30; // tunables: const (a memory guard of the tests)

struct Counting;

#[global_allocator]
static COUNTING: Counting = Counting;

thread_local! {
    static HELD: Cell<usize> = const { Cell::new(0) };
    static PEAK: Cell<usize> = const { Cell::new(0) };
    static CASE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Counts the thread from here on, under the name of what it does.
pub(crate) fn start(case: String) {
    CASE.with_borrow_mut(|c| *c = case);
    HELD.set(0);
    PEAK.set(0);
}

/// The most the thread has held at once since [`start`].
pub(crate) fn peak() -> usize {
    PEAK.get()
}

/// Whether the thread may have `more` bytes.
fn take(more: usize) -> bool {
    let held = HELD.try_with(|h| {
        let held = h.get().saturating_add(more);
        h.set(held);
        held
    });
    let Ok(held) = held else { return true }; // the thread is ending
    let _ = PEAK.try_with(|p| p.set(p.get().max(held)));
    if held <= MOST {
        return true;
    }
    let _ = CASE.try_with(|c| {
        if let Ok(c) = c.try_borrow()
            && !c.is_empty()
        {
            let _ = writeln!(std::io::stderr(), "\n{c}: asks for {held} bytes");
        }
    });
    false
}

fn give(back: usize) {
    let _ = HELD.try_with(|h| h.set(h.get().saturating_sub(back)));
}

// SAFETY: every call goes to the system's allocator unchanged, or answers null, which means "no memory".
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if take(layout.size()) { unsafe { System.alloc(layout) } } else { std::ptr::null_mut() }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if take(layout.size()) { unsafe { System.alloc_zeroed(layout) } } else { std::ptr::null_mut() }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        give(layout.size());
        unsafe { System.dealloc(at, layout) }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        give(layout.size());
        if take(size) { unsafe { System.realloc(at, layout, size) } } else { std::ptr::null_mut() }
    }
}
