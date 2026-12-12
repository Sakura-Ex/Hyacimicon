// 4.7 S2，shops-regular，快照 270e1d4。按阶段 ID 递增排列，升格档跳过 412。
const NORMAL: [u8; 57] = [
    0, 2, 0, 1, 2, 3, 1, 4, 5, 5, 7, 0, 1, 3, 1, 3, 7, 1, 0, 1, 0, 2, 2, 5, 1, 1, 4, 0, 3, 0, 0, 0,
    5, 0, 12, 0, 45, 30, 10, 7, 3, 1, 0, 10, 0, 5, 16, 12, 15, 1, 1, 12, 16, 16, 7, 15, 18,
];
const ASCENDED: [u8; 65] = [
    0, 1, 0, 0, 1, 2, 0, 3, 4, 4, 7, 0, 3, 0, 2, 6, 0, 0, 0, 0, 1, 1, 4, 0, 1, 4, 0, 3, 0, 0, 0, 4,
    0, 6, 0, 45, 30, 8, 7, 2, 0, 0, 9, 0, 5, 15, 10, 15, 0, 0, 9, 12, 12, 6, 13, 16, 0, 1, 5, 3, 3,
    1, 0, 0, 30,
];

/// 上架时确定的神迹。ID 对应图鉴中该形态的 stages 条目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Miracle {
    id: u16,
    price: u8,
}

impl Miracle {
    pub fn id(self) -> u16 {
        self.id
    }

    pub fn ascended(self) -> bool {
        self.id >= 401
    }

    pub fn price(self) -> u32 {
        self.price.into()
    }

    pub(super) fn draw(ascended: bool, below: &mut impl FnMut(usize) -> usize) -> Self {
        if ascended {
            let index = below(ASCENDED.len());
            Self {
                id: 401 + index as u16 + u16::from(index >= 11),
                price: ASCENDED[index],
            }
        } else {
            let index = below(NORMAL.len());
            Self {
                id: 301 + index as u16,
                price: NORMAL[index],
            }
        }
    }
}
