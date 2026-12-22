//! The native half of the counter example.

use ferrous_native::{Modules, native_module};

/// Prime numbers, computed in Rust.
pub struct Primes;

#[native_module]
impl Primes {
    /// Whether `n` is a prime number.
    pub fn is_prime(&self, n: u32) -> bool {
        // Not `d * d <= n`, which overflows for the largest numbers.
        n >= 2 && (2..).take_while(|d| *d <= n / d).all(|d| !n.is_multiple_of(d))
    }

    /// The prime number at position `index`, counting from 1.
    #[background]
    pub fn nth(&self, index: u32) -> Result<u32, String> {
        match index {
            0 => Err("There is no prime number 0".into()),
            1..=100_000 => Ok((2..)
                .filter(|n| self.is_prime(*n))
                .nth(index as usize - 1)
                .expect("there are infinitely many primes")),
            _ => Err("That would take too long".into()),
        }
    }
}

/// Every module this app gives to JavaScript.
pub fn modules() -> Modules {
    vec![Box::new(Primes)]
}

ferrous_native::export_app!(modules);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_primes_up_to_the_largest() {
        let small: Vec<u32> = (0..30).filter(|n| Primes.is_prime(*n)).collect();
        assert_eq!(small, [2, 3, 5, 7, 11, 13, 17, 19, 23, 29]);
        assert!(Primes.is_prime(4_294_967_291));
        assert!(!Primes.is_prime(u32::MAX));
        assert_eq!(Primes.nth(1), Ok(2));
        assert_eq!(Primes.nth(100_000), Ok(1_299_709));
    }
}
