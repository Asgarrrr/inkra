//! Spike S-N, invariant (i): a regular note stays regular. It reads no pairing and no D6.

use std::collections::BTreeMap;

use super::oracle;

/// Whether every ordered list of `text` counts by one from its first number, and its numbers share
/// one zero-padding: none has a leading zero, or all have one digit count.
pub(in crate::list_edit) fn regular(text: &str) -> Result<(), String> {
    // Each ordered list's items, by the list's index: marker, value, digits.
    let mut lists: BTreeMap<usize, Vec<(usize, u64, usize)>> = BTreeMap::new();
    for item in oracle(text).0 {
        if let Some(number) = item.number {
            let entry = (item.marker, number.value, number.digits);
            lists.entry(item.list).or_default().push(entry);
        }
    }
    for items in lists.values() {
        for pair in items.windows(2) {
            let ((_, above, _), (marker, value, _)) = (pair[0], pair[1]);
            if above.checked_add(1) != Some(value) {
                return Err(format!(
                    "count: {text:?}, the item at {marker} numbers {value} after {above}"
                ));
            }
        }
        let padded = items
            .iter()
            .any(|&(_, value, digits)| padded(value, digits));
        let (start, _, digits) = items[0];
        if padded && items.iter().any(|item| item.2 != digits) {
            return Err(format!(
                "padding: {text:?}, the list at {start} mixes paddings"
            ));
        }
    }
    Ok(())
}

/// Whether no number of `text` has a leading zero.
pub(in crate::list_edit) fn unpadded(text: &str) -> bool {
    oracle(text)
        .0
        .iter()
        .filter_map(|item| item.number)
        .all(|number| !padded(number.value, number.digits))
}

/// Whether `digits` digits write `value` with a leading zero.
fn padded(value: u64, digits: usize) -> bool {
    digits > value.to_string().len()
}

#[cfg(test)]
mod tests;
