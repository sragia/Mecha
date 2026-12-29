use super::*;
use std::collections::BTreeMap;

fn ends(
    count: usize,
    jobs: usize,
    timeout: Option<Duration>,
    work: impl Fn(usize) -> i32,
) -> BTreeMap<usize, End> {
    let mut ends = BTreeMap::new();
    run_in_copies(count, jobs, timeout, work, |index, end| {
        assert!(ends.insert(index, end).is_none(), "{index} ended twice");
    })
    .unwrap();
    ends
}

#[test]
fn each_copy_starts_from_the_same_state() {
    let counter = std::cell::Cell::new(5);
    let ends = ends(6, 2, None, |index| {
        counter.set(counter.get() + 1);
        counter.get() * 10 + index as i32
    });
    assert_eq!(counter.get(), 5);
    let codes: Vec<_> = ends.into_values().collect();
    assert_eq!(codes, (0..6).map(|i| End::Exit(60 + i)).collect::<Vec<_>>());
}

#[test]
fn a_copy_writes_to_its_own_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = |index: usize| folder.path().join(format!("{index}.log"));
    ends(2, 2, None, |index| {
        use std::io::Write;
        redirect_output(&file(index)).unwrap();
        // Not `println!`, which the test harness captures.
        writeln!(std::io::stdout(), "out {index}").unwrap();
        writeln!(std::io::stderr(), "err {index}").unwrap();
        0
    });
    for index in 0..2 {
        let text = std::fs::read_to_string(file(index)).unwrap();
        assert_eq!(text, format!("out {index}\nerr {index}\n"));
    }
}

#[test]
fn a_copy_that_panics_or_hangs_ends() {
    let limit = Some(Duration::from_millis(500));
    let ends = ends(2, 2, limit, |index| {
        if index == 0 {
            // Without the message of a panic, which the test harness captures.
            std::panic::resume_unwind(Box::new(()));
        }
        loop {
            std::thread::sleep(POLL);
        }
    });
    assert_eq!(ends[&0], End::Exit(101));
    assert_eq!(ends[&1], End::TimedOut);
}

/// Windows keeps what these need in memory that it does not copy.
#[cfg(windows)]
#[test]
fn a_copy_can_ask_the_system() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTimeZoneInformation(information: *mut [u32; 43]) -> u32;
        fn GetLocaleInfoW(locale: u32, kind: u32, text: *mut u16, size: i32) -> i32;
        fn GetDateFormatW(
            locale: u32,
            flags: u32,
            time: *const u16,
            format: *const u16,
            text: *mut u16,
            size: i32,
        ) -> i32;
    }
    let answers = || unsafe {
        let mut zone = [0; 43];
        let mut text = [0; 80];
        let known = GetTimeZoneInformation(&mut zone);
        let locale = GetLocaleInfoW(0x400, 2, text.as_mut_ptr(), 40);
        let format = std::ptr::null();
        let date = GetDateFormatW(0x400, 1, format, format, text.as_mut_ptr().add(40), 40);
        let folder = std::env::temp_dir();
        (zone, text, known, locale > 0, date > 0, folder)
    };
    let expected = answers();
    let ends = ends(1, 1, None, |_| {
        let thread = std::thread::spawn(|| 1).join().unwrap_or(0);
        i32::from(answers() == expected) + thread
    });
    assert_eq!(ends[&0], End::Exit(2));
}
