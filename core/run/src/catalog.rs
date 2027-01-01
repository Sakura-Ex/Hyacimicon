//! 赛季配置编号与本局角色下标分开存储。
/// 游戏图鉴中的角色定义编号，跨局记录和战斗交接使用该编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct S2RoleId(pub(crate) u32);

impl S2RoleId {
    /// 当前形态的 GridFightRole 编号。
    pub const fn number(self) -> u32 {
        self.0
    }
}

/// 星徽的羁绊编号和该羁绊的 S2 固有成员。
pub(crate) struct StarEmblem {
    pub trait_number: u32,
    pub members: &'static [u32],
}

/// 史瓦罗改装配置编号。通过 [crate::traits::Traits::svarog_choices] 获取本次候选。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EnhancementId(pub(crate) u32);

impl EnhancementId {
    /// 读取 GridFightClaraEnhance 的原始编号。
    pub fn number(self) -> u32 {
        self.0
    }
}
