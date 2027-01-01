use crate::effect::{Effect, Effect::*, Reward::*, Trigger::*};
use crate::items::EquipmentBoxKind::Hiring;

/// 公司军火更新，两种品质共用入场重铸。
pub(super) const fn armory_update(count: u8) -> [Effect; 2] {
    [
        Grant(Random(crate::items::EquipmentKind::Basic, count)),
        On(Entry(crate::effect::EntryAction::RerollBag)),
    ]
}
/// 爆晶矿。
pub(super) const fn loot_crystal(chance: u8) -> [Effect; 1] {
    [On(KillDrop(chance))]
}

/// 招聘资金、专家招募。
pub(super) const fn recruitment(cost: u8, count: u8, gold: u8) -> [Effect; 2] {
    [Gold(gold), Grant(Boxes(Hiring(cost), count))]
}

/// 价值投资，金和彩共用。
pub(super) const fn value_investing(cost: u8, extra: u8) -> [Effect; 1] {
    [RepeatRecruit {
        cost,
        stars: 2,
        after_supply: extra,
    }]
}

/// 采购专员，金和彩共用。
pub(super) const fn procurement(every: u8) -> [Effect; 1] {
    [On(RefreshTier {
        every,
        first: false,
        cost: None,
    })]
}

/// 全都要，三个品质共用。减少的组数整局生效。
pub(super) const fn take_all(fewer: u8, supplies: u8) -> [Effect; 1] {
    [Replace(crate::effect::Replacement::TakeAllSupply {
        fewer,
        supplies,
    })]
}

/// 延迟一次的固定品质选择，逐格刷新额度为零。
pub(super) const fn later_choice(
    quality: crate::environment::InvestmentQuality,
    nodes: u8,
) -> Effect {
    Choice {
        nodes,
        quality,
        refreshes: 0,
        now: false,
    }
}

/// 按战斗时的角色费用发放个人加成。
pub(super) const fn cost_bonus(cost: u8, power: u8, damage: u8) -> Effect {
    use crate::route::session::MemberBonuses;
    Modify(crate::effect::Modifier::Member(
        crate::effect::MemberRule::Targeted {
            target: crate::effect::MemberTarget::Cost(cost),
            bonuses: MemberBonuses {
                power: power as u16,
                damage: damage as u32,
                ..MemberBonuses::ZERO
            },
        },
    ))
}
