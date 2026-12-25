//! 4.7 S2 飞霄 122002。GridFightFrontSkill 03、04、08、09、99 与 SkillPC01。
//! 星级赠送仅用于勋阶计算，持久战勋始终记录实际终结技次数。
use crate::{
    content::characters::{
        attack_damage,
        hunt::feixiao::{self as base, add, branch, compare, times},
        n, set, var,
    },
    content::prelude::*,
    elements::Element::Wind,
    expression::{Expression as E, TargetContextField},
};

/// 运营层跨战保存的实际战勋，星级赠送仅参与本场计算。
const MERIT: &str = "feixiao/merit";

/// 执旗和飞骑仅攻击相邻敌人，云麾和天将覆盖所有其他敌人。
fn spread(b: &CharacterBuild, rank: E, ratio: E, stance: f64) -> Effect {
    let mut hits = vec![attack_damage(
        Wind,
        Target::ContextTarget,
        AttackType::Ultimate,
        base::scaled(ratio),
    )];
    if let Some(break_damage) = b.break_damage {
        let drain = |efficiency| Effect::ElementalToughness {
            amount: stance,
            element: Wind,
            ignore_weakness: 1.,
            efficiency,
            super_break: None,
            break_damage,
            target: Target::ContextTarget,
        };
        hits.push(branch(
            Condition::ToughnessBroken {
                target: Target::ContextTarget,
            },
            vec![drain(0.)],
            vec![drain(1.)],
        ));
    }
    let others = branch(
        compare(
            E::TargetContext {
                field: TargetContextField::IsPrimary,
            },
            Comparison::Equal,
            0.,
        ),
        hits.clone(),
        vec![],
    );
    let area = |area, effects| Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    };
    branch(
        compare(rank, Comparison::GreaterEqual, 60.),
        vec![area(TargetArea::All, vec![others])],
        vec![area(TargetArea::Splash, hits)],
    )
}

/// 施放前按实际战勋加星级赠送选择段数，天将每多两点为每段和尾击增加一次倍率。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (front, scale, gift, step) = match b.stars {
        1 => (150., 1., 0., 0.02),
        2 => (240., 1.1, 10., 0.03),
        3 => (330., 1.2, 30., 0.04),
        _ => return Err("Feixiao requires 1 to 3 stars".into()),
    };
    // GridFightRoleStar 的全伤修正为 25%，GridFightRankAttachment 无额外星魂修正。
    scene.set_panel_base(Some(front), None, 0.25, 0.)?;
    scene.set_value(MERIT.into(), f64::from(team.input.feixiao_merit));
    let rank = add(var(MERIT), n(gift));
    let at = |v| compare(rank.clone(), Comparison::GreaterEqual, v);
    let segments = |n_segments| set(base::LEFT, n(n_segments));
    let opening = vec![branch(
        at(120.),
        vec![segments(15.)],
        vec![branch(at(20.), vec![segments(9.)], vec![])],
    )];
    let excess = E::Maximum {
        left: add(rank.clone(), n(-120.)).into(),
        right: n(0.).into(),
    };
    let extra = times(
        E::Floor {
            value: times(excess, n(0.5)).into(),
        },
        n(step),
    );
    let ratio = add(n(0.6 * scale), extra.clone());
    let mut skills = base::Skills::new(b);
    // 后台攻击整点计入，前台保留本体的半点、二魂和溢出处理。
    skills.charge = branch(
        Condition::EventSourceOnRow {
            row: BattleRow::Back,
            roster_only: false,
        },
        base::full(),
        vec![skills.charge],
    );

    // 战勋在每次施放后变化。段数、扩散目标和超额加成保留对战斗变量的引用。
    let ultimate = &mut skills.ultimate;
    let boost = |value: &E| add(times(value.clone(), n(scale)), extra.clone());
    ultimate.matched = boost(&ultimate.matched);
    ultimate.unmatched = boost(&ultimate.unmatched);
    ultimate.finisher = boost(&ultimate.finisher);
    ultimate.opening.extend(opening);
    ultimate
        .after_choice
        .push(spread(b, rank.clone(), ratio.clone(), 5. / 3.));
    ultimate.after_finisher.push(spread(b, rank, ratio, 10.));
    ultimate.cleanup.push(set(
        MERIT,
        E::Minimum {
            left: add(var(MERIT), n(1.)).into(),
            right: n(f64::from(u32::MAX)).into(),
        },
    ));
    skills.install(scene)
}
