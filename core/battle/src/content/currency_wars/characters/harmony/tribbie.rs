//! 货币战争 S2 缇宝（140302）。依据 4.8.0 1d1c113d0 的 GridFightRoleStar、
//! GridFightFrontSkill、GridFightBackBESkillConfig 和前后台 Tribbie 行为脚本。
use crate::{
    content::characters::{
        harmony::tribbie::{add, base_rules, common, count, hit, RankFour, FOLLOW, ULT},
        n, set, var,
    },
    content::currency_wars::height,
    content::prelude::*,
    expression::Expression as Expr,
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, PropertyChange, StackMode},
};

const PARTS: VariableKey = VariableKey::new(0, "tribbie.parts");
const DAMAGE: ModifierKey = ModifierKey::new("tribbie.back.damage");

/// 每次获得零件都按当前星级截断。
fn gain(amount: f64, cap: f64) -> Effect {
    set(
        PARTS.name(),
        Expr::Minimum {
            left: n(cap).into(),
            right: add(var(PARTS.name()), amount).into(),
        },
    )
}

/// 安装时由 CharacterSetup 绑定当前缇宝为监听者。
fn trigger(event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger::new(String::new(), event, effects)
}

/// 后台终结技按 OnlyBuff 排序，追击结束后叠加常驻增伤。
fn back_passives(scene: &mut CharacterSetup<'_>, input: &CharacterBuild) -> Result<(), String> {
    scene.set_automatic();
    scene.set_auto_ultimate_priority(priority::AutoUltimate::Buff);
    // GridFightBackRoleRank 03、05 各给全队 2%，给自己额外 5%。
    let ranks = f64::from(u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5));
    scene.add_team_multiplier(ranks * 0.07, ranks * 0.02);
    scene
        .register_modifier(
            DAMAGE.name(),
            ModifierDefinition {
                properties: vec![PropertyChange {
                    property: Property::DamageBonus,
                    value: n(0.72),
                }],
                stack_mode: StackMode::AddBySource,
                max_stacks: 3,
                lifetime: None,
            },
            None,
        )
        .map_err(|id| format!("conflicting Tribbie modifier {id}"))?;
    let mut buff = trigger(
        BattleEvent::ActionEnd,
        vec![Effect::AddModifier {
            id: DAMAGE.into(),
            target: Target::SelfUnit,
            stacks: n(1.),
        }],
    );
    buff.subject = Some(scene.owner().into());
    buff.action = Some(FOLLOW.into());
    let mut lock = trigger(
        BattleEvent::HpLost,
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );
    lock.subject = Some(scene.owner().into());
    scene.add_triggers([buff, lock]);
    Ok(())
}

/// 前台天赋保留技能等级，后台由星级表直接指定追击和火箭倍率。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    if input.initial_energy.is_none() && scene.unit().initial_energy == 0. {
        scene.set_initial_energy(match scene.row() {
            BattleRow::Front => 60.,
            BattleRow::Back => 90.,
        });
    }
    let i = usize::from(input.stars - 1);
    let back = scene.row() == BattleRow::Back;
    let base_strength = [175., 245., 400.][i];
    scene
        .set_panel_base(Some(base_strength), Some(base_strength), 0.5, 0.)
        .map_err(|_| "missing Tribbie panel")?;

    let mut rules = base_rules(input);
    // S2 前台战技去掉四魂子状态，后台由常驻光环覆盖全队。
    rules.rank_four = if back { RankFour::Aura } else { RankFour::None };
    rules.attack_row = Some(BattleRow::Front);
    rules.penetration = [0.24, 0.30, 0.45][i];
    rules.skill_extra.push(PropertyChange {
        property: Property::CurrencyWars(CurrencyWarsProperty::LuckyHitDamage),
        value: n([0.15, 0.30, 0.60][i] + 0.15 * height(scene.trait_status(), input)?),
    });
    let base = [0.09, 0.1125, 0.162][i];
    let missile = if back {
        back_passives(scene, input)?;
        rules.durations = None;
        rules.hp_conversion = None;
        rules.follow_bonus = false;
        rules.attack_energy = Some(add(count(), 2.));
        rules.ultimate_ratio = [0.30, 0.375, 0.54][i];
        rules.vulnerability = 0.30;
        rules.additional_ratio = [0.12, 0.15, 0.216][i];
        rules.follow_ratio = base * 2.;
        rules.follow_ratio
    } else {
        // 共用天赋已含等级和五魂，独立的 SkillPC01 固定一级。
        rules.follow_ratio *= [1., 1.25, 1.8][i];
        base
    };
    let cap = [18., 24., 30.][i];
    scene.set_variable(PARTS, [8., 12., 16.][i])?;
    scene.add_trigger(trigger(
        BattleEvent::AfterAttack,
        vec![Effect::Conditional {
            condition: Condition::EventSourceInTeam,
            then_effects: vec![gain(1., cap)],
            else_effects: vec![],
        }],
    ));
    // OnListenAfterSkillUse 在终结技攻击结算后补件，六魂追击出队时读取新库存。
    let mut replenish = trigger(BattleEvent::ActionEnd, vec![gain([12., 16., 20.][i], cap)]);
    replenish.subject = Some(scene.owner().into());
    replenish.action = Some(ULT.into());
    scene.add_trigger(replenish);
    // MissileBarrage 在群攻前填好 MissileTargets，每两枚零件一发，余数一并消耗。
    rules.follow_override = Some(vec![
        Effect::PreselectedVolley {
            count: Expr::Floor {
                value: Expr::Multiply {
                    left: var(PARTS.name()).into(),
                    right: n(0.5).into(),
                }
                .into(),
            },
            opening: hit(
                input,
                Target::AllEnemies,
                rules.follow_ratio,
                5.,
                AttackType::Insert,
            ),
            effects: hit(
                input,
                Target::ContextTarget,
                missile,
                0.,
                AttackType::Insert,
            ),
        },
        set(PARTS.name(), n(0.)),
    ]);
    common(scene, input, team, rules)
}
