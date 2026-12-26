// glibc keeps what was freed for later, separately for each thread. after a few photos and
// videos that is more than everything the app really uses
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn return_what_is_freed() {
    const MOST_POOLS: i32 = 2;
    // pictures are bigger, each gets memory of its own that goes back at once
    const BIG: i32 = 128 * 1024;

    // SAFETY: only numbers are passed, and no other thread runs yet
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, MOST_POOLS);
        libc::mallopt(libc::M_MMAP_THRESHOLD, BIG);
        libc::mallopt(libc::M_TRIM_THRESHOLD, BIG);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn return_what_is_freed() {}
