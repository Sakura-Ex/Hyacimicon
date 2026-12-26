//! 那刻夏的前台赋能、魔术技巧和专属奇美拉。
use crate::{
    content::characters::{
        erudition::anaxa::{install_with, SKILL},
        n,
        support::{change, grant, revoke, when},
    },
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    modifiers::{ModifierDefinition, Property, StackMode},
};

const MAGIC: VariableKey = VariableKey::new(0, "anaxa.magic_layers");
const CASTS: VariableKey = VariableKey::new(1, "anaxa.skill_count");
const CRIT: ModifierKey = ModifierKey::new("anaxa.s2.crit_damage");
const AURA: ModifierKey = ModifierKey::new("anaxa.s2.team_damage");

/// 把已启用的奇美拉加成写入队伍面板。仅那刻夏的前台形态获得额外的个人战技增幅。
pub(crate) fn install_chimera(
    panels: &mut [CurrencyWarsPanel],
    slots: &[Option<&CharacterBuild>],
    stars: u8,
) -> Result<(), String> {
    let (team, personal) = match stars {
        0 => return Ok(()),
        1 => (0.16, 0.2),
        2 => (0.32, 0.4),
        3 => (0.48, 0.8),
        _ => return Err("Anaxa chimera 510 requires 0 to 3 stars".into()),
    };
    if panels.is_empty() {
        return Err("Anaxa chimera 510 requires currency wars panels".into());
    }
    for (panel, slot) in panels.iter_mut().zip(slots) {
        panel.basic_bonus += team;
        panel.skill_bonus += team;
        if slot.is_some_and(|b| b.id == 140502) {
            panel.skill_bonus += personal;
        }
    }
    Ok(())
}

/// 按星级设置前台强度、连击率和增益，并恢复此前积攒的魔术技巧。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (power, ratio, crit, bonus, combo) = match b.stars {
        1 => (100., 0.7, 0.6, 0.3, 0.05),
        2 => (160., 0.875, 1., 0.4, 0.10),
        3 => (220., 1.26, 1.4, 0.5, 0.15),
        4 => (280., 1.96, 1.8, 0.6, 0.20),
        _ => return Err("Anaxa requires 1 to 4 stars".into()),
    };
    scene.set_panel_base(Some(power), None, 0.5, 0.)?;
    scene.set_value(CURRENCY_WARS_BASE_COMBO_RATE.into(), combo);
    install_with(scene, b, team)?;
    for element in Element::ALL {
        scene.prepare_element(element);
    }
    scene.set_variable(MAGIC, f64::from(team.input.anaxa_magic_layers))?;
    scene.set_variable(CASTS, 0.)?;
    let owner = scene.owner();
    for (event, effects) in [
        (BattleEvent::BeforeSkillUse, count_skill()),
        (BattleEvent::AfterAttack, vec![pursued(ratio)]),
    ] {
        scene.add_trigger(Trigger {
            subject: Some(owner.into()),
            action: Some(SKILL.into()),
            ..Trigger::new(owner, event, effects)
        });
    }
    install_bonuses(scene, crit, bonus)
}

/// 每两次战技增加一层，额外战技也参与计数。新层数立即用于本次攻击后的附加伤害。
fn count_skill() -> Vec<Effect> {
    let increment = |key: VariableKey| {
        key.set(Expr::Add {
            left: key.read().into(),
            right: n(1.).into(),
        })
    };
    vec![
        increment(CASTS),
        when(
            Condition::Compare {
                left: CASTS.read(),
                comparison: Comparison::GreaterEqual,
                right: n(2.),
            },
            vec![CASTS.set(n(0.)), increment(MAGIC)],
        ),
    ]
}

/// 每五层独立抽取一名本次命中的存活敌人和一种属性，附加伤害不触发新的命中。
fn pursued(ratio: f64) -> Effect {
    Effect::Repeat {
        count: Expr::Floor {
            value: Expr::Divide {
                left: MAGIC.read().into(),
                right: n(5.).into(),
            }
            .into(),
        },
        effects: vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AttackTargets,
                order: TargetOrder::Random,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![Effect::AdditionalDamage {
                from_context: false,
                scale: Scale::Attack,
                ratio: n(ratio),
                flat: n(0.),
                element: DamageElement::RandomAll,
                attack_type: AttackType::Pursued,
                can_crit: true,
                target: Target::ContextTarget,
                counts_as_hit: false,
            }],
        }],
    }
}

fn install_bonuses(scene: &mut CharacterSetup<'_>, crit: f64, bonus: f64) -> Result<(), String> {
    for (key, properties) in [
        (CRIT, vec![change(Property::CritDamage, crit)]),
        (
            AURA,
            vec![
                change(Property::DamageBonus, bonus),
                change(Property::ExcludeFromInheritance, 1.),
            ],
        ),
    ] {
        scene.register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                properties,
                lifetime: None,
            },
            None,
        )?;
    }
    let owner = scene.owner();
    let buffs = vec![
        grant(CRIT, Target::SelfUnit),
        grant(AURA, Target::TeamAuraRecipients),
    ];
    scene.add_opening(priority::EnterBattle::CharacterBuff, buffs.clone());
    scene.add_trigger(Trigger::new(owner, BattleEvent::Revive, buffs));
    scene.add_trigger(Trigger::new(
        owner,
        BattleEvent::MemospriteEnter,
        vec![grant(AURA, Target::TeamAuraRecipients)],
    ));
    scene.add_trigger(Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(owner, BattleEvent::Death, vec![revoke(CRIT), revoke(AURA)])
    });
    Ok(())
}
