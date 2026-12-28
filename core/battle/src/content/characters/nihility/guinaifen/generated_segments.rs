//! 普攻和战技的直伤段。
/// 按原始命中顺序构造伤害段，另返回本次攻击的回能点数。调用者负责安排回能和攻击结束事件。
pub(super) fn basic(
    p: &super::generated_skills::Params,
    break_damage: Option<crate::content::prelude::BreakDamage>,
) -> (Vec<crate::content::prelude::Effect>, f64) {
    use crate::content::characters::{attack_hit, n};
    use crate::content::prelude::{AttackType, Effect, Target};
    let segments: Vec<Effect> = attack_hit(
        crate::elements::Element::Fire,
        Target::AbilityTarget,
        AttackType::Direct,
        n(p.basic),
        p.basic_stance,
        break_damage,
    );
    (segments, p.basic_energy)
}
