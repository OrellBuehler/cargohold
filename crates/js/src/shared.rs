use std::{
    mem,
    ops::{Deref, DerefMut},
    sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
};

pub struct Shared<T> {
    start: fn() -> T,
    value: OnceLock<Common<T>>,
}

pub struct Common<T> {
    value: Mutex<Option<T>>,
    is_back: Condvar,
}

pub struct Borrowed<'c, T: Default> {
    value: T,
    home: &'c Common<T>,
}

pub type Held<T> = Borrowed<'static, T>;

impl<T> Shared<T> {
    pub const fn new(start: fn() -> T) -> Self {
        Self {
            start,
            value: OnceLock::new(),
        }
    }
}

impl<T: Default> Shared<T> {
    pub fn lock(&'static self) -> Held<T> {
        let value = self.value.get_or_init(|| Common::new((self.start)()));
        value.lock()
    }
}

impl<T> Common<T> {
    pub fn new(start: T) -> Self {
        Self {
            value: Mutex::new(Some(start)),
            is_back: Condvar::new(),
        }
    }

    fn place(&self) -> MutexGuard<'_, Option<T>> {
        self.value.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T: Default> Common<T> {
    pub fn lock(&self) -> Borrowed<'_, T> {
        let mut place = self.place();
        loop {
            if let Some(value) = place.take() {
                return Borrowed { value, home: self };
            }
            let place_again = self.is_back.wait(place);
            place = place_again.unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl<T: Default> Deref for Borrowed<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T: Default> DerefMut for Borrowed<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

impl<T: Default> Drop for Borrowed<'_, T> {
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

    #[tokio::test]
    async fn a_common_value_is_kept_across_waits() {
        async fn add(count: &Common<u32>) {
            let mut own = count.lock();
            *own += 1;
            drop(own);
            tokio::task::yield_now().await;
            *count.lock() += 1;
        }
        fn is_send<T: Send>(value: T) -> T {
            value
        }
        let count = Common::new(1);
        is_send(add(&count)).await;
        assert_eq!(*count.lock(), 3);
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
