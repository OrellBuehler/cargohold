use std::{
    mem,
    ops::{Deref, DerefMut},
    sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
};

pub struct Shared<T> {
    start: fn() -> T,
    value: OnceLock<Mutex<Option<T>>>,
    is_back: Condvar,
}

pub struct Held<T: Default + 'static> {
    value: T,
    home: &'static Shared<T>,
}

impl<T> Shared<T> {
    pub const fn new(start: fn() -> T) -> Self {
        Self {
            start,
            value: OnceLock::new(),
            is_back: Condvar::new(),
        }
    }

    fn place(&self) -> MutexGuard<'_, Option<T>> {
        let place = self.value.get_or_init(|| Mutex::new(Some((self.start)())));
        place.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T: Default> Shared<T> {
    pub fn lock(&'static self) -> Held<T> {
        let mut place = self.place();
        loop {
            if let Some(value) = place.take() {
                return Held { value, home: self };
            }
            let place_again = self.is_back.wait(place);
            place = place_again.unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl<T: Default> Deref for Held<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T: Default> DerefMut for Held<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

impl<T: Default> Drop for Held<T> {
    fn drop(&mut self) {
        *self.home.place() = Some(mem::take(&mut self.value));
        self.home.is_back.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn one_holds_a_value_at_a_time() {
        static COUNT: Shared<u32> = Shared::new(|| 5);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                thread::spawn(|| {
                    for _ in 0..500 {
                        let mut count = COUNT.lock();
                        let next = *count + 1;
                        thread::yield_now();
                        *count = next;
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(*COUNT.lock(), 4005);
    }

    #[test]
    fn a_value_returns_after_a_panic() {
        static NAME: Shared<String> = Shared::new(|| "a".into());
        let failed = thread::spawn(|| {
            let mut name = NAME.lock();
            name.push('b');
            panic!("stop");
        });
        assert!(failed.join().is_err());
        assert_eq!(*NAME.lock(), "ab");
    }
}
