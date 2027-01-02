//! Apps the user hid from the app list (stub 43 the stock ones, 48 the installed ones too; Cinder and Ember,
//! docs/firmwares.md "Hidden apps"): a u64, little-endian, in PATH; no file = none. Bit i < ROWS is a stock row
//! (docs/firmwares.md "Stock app list"), bit `slot(n)` the app in slot n; stubs 43..47 know only the first four bytes. Written
//! by the loader (the sheet of a long press, the "Hidden apps" screen) and, when the slot's app goes, by the stub; read by the
//! stub at every layout of the list.
//!
//! The Watch 3 Pro's list has 30 stock rows, Settings at 28: what depends on that takes the model.
use crate::layout::SLOTS_MAX;
use crate::model::Model;
#[cfg(target_os = "none")]
use crate::port as fs;

pub const PATH: &[u8] = b"/NAND:/wp2apps/hide.cfg\0";
pub const ROWS: u8 = 25;
/// Settings has the way back ("Hidden apps"), so it always shows
pub const SETTINGS: u8 = 24;
pub const ROWS_WP3: u8 = 30;
pub const SETTINGS_WP3: u8 = 28;
const SLOT0: u8 = 32;
/// The most apps that can be hidden: every slot's and every stock row but Settings
pub const MOST: usize = (SLOTS_MAX + ROWS - 1) as usize;
pub const MOST_WP3: usize = (SLOTS_MAX + ROWS_WP3 - 1) as usize;

/// The number of stock rows in a model's list, and the row of Settings
fn rows(m: &Model) -> (u8, u8) {
    if m.applist_entries == ROWS_WP3 as u32 { (ROWS_WP3, SETTINGS_WP3) } else { (ROWS, SETTINGS) }
}

/// The bit of the app in slot `n`; for the loader's and the other special slots one that cannot be hidden.
pub fn slot(n: u8) -> u8 {
    n.saturating_add(SLOT0)
}

pub fn can_hide(m: &Model, bit: u8) -> bool {
    let (rows, settings) = rows(m);
    (bit < rows && bit != settings) || (SLOT0..SLOT0 + SLOTS_MAX).contains(&bit)
}

pub fn is_hidden(m: &Model, mask: u64, bit: u8) -> bool {
    can_hide(m, bit) && mask >> bit & 1 != 0
}

/// The mask in the file's bytes, without the bits that cannot be hidden.
pub fn mask(m: &Model, raw: [u8; 8]) -> u64 {
    let (rows, settings) = rows(m);
    let stock = ((1 << rows) - 1) & !(1 << settings);
    u64::from_le_bytes(raw) & (stock | ((1 << SLOTS_MAX) - 1) << SLOT0)
}

/// `mask` with `bit` hidden or shown
pub fn with(m: &Model, mask: u64, bit: u8, hide: bool) -> u64 {
    match (can_hide(m, bit), hide) {
        (false, _) => mask,
        (_, true) => mask | 1 << bit,
        (_, false) => mask & !(1 << bit),
    }
}

/// "None", "1 app", "12 apps": the Settings row's subtitle, NUL-terminated (n <= MOST)
pub const fn count_text(n: usize) -> [u8; 8] {
    if n == 0 {
        return *b"None\0\0\0\0";
    }
    let mut t = [0; 8];
    let mut at = 0;
    if n >= 10 {
        t[0] = b'0' + (n / 10) as u8;
        at = 1;
    }
    t[at] = b'0' + (n % 10) as u8;
    let word = b" apps";
    let len = if n == 1 { 4 } else { 5 };
    let mut i = 0;
    while i < len {
        t[at + 1 + i] = word[i];
        i += 1;
    }
    t
}

#[cfg(target_os = "none")]
/// A file of four bytes is a stub 43..47 one: stock rows alone; a shorter one (a reset in the write) hides nothing.
pub fn read(m: &Model) -> u64 {
    let mut f: fs::File = [0; 0x2C];
    if fs::open(m, &mut f, PATH, fs::READ) < 0 {
        return 0;
    }
    let mut raw = [0u8; 8];
    let n = fs::read(m, &mut f, &mut raw);
    fs::close(m, &mut f);
    if n >= 4 { mask(m, raw) } else { 0 }
}

#[cfg(target_os = "none")]
/// Hides or shows `bit`; no write when it is so already.
pub fn set(m: &Model, bit: u8, hide: bool) {
    let was = read(m);
    let now = with(m, was, bit, hide);
    let mut f: fs::File = [0; 0x2C];
    if now != was && fs::open(m, &mut f, PATH, fs::WRITE | fs::CREATE) >= 0 {
        fs::write(m, &mut f, &now.to_le_bytes());
        fs::close(m, &mut f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{WP2, WP3};

    #[test]
    fn settings_never_hides() {
        for (m, all, settings, most) in [(&WP2, 0x00FF_FFFF_00FF_FFFF, SETTINGS, MOST), (&WP3, 0x00FF_FFFF_2FFF_FFFF, SETTINGS_WP3, MOST_WP3)] {
            assert_eq!(mask(m, [0xFF; 8]), all);
            assert_eq!(mask(m, [0xFF; 8]).count_ones() as usize, most);
            let some = with(m, with(m, 0, 12, true), 3, true);
            assert_eq!(some, 1 << 12 | 1 << 3);
            assert_eq!(mask(m, some.to_le_bytes()), some);
            assert_eq!(with(m, some, 12, false), 1 << 3);
            assert_eq!((with(m, some, settings, true), with(m, some, 200, true)), (some, some));
        }
        // a row of the other model's Settings is an app here, or nothing
        assert!(can_hide(&WP3, SETTINGS) && !can_hide(&WP2, SETTINGS_WP3));
    }

    #[test]
    fn slots_beside_the_stock_rows() {
        let m = with(&WP2, with(&WP2, 0, 3, true), slot(0), true);
        assert_eq!(m.to_le_bytes(), [8, 0, 0, 0, 1, 0, 0, 0], "stubs 43..47 read the first four bytes");
        let hidden = |bit| is_hidden(&WP2, m, bit);
        assert!(hidden(slot(0)) && hidden(3) && !hidden(slot(3)) && !hidden(0));
        assert!(can_hide(&WP2, slot(SLOTS_MAX - 1)) && !can_hide(&WP2, slot(SLOTS_MAX)));
        for special in 0xF0..=0xFF {
            assert!(!can_hide(&WP2, slot(special)), "{special:#x}");
        }
        assert_eq!(with(&WP2, m, slot(0), false), 8);
    }

    #[test]
    fn counts() {
        let text = |n| { let t = count_text(n); String::from_utf8(t[..t.iter().position(|&b| b == 0).unwrap()].to_vec()).unwrap() };
        assert_eq!([0, 1, 2, 9, 10, MOST].map(text), ["None", "1 app", "2 apps", "9 apps", "10 apps", "48 apps"]);
    }
}
