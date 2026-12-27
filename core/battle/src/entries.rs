//! 动作索引与状态快照多数只含一项。第二项出现后按声明顺序保存所有值。

#[derive(Clone, Default)]
pub(crate) enum Entries<T> {
    #[default]
    Empty,
    One(T),
    Many(Vec<T>),
}

impl<T> Entries<T> {
    pub(crate) fn as_slice(&self) -> &[T] {
        match self {
            Self::Empty => &[],
            Self::One(value) => std::slice::from_ref(value),
            Self::Many(values) => values,
        }
    }

    pub(crate) fn iter(&self) -> std::slice::Iter<'_, T> {
        self.as_slice().iter()
    }

    pub(crate) fn push(&mut self, value: T)
    where
        T: Copy,
    {
        match self {
            Self::Empty => *self = Self::One(value),
            Self::One(first) => *self = Self::Many(vec![*first, value]),
            Self::Many(values) => values.push(value),
        }
    }
}

impl<T: Copy> FromIterator<T> for Entries<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut values = Self::Empty;
        for value in iter {
            values.push(value);
        }
        values
    }
}

impl<'a, T> IntoIterator for &'a Entries<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
