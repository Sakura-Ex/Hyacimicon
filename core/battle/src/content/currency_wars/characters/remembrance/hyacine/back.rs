//! 货币战争 S2 后台风堇。依据 4.8.0 的 GridFightBackBESkillConfig、
//! GridFightBackRoleRank 与 BattleEvent_GridFight_S2_Hyacine_00_Ability 及同名配置。
use super::*;
use base::{IcaTalent, HYACINE_SKILL};

const POINT: ModifierKey = ModifierKey::new("hyacine.back.point");
const RANK1: ModifierKey = ModifierKey::new("hyacine.back.rank1");
const RANK4: ModifierKey = ModifierKey::new("hyacine.back.rank4");

/// 后台战技和终结技按星级分组治疗，随后净化前台。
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

/// 安装常驻行迹、失血保护、全队倍率及限定前台的星魂效果。
fn passives(scene: &mut CharacterSetup<'_>, input: &CharacterBuild) -> Result<(), String> {
    let mut opening = vec![apply(POINT, Target::SelfUnit)];
    // 小伊卡动态继承主人的暴击率、暴击伤害和治疗加成。
    define(
        scene,
        POINT,
        vec![
            bonus(Property::Bonus(Attribute::CritRate), 1.),
            bonus(Property::Bonus(Attribute::HealingBonus), 0.25),
        ],
    )?;
    if input.eidolons >= 1 {
        define(scene, RANK1, vec![bonus(Property::MaxHpRatio, 0.5)])?;
        let front = each(
            TargetArea::RowIncludingUnselectable(BattleRow::Front),
            vec![apply(RANK1, Target::ContextTarget)],
        );
        opening.push(front.clone());
        scene.add_trigger(trigger(input, BattleEvent::MemospriteEnter, vec![front]));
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
            scene,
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
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening.clone());
    scene.add_triggers([trigger(input, BattleEvent::Revive, opening), lock]);
    let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
    let bonus = 0.03 * f64::from(ranks);
    scene.add_team_multiplier(bonus, bonus);
    // 4.8 的一、二、六魂均覆盖暂时不可选的前台与忆灵，事件条件直接检查阵位。
    let row = BattleRow::Front;
    base::eidolons(
        scene,
        input,
        Condition::EventSourceOnRow {
            row,
            roster_only: false,
        },
        Some(row),
        |effects| each(TargetArea::RowIncludingUnselectable(row), effects),
    )
}

/// 安装后台自动行动和常驻雨过天晴的小伊卡。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    i: usize,
) -> Result<(), String> {
    scene.scale_speed([1.6, 2., 2.4][i]);
    scene.set_actions(vec![action(input, i, false), action(input, i, true)]);
    scene.set_automatic();
    scene.set_auto_ultimate_priority(priority::AutoUltimate::Buff);
    passives(scene, input)?;
    let attack = base::ica_skill(input, [0.2, 0.25, 0.35][i]);
    base::install_ica(
        scene,
        input,
        attack,
        IcaTalent {
            // 5894、6021、6072 和 6164 只记录并恢复前台目标。晴天常驻。
            recovery_row: Some(BattleRow::Front),
            healing_below_half: None,
            extra_condition: None,
            heal_ratio: [0.02, 0.04, 0.08][i],
            heal_flat: [20., 40., 80.][i],
            cost: 0.04,
            damage_bonus: 0.5,
            stacks: 3,
            ticks: 2,
        },
    )
}
