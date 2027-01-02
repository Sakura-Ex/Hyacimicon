//! 按声明顺序保存短列表，超出内联容量后切换为 Vec。动作名和属性快照默认内联一项，
//! 阵列候选、命中目标和弹射计数各自按常见规模选择容量。

#[derive(Clone, Default)]
pub(crate) enum Entries<T, const N: usize = 1> {
    #[default]
    Empty,
    One(T),
    Inline([T; N], usize),
    Many(Vec<T>),
}

impl<T, const N: usize> Entries<T, N> {
    pub(crate) fn as_slice(&self) -> &[T] {
        match self {
            Self::Empty => &[],
            Self::One(value) => std::slice::from_ref(value),
            Self::Inline(values, len) => &values[..*len],
            Self::Many(values) => values,
        }
    }

    pub(crate) fn as_mut_slice(&mut self) -> &mut [T] {
        match self {
            Self::Empty => &mut [],
            Self::One(value) => std::slice::from_mut(value),
            Self::Inline(values, len) => &mut values[..*len],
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
        const {
            assert!(N > 0);
        }
        match self {
            Self::Empty => *self = Self::One(value),
            Self::One(first) if N > 1 => {
                let mut items = [value; N];
                items[0] = *first;
                *self = Self::Inline(items, 2);
            }
            Self::One(first) => *self = Self::Many(vec![*first, value]),
            Self::Inline(items, len) if *len < N => {
                items[*len] = value;
                *len += 1;
            }
            Self::Inline(items, _) => {
                let mut values = Vec::with_capacity(N * 2);
                values.extend(*items);
                values.push(value);
                *self = Self::Many(values);
            }
            Self::Many(values) => values.push(value),
        }
    }
}

impl<T: Copy, const N: usize> FromIterator<T> for Entries<T, N> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut values = Self::Empty;
        for value in iter {
            values.push(value);
        }
        values
    }
}

impl<'a, T, const N: usize> IntoIterator for &'a Entries<T, N> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
