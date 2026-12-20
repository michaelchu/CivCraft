//! State that says when it may have changed.
//!
//! Roads, borders, buildings and unit positions are written in hundreds of
//! places. [`Watched`] wraps a whole collection and takes a new stamp
//! whenever anything borrows it mutably, so a reader that kept the stamp
//! knows nothing in it has changed while the stamp is the same. A changed
//! stamp says only that something may have.

use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};

/// Stamps are never reused, in this game or a copy of it, so equal stamps
/// always mean the same untouched value.
static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);

fn fresh_stamp() -> u64 {
    NEXT_STAMP.fetch_add(1, Ordering::Relaxed)
}

pub(in crate::sim) struct Watched<T> {
    value: T,
    stamp: u64,
}

impl<T> Watched<T> {
    /// Changes whenever the value has been borrowed mutably or replaced.
    pub(in crate::sim) fn stamp(&self) -> u64 {
        self.stamp
    }
}

impl<T> From<T> for Watched<T> {
    fn from(value: T) -> Self {
        Self {
            value,
            stamp: fresh_stamp(),
        }
    }
}

impl<T: Default> Default for Watched<T> {
    fn default() -> Self {
        T::default().into()
    }
}

impl<T: Clone> Clone for Watched<T> {
    fn clone(&self) -> Self {
        self.value.clone().into()
    }
}

impl<T, A> FromIterator<A> for Watched<T>
where
    T: FromIterator<A>,
{
    fn from_iter<I: IntoIterator<Item = A>>(items: I) -> Self {
        T::from_iter(items).into()
    }
}

impl<T: serde::Serialize> serde::Serialize for Watched<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(serializer)
    }
}

impl<T> Deref for Watched<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Watched<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.stamp = fresh_stamp();
        &mut self.value
    }
}

impl<'a, T> IntoIterator for &'a Watched<T>
where
    &'a T: IntoIterator,
{
    type Item = <&'a T as IntoIterator>::Item;
    type IntoIter = <&'a T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        (&self.value).into_iter()
    }
}

impl<'a, T> IntoIterator for &'a mut Watched<T>
where
    &'a mut T: IntoIterator,
{
    type Item = <&'a mut T as IntoIterator>::Item;
    type IntoIter = <&'a mut T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        self.stamp = fresh_stamp();
        (&mut self.value).into_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_changes_with_every_mutable_borrow_and_copy_but_not_with_reads() {
        let mut list: Watched<Vec<i32>> = vec![1, 2].into();
        let first = list.stamp();
        assert_eq!(list.len(), 2);
        assert_eq!((&list).into_iter().sum::<i32>(), 3);
        assert_eq!(list.stamp(), first);
        list[0] = 5;
        let second = list.stamp();
        assert_ne!(second, first);
        for value in &mut list {
            *value += 1;
        }
        let third = list.stamp();
        assert_ne!(third, second);
        assert_ne!(list.clone().stamp(), third);
        assert_eq!(list.stamp(), third);
    }
}
