//! Sibling order as text keys: a new key always fits between two others,
//! so a move rewrites one node and concurrent moves never renumber siblings.

const LOW: u8 = b' ';
const HIGH: u8 = b'~';

/// A key strictly between `a` and `b`. `None` stands for the open end.
/// Keys never end in the lowest digit, which keeps room below every key.
pub fn between(a: Option<&str>, b: Option<&str>) -> String {
    let a = a.unwrap_or("").as_bytes();
    // Files can hold equal keys. There is no room between them, so go after `a`.
    let b = b.map(str::as_bytes).filter(|b| *b > a);
    if b.is_none() && !a.is_empty() {
        return after(a);
    }
    let mut out = Vec::with_capacity(a.len() + 1);
    let mut open = b.is_none();
    let mut i = 0;
    loop {
        let lo = a.get(i).copied().unwrap_or(LOW).clamp(LOW, HIGH);
        let hi = match b {
            Some(b) if !open => b.get(i).copied().unwrap_or(LOW).clamp(LOW, HIGH),
            _ => HIGH + 1,
        };
        if hi > lo + 1 {
            // Going below the first key steps by one, so that many such keys stay short.
            out.push(if a.is_empty() && !open { hi - 1 } else { lo + (hi - lo) / 2 });
            break;
        }
        out.push(lo);
        open |= lo < hi;
        i += 1;
    }
    String::from_utf8(out).expect("printable ASCII")
}

/// A key after `a` and close to it. Keys count up in the digits behind their leading highest
/// ones: one digit at first, then two, then three, so a million keys in a row take six bytes.
fn after(a: &[u8]) -> String {
    let lead = a.iter().take_while(|d| **d >= HIGH).count();
    let width = lead.min(2) + 1;
    let mut out = a[..lead].iter().map(|_| HIGH).collect::<Vec<_>>();
    out.extend((lead..lead + width).map(|i| a.get(i).copied().unwrap_or(LOW).clamp(LOW, HIGH)));
    let mut at = out.len() - 1;
    while at > lead && out[at] == HIGH {
        out[at] = LOW + 1;
        at -= 1;
    }
    out[at] += 1;
    if out[lead] == HIGH {
        out.truncate(lead + 1);
        out.extend(std::iter::repeat_n(LOW + 1, lead.min(1) + 2));
    }
    String::from_utf8(out).expect("printable ASCII")
}

/// An ending that differs from one session to the next and leaves a key where it is.
pub fn mark(session: u32) -> String {
    const DIGITS: u32 = (HIGH - LOW) as u32;
    let digit = |n: u32| (LOW + 1 + (n % DIGITS) as u8) as char;
    [digit(session / DIGITS), digit(session)].into_iter().collect()
}

/// `count` increasing keys between `a` and `b`, all of similar length.
pub fn spread(a: Option<&str>, b: Option<&str>, count: usize) -> Vec<String> {
    fn fill(a: Option<&str>, b: Option<&str>, count: usize, out: &mut Vec<String>) {
        if count == 0 {
            return;
        }
        let middle = between(a, b);
        fill(a, Some(&middle), count / 2, out);
        out.push(middle.clone());
        fill(Some(&middle), b, count - count / 2 - 1, out);
    }
    let mut out = Vec::with_capacity(count);
    // Appending many keys one after another is shorter than bisecting an open end.
    if b.is_none() {
        let mut last = a.map(str::to_owned);
        for _ in 0..count {
            let next = between(last.as_deref(), None);
            out.push(next.clone());
            last = Some(next);
        }
        return out;
    }
    fill(a, b, count, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_stay_strictly_ordered_under_repeated_insertion() {
        let mut keys = vec![between(None, None)];
        // A fixed sequence of positions covers front, back and repeated inner inserts.
        for step in 0..2000usize {
            let at = (step * 7919) % (keys.len() + 1);
            let a = at.checked_sub(1).map(|i| keys[i].as_str());
            let key = between(a, keys.get(at).map(String::as_str));
            keys.insert(at, key);
        }
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
        assert!(keys.iter().map(String::len).max().unwrap() < 40);
    }

    #[test]
    fn inserting_before_the_first_key_keeps_working() {
        let mut first = between(None, None);
        for _ in 0..500 {
            let next = between(None, Some(&first));
            assert!(next < first);
            first = next;
        }
    }

    #[test]
    fn thousands_of_keys_in_a_row_stay_short() {
        for up in [true, false] {
            let mut last = between(None, None);
            let count = if up { 1_000_000 } else { 500 };
            for _ in 0..count {
                let next = if up { between(Some(&last), None) } else { between(None, Some(&last)) };
                assert!(if up { next > last } else { next < last }, "{last:?} {next:?}");
                assert!(!next.ends_with(' ') && next.len() <= if up { 6 } else { 12 }, "{next:?}");
                last = next;
            }
        }
        // Keys other programs wrote, and ones with an ending of a session.
        for key in ["~", "~~", "~~~~~~~~", "}", "}~~", "~}~", "~~}~~", "~~~}~~~", "P ~", "~!", "é", "~~~é"] {
            let next = between(Some(key), None);
            assert!(next.as_str() > key || !key.is_ascii(), "{key:?} {next:?}");
            assert!(between(Some(key), Some(&next)).as_str() > key || !key.is_ascii());
        }
    }

    #[test]
    fn equal_or_reversed_bounds_still_terminate() {
        assert!(between(Some("P"), Some("P")).as_str() > "P");
        assert!(between(Some("b"), Some("a")).as_str() > "b");
    }

    #[test]
    fn spread_returns_the_requested_ordered_keys() {
        let keys = spread(Some("!"), Some("\""), 1000);
        assert_eq!(keys.len(), 1000);
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
        assert!(keys[0].as_str() > "!" && keys[999].as_str() < "\"");
        assert!(keys.iter().all(|k| k.len() <= 6));
        let tail = spread(None, None, 5000);
        assert!(tail.windows(2).all(|w| w[0] < w[1]));
    }
}
