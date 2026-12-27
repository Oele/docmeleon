//! The print record of the classic Macintosh's Print Manager, of 120 bytes: the paper, the printer and how much of the paper it
//! reaches. Programs kept it in their documents.

use docmeleon_core::{Length, Unit};

/// How long a record is.
pub const LENGTH: usize = 120;

/// A record for paper of this size, with these edges at the top and the bottom, as the driver of a LaserWriter has it.
pub fn new(width: Length, height: Length, [top, bottom]: [Length; 2]) -> Vec<u8> {
    let points = |n: Length| n.in_units(Unit::POINT).clamp(0, 30_000) as i16;
    let (width, height) = (points(width), points(height));
    let (top, bottom) = (points(top), points(bottom));
    // What the printer does not reach at the left and the right.
    let side = 30;
    let reached = [0, 0, height.saturating_sub(top).saturating_sub(bottom), width.saturating_sub(2 * side)];
    let mut words = vec![3, 0, 72, 72];
    words.extend(reached);
    words.extend([-top, -side, height.saturating_sub(top), width.saturating_sub(side)]);
    // The style: the driver with a bit for upright pages, and the paper in 120ths of an inch.
    let in_120ths = |n: i16| (i32::from(n) * 5 / 3).min(i16::MAX.into()) as i16;
    words.extend([if width > height { 0x0345 } else { 0x0347 }, in_120ths(height), in_120ths(width), 2]);
    // The printer again, and the driver's own: among them 100 %.
    words.extend([0, 72, 72]);
    words.extend(reached);
    words.extend([1, 0, 100, 0, 1, 3, 0x0303, 0]);
    // The job: all pages, once.
    words.extend([1, 9999, 1, 1]);
    let mut record: Vec<u8> = words.into_iter().flat_map(i16::to_be_bytes).collect();
    record.resize(82, 0);
    // The driver's own again. Without this, programs say that the page was set up for another printer.
    record.extend([0x60, 0x08, 0x00, 0x19, 0x01, 0x90]);
    record.resize(LENGTH, 0);
    record
}

/// How large it is to be printed, in percent of the document's own lengths.
pub fn scale(record: &[u8]) -> u16 {
    // Only the LaserWriter's driver, whose number is 3, has it there.
    match (record.get(24), record.get(50..52)) {
        (Some(3), Some(&[high, low])) => {
            Some(u16::from_be_bytes([high, low])).filter(|&n| n > 0).unwrap_or(100)
        }
        _ => 100,
    }
}
