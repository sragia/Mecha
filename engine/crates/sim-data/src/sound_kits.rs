//! The files of every sound kit of client 12.2.0, from the table that tools/gen_sound_kits.py
//! writes; the layout is described there.

use std::sync::LazyLock;

static DATA: &[u8] = include_bytes!("../data/sound_kits.bin");

/// So many kits lie between two places where a search can start.
const STEP: usize = 256;

static STARTS: LazyLock<Vec<Kits>> = LazyLock::new(|| {
    let mut kits = Kits::default();
    let mut starts = vec![kits];
    while (0..STEP).all(|_| kits.next(|_| {}).is_some()) {
        starts.push(kits);
    }
    starts
});

/// The table from one place on.
#[derive(Clone, Copy, Default)]
struct Kits {
    at: usize,
    /// The kit before that place, and its lowest file.
    kit: u32,
    file: u32,
}

impl Kits {
    fn number(&mut self) -> u32 {
        let mut value = 0;
        for shift in (0..32).step_by(7) {
            let byte = DATA[self.at];
            self.at += 1;
            value |= u32::from(byte & 127) << shift;
            if byte < 128 {
                break;
            }
        }
        value
    }

    /// The next kit; `each` gets its files.
    fn next(&mut self, mut each: impl FnMut(u32)) -> Option<u32> {
        if self.at == DATA.len() {
            return None;
        }
        self.kit += self.number();
        let more = self.number() - 1;
        let step = self.number();
        self.file = if step.is_multiple_of(2) {
            self.file + step / 2
        } else {
            self.file - step.div_ceil(2)
        };
        let mut file = self.file;
        each(file);
        for _ in 0..more {
            file += self.number();
            each(file);
        }
        Some(self.kit)
    }
}

/// `FileDataID`s in ascending order; none for an unknown kit.
pub fn files(kit: u32) -> Vec<u32> {
    let after = STARTS.partition_point(|start| start.kit < kit);
    let mut kits = STARTS[after.saturating_sub(1)];
    let mut files = Vec::new();
    while let Some(found) = kits.next(|file| files.push(file)) {
        if found == kit {
            return files;
        }
        if found > kit {
            break;
        }
        files.clear();
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kits_name_the_files_of_the_client() {
        assert_eq!(files(829), [567_440]); // IG_SPELLBOOK_OPEN
        assert_eq!(files(8959), [567_397]); // RAID_WARNING
        assert_eq!(files(0), []);
        assert_eq!(files(u32::MAX), []);
    }

    #[test]
    fn every_kit_is_found() {
        let mut kits = Kits::default();
        let mut wanted = Vec::new();
        let mut count = 0;
        while let Some(kit) = kits.next(|file| wanted.push(file)) {
            count += 1;
            if count % 97 == 0 || kits.at == DATA.len() {
                assert_eq!(files(kit), wanted, "kit {kit}");
            }
            wanted.clear();
        }
        assert_eq!(count, 352_071);
    }
}
