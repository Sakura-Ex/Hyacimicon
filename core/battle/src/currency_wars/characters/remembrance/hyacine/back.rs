//! BattleEvent_GridFight_S2_Hyacine_00_Ability 与同名 Config 的 SkillParam 映射。
use super::*;
use base::{Back, HYACINE_SKILL};

const POINT: &str = "hyacine.back.point";
const RANK4: &str = "hyacine.back.rank4";

fn action(input: &CharacterBuild, i: usize, ultimate: bool) -> Action {
    let (id, kind, ratio, flat, ica_ratio, ica_flat) = if ultimate {
        (
            HYACINE_ULTIMATE,
            ActionKind::Ultimate,
            [0.10, 0.14, 0.18][i],
            [100., 140., 180.][i],
            [0.12, 0.168, 0.216][i],
            [240., 336., 432.][i],
        )
    } else {
        (
            HYACINE_SKILL,
            ActionKind::Skill,
            [0.08, 0.112, 0.144][i],
            [160., 224., 288.][i],
            [0.10, 0.14, 0.18][i],
            [200., 280., 360.][i],
        )
    };
    let heal = |ratio, flat, target| Effect::Heal {
        scale: Scale::MaxHp,
        ratio,
        flat,
        target,
    };
    let front = TargetArea::Row(BattleRow::Front);
    Action {
        id: id.into(),
        kind,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: if ultimate { 140. } else { 0. },
        // Skill02 的 ModifySPNew 取 Skill03 参数 5。Skill02 参数 5 用于后台速度。
        energy_gain: if ultimate { 5. } else { 30. },
        effects: vec![
            Effect::SummonMemosprite {
                id: format!("{}/ica", input.owner),
            },
            each(
                front,
                vec![when(
                    vec![other_than_ica(Target::ContextTarget)],
                    vec![heal(ratio, flat, Target::ContextTarget)],
                )],
            ),
            heal(ica_ratio, ica_flat, Target::OwnedMemosprite),
            each(
                front,
                vec![Effect::Dispel {
                    kind: StatusKind::Debuff,
                    count: Some(1),
                    target: Target::ContextTarget,
                }],
            ),
        ],
    }
}

fn passives(m: &mut Mechanics, input: &CharacterBuild) -> Result<(), String> {
    let mut opening = vec![apply(POINT, Target::SelfUnit)];
    // 小伊卡动态继承主人的暴击率、暴击伤害和治疗加成。
    define(
        m,
        POINT,
        vec![
            bonus(Property::Bonus(Attribute::CritRate), 1.),
            bonus(Property::Bonus(Attribute::HealingBonus), 0.25),
        ],
    )?;
    if input.eidolons >= 1 {
        let id = "hyacine.back.rank1";
        define(m, id, vec![bonus(Property::MaxHpRatio, 0.5)])?;
        let front = each(
            TargetArea::Row(BattleRow::Front),
            vec![apply(id, Target::ContextTarget)],
        );
        opening.push(front.clone());
        m.triggers
            .push(trigger(input, BattleEvent::MemospriteEnter, vec![front]));
    }
    if input.eidolons >= 4 {
        let speed = Expr::Attribute {
            stat: Attribute::Speed,
            read: Read::Basic,
        };
        let steps = Expr::Floor {
            value: Expr::Maximum {
                left: n(0.).into(),
                right: add(speed, n(-200.)).into(),
            }
            .into(),
        };
        define(
            m,
            RANK4,
            vec![PropertyChange {
                property: Property::Conversion {
                    target: Attribute::CritDamage,
                    layer: Layer::Extra,
                },
                value: product(steps, 0.02),
            }],
        )?;
        opening.push(apply(RANK4, Target::SelfUnit));
    }
    let mut lock = trigger(
        input,
        BattleEvent::HpLost,
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );
    lock.subject = Some(input.owner.clone());
    m.triggers.extend([
        trigger(input, BattleEvent::BattleStart, opening.clone()),
        trigger(input, BattleEvent::Revive, opening),
        lock,
    ]);
    let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
    for panel in &mut m.currency_wars {
        panel.independent_multiplier += 0.03 * f64::from(ranks);
    }
    base::eidolons(m, input, true)
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    input: &CharacterBuild,
    i: usize,
) -> Result<(), String> {
    let unit = &mut scene.allies[index];
    let stage = [1.6, 2., 2.4][i];
    unit.stats.speed *= stage;
    unit.actions = vec![action(input, i, false), action(input, i, true)];
    let m = &mut *scene.mechanics;
    *m.base_speed
        .get_mut(&input.owner)
        .ok_or("missing Hyacine base speed")? *= stage;
    m.automatic_allies.insert(input.owner.clone());
    passives(m, input)?;
    let clear = if input.eidolons >= 6 { 0.12 } else { 0.5 };
    let attack = base::ica_skill(input, [0.2, 0.25, 0.35][i], clear);
    base::install_ica(scene, index, input, attack, 0.5)?;
    // 后台风堇召出的忆灵占前台格，强度按小伊卡自己的阵位读取。
    let sprite = scene
        .mechanics
        .memosprites
        .iter_mut()
        .find(|sprite| sprite.owner == input.owner)
        .ok_or("missing backline Hyacine memosprite")?;
    let panel = sprite
        .currency_wars
        .as_mut()
        .ok_or("missing Ica currency wars panel")?;
    panel.row = BattleRow::Front;
    base::common(
        scene.mechanics,
        input,
        Some(Back {
            heal_ratio: [0.02, 0.04, 0.08][i],
            heal_flat: [20., 40., 80.][i],
            cost: 0.04,
            damage_bonus: 0.5,
            stacks: 3,
            ticks: 2,
        }),
    )
}
