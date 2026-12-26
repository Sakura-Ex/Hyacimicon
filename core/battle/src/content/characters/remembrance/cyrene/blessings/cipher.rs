//! 4.8.0 TurnBasedGameData@1d1c113d0 的 AvatarServantSkillConfig 1141520。
//! Servant_CyreneServant_00_Ability 的 AmazingBuff_Cipher_Sub 随老主顾标记切换减防。
use super::super::{listen, not};
use super::{apply, has, status, when};
use crate::{
    content::characters::nihility::cipher::PATRON, content::prelude::*, modifiers::Property,
};

const BLESSING: ModifierKey = ModifierKey::new("cyrene.cipher");
const REGULAR: ModifierKey = ModifierKey::new("cyrene.cipher_def_down");
const PATRON_DOWN: ModifierKey = ModifierKey::new("cyrene.cipher_patron_def_down");

/// 祝福、换标与入场可能由不同的行动者执行，清理时按状态名覆盖全部来源。
fn clear(key: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: key.into(),
        target,
        from_any_source: true,
    }
}

/// 逐个敌人读取赛飞儿的实际标记，老主顾与普通敌人的减防互斥。
fn defense(target: Target) -> Effect {
    let switch = |old: ModifierKey, new: ModifierKey| {
        vec![when(
            not(has(new.name(), target)),
            vec![clear(old, target), apply(new.name(), target)],
        )]
    };
    Effect::Conditional {
        condition: has(PATRON.name(), target),
        then_effects: switch(REGULAR, PATRON_DOWN),
        else_effects: switch(PATRON_DOWN, REGULAR),
    }
}

/// 德谬歌授予祝福、赛飞儿完成换标或复活后，立即刷新全场减防，包括暂时不可选的敌人。
pub(crate) fn refresh_cipher() -> Effect {
    when(
        has(BLESSING.name(), Target::AllAllies),
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllIncludingUnselectable,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![defense(Target::ContextTarget)],
        }],
    )
}

/// 先给指定赛飞儿永久增伤，再按当前的老主顾分配减防。
pub(super) fn grant(target: Target) -> Vec<Effect> {
    vec![apply(BLESSING.name(), target), refresh_cipher()]
}

/// 以忆灵技一级数值乘成长倍率。六级时增伤 36%，老主顾减防 20%，其余敌人减防 12%。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    scale: f64,
    ciphers: impl Iterator<Item = usize>,
) -> Result<(), String> {
    let mut ciphers = ciphers.peekable();
    if ciphers.peek().is_none() {
        return Ok(());
    }
    for (key, property, base) in [
        (BLESSING, Property::DamageBonus, 0.18),
        (PATRON_DOWN, Property::DefenseReductionTaken, 0.10),
        (REGULAR, Property::DefenseReductionTaken, 0.06),
    ] {
        status(scene, key.name(), vec![(property, base * scale)], None)?;
    }
    for event in [BattleEvent::EnemyEntered, BattleEvent::EnemyPhaseChanged] {
        listen(
            scene,
            event,
            None,
            vec![when(
                has(BLESSING.name(), Target::AllAllies),
                vec![defense(Target::EventTarget)],
            )],
        );
    }
    let owner = scene.owner();
    let demiurge = scene.next_memosprite_id();
    let remove_aura = vec![
        clear(REGULAR, Target::EnemyAuraRecipients),
        clear(PATRON_DOWN, Target::EnemyAuraRecipients),
    ];
    for index in ciphers {
        let unit = scene.allies()[index].id;
        listen(
            scene,
            BattleEvent::Death,
            Some(unit),
            vec![when(
                not(has(BLESSING.name(), Target::AllAllies)),
                remove_aura.clone(),
            )],
        );
    }
    // 敌人原地复活也要按当前标记重算，复活不会再次派发入场事件。
    listen(scene, BattleEvent::Revive, None, vec![refresh_cipher()]);
    let mut expire = remove_aura;
    expire.push(clear(BLESSING, Target::ParticipantRoster));
    // 祝福随施放者退场消失。昔涟死亡时先于德谬歌解绑执行清理。
    listen(
        scene,
        BattleEvent::MemospriteExit,
        Some(demiurge),
        expire.clone(),
    );
    listen(scene, BattleEvent::Death, Some(owner), expire);
    Ok(())
}
