//! A value shared between threads that is only copied out or put in. Nobody can keep it locked, so no part of
//! the app can wait for itself.
use std::sync::{Mutex, PoisonError};

#[derive(Default)]
pub struct Held<T>(Mutex<T>);

impl<T: Clone> Held<T> {
    pub fn new(value: T) -> Self {
        Held(Mutex::new(value))
    }
    pub fn get(&self) -> T {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
    /// Gives back what was there.
    pub fn set(&self, value: T) -> T {
        std::mem::replace(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner), value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two reads in one expression once stopped the whole app as it started.
    #[test]
    fn read_twice_in_one_expression() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let h = Held::new(String::from("a"));
            let (one, two) = (h.get().clone(), h.get().len());
            let before = h.set(h.get() + "b");
            let _ = tx.send((one, two, before, h.get()));
        });
        let all = rx.recv_timeout(std::time::Duration::from_secs(5)).expect("it waits for itself");
        assert_eq!(all, ("a".into(), 1, "a".into(), "ab".into()));
    }
}
