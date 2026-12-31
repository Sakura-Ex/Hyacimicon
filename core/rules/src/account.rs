/// S2 本局生效的运营解锁与上一局通关记录。默认值表示全部关闭。
/// 每项独立记录，读取账号时无需从星魂、难度或模板推断。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "serialization",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct RunAccount {
    /// 额外补给。
    pub extra_supply: bool,
    /// 金币赐福。
    pub coin_blessing: bool,
    /// 上一局已通过第一位面。
    pub cleared_first_plane_last_run: bool,
    /// 简易武装。
    pub basic_armament: bool,
    /// 策略刷新。
    pub investment_refresh: bool,
    /// 长线作战。
    pub long_campaign: bool,
    /// 主角重选。
    pub spotlight_reselection: bool,
    /// 风险对冲。
    pub risk_hedge: bool,
    /// 全盘刷新。
    pub group_refresh: bool,
    /// 大胜表彰。
    pub great_victory: bool,
    /// 理赔业务。
    pub claims_business: bool,
    /// 钻石闪耀。
    pub diamond_supply: bool,
    /// 光环优选。
    pub extended_discount: bool,
    /// 保险机制。
    pub insurance: bool,
    /// 合金大师。
    pub alloy_master: bool,
    /// 4032 幸运奇遇。同一伙伴的部分效果有机会升档，旧存档默认关闭。
    #[cfg_attr(feature = "serialization", serde(default))]
    pub lucky_escapade: bool,
    /// 神奇动物的连胜奖励和额外扑满。
    pub fantastic_animals: bool,
}

impl RunAccount {
    /// 保留原种子模拟的解锁组合。
    pub const STANDARD: Self = Self {
        extra_supply: true,
        coin_blessing: false,
        cleared_first_plane_last_run: false,
        basic_armament: false,
        investment_refresh: true,
        long_campaign: false,
        spotlight_reselection: true,
        risk_hedge: false,
        group_refresh: true,
        great_victory: true,
        claims_business: false,
        diamond_supply: false,
        extended_discount: false,
        insurance: false,
        alloy_master: false,
        lucky_escapade: false,
        fantastic_animals: false,
    };
    /// 所有已接入的运营优势均已解锁。上一局通过情况单独传入。
    pub const fn fully_unlocked(cleared_first_plane_last_run: bool) -> Self {
        Self {
            extra_supply: true,
            coin_blessing: true,
            cleared_first_plane_last_run,
            basic_armament: true,
            investment_refresh: true,
            long_campaign: true,
            spotlight_reselection: true,
            risk_hedge: true,
            group_refresh: true,
            great_victory: true,
            claims_business: true,
            diamond_supply: true,
            extended_discount: true,
            insurance: true,
            alloy_master: true,
            lucky_escapade: true,
            fantastic_animals: true,
        }
    }
}
