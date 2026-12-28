//! 飞霄本体与货币战争形态共用的双人阵容和连击操作。
use crate::common::{close, state, unit};
use crate::support::lineup::{add_elements, build_at, next_decision, play_steps, quantum_scene};
use battle_core::{content::*, elements::Element, engine::BattleSession, model::*};
use ActionKind::Ultimate;
use BattleRow::Front;

pub(crate) const BASE: u32 = 1220;
pub(crate) const FEIXIAO: UnitId = UnitId(0);
const TEAMMATE: UnitId = UnitId(1);
pub(crate) const FIRST_ENEMY: UnitId = UnitId(2);
pub(crate) const SECOND_ENEMY: UnitId = UnitId(3);

/// 飞霄和固定队友占前两个位置，敌人按入场顺序连续编号。
pub(crate) fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = quantum_scene(
        vec![(unit(FEIXIAO, 100.), Front), (unit(TEAMMATE, 1.), row)],
        n,
    );
    add_elements(&mut s, &[Element::Wind]);
    s.ally_skill_points.initial = 3;
    s
}
pub(crate) fn install(mut s: Scenario, b: CharacterBuild, merit: u32) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(
        &[b],
        TeamBuild {
            feixiao_merit: merit,
            ..Default::default()
        },
    )
    .unwrap();
    s
}
pub(crate) fn build(id: u32, start: f64) -> CharacterBuild {
    build_at(FEIXIAO, id, Some(start))
}
pub(crate) fn charge(r: &BattleResult) -> f64 {
    state(r, FEIXIAO).ultimate_resource.unwrap()
}
pub(crate) fn launch(s: &Scenario) -> BattleSession<'_> {
    let mut session = BattleSession::new(s, 42).unwrap();
    let d = next_decision(&mut session);
    assert_eq!(d.point, battle_core::decision::DecisionPoint::Insert);
    let op = d
        .legal
        .into_iter()
        .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
        .unwrap();
    session.submit_targeted(d.id, op, FIRST_ENEMY).unwrap();
    session
}

pub(crate) fn combo(
    s: &Scenario,
    mut session: BattleSession<'_>,
    count: usize,
    blade: bool,
) -> BattleResult {
    let rule = &s.mechanics.combo_sequences[&FEIXIAO];
    let name = if blade { &rule.broken } else { &rule.intact };
    for i in 1..=count {
        let d = next_decision(&mut session);
        assert_eq!(d.point, battle_core::decision::DecisionPoint::SegmentTarget);
        assert_eq!(d.observation.segment_index, Some(i));
        assert_eq!(d.legal.len(), 2);
        assert!(d.legal.iter().all(|op| op.actor == 0));
        close(d.observation.now, 0.);
        let op = d
            .legal
            .iter()
            .find(|op| s.allies[0].actions[op.action].id == *name)
            .unwrap()
            .clone();
        if i == 1 {
            // 连击已锁定主目标，重复指定原目标和改选其他敌人都应被拒绝。
            for enemy in &s.waves[0] {
                assert_eq!(
                    session
                        .submit_targeted(d.id, op.clone(), enemy.id)
                        .unwrap_err(),
                    "sequence choices do not accept a primary target"
                );
            }
        }
        session.submit(d.id, Some(op)).unwrap();
    }
    let r = play_steps(s, session, &[]);
    assert_eq!(r.actions, 1);
    close(r.elapsed_av, 0.);
    r
}
