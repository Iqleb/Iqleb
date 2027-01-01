use super::*;
use proptest::prelude::*;
use std::path::Path;

proptest! {
    #[test]
    fn charged_size_never_wraps(limit in any::<u64>(), steps in proptest::collection::vec(any::<u64>(), 0..16)) {
        let budget = Budget::new(Path::new("a.bin"), limit);
        let mut expected = 0u64;
        let mut held = Vec::new();
        for step in steps {
            let result = budget.reserve("s", step);
            match expected.checked_add(step) {
                Some(total) if total <= limit => {
                    prop_assert!(result.is_ok());
                    held.push(result.ok());
                    expected = total;
                }
                _ => prop_assert!(result.is_err()),
            }
            prop_assert_eq!(budget.used(), expected);
            prop_assert!(budget.used() <= limit);
        }
        drop(held);
        prop_assert_eq!(budget.used(), 0);
    }

    #[test]
    fn repeat_never_charges_a_wrapped_product(limit in any::<u64>(), unit in any::<u64>(), count in any::<u64>()) {
        let budget = Budget::new(Path::new("a.bin"), limit);
        match unit.checked_mul(count) {
            Some(bytes) if bytes <= limit => {
                let held = charged_repeat(&budget, "s", unit, count).unwrap();
                prop_assert_eq!(held.bytes(), bytes);
                prop_assert_eq!(budget.used(), bytes);
            }
            _ => {
                prop_assert!(charged_repeat(&budget, "s", unit, count).is_err());
                prop_assert_eq!(budget.used(), 0);
            }
        }
        prop_assert_eq!(budget.used(), 0);
    }

    #[test]
    fn vec_refusal_leaves_nothing_charged(limit in 0u64..4096, count in any::<u64>()) {
        let budget = Budget::new(Path::new("a.bin"), limit);
        match charged_vec::<u16>(&budget, "s", count) {
            Ok(buffer) => {
                prop_assert!(count.checked_mul(2).is_some_and(|bytes| bytes <= limit));
                prop_assert!(buffer.capacity() as u64 >= count);
            }
            Err(_) => prop_assert_eq!(budget.used(), 0),
        }
        prop_assert_eq!(budget.used(), 0);
    }
}
