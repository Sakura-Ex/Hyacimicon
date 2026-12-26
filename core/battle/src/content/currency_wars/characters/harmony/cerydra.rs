//! 刻律德菈的赛季面板、后台自动授勋与原生连击成员的普攻奇袭。
use crate::{
    content::characters::{
        harmony::cerydra::{
            install_with,
            parameters::{season, Season, BACK_E3_AMP, BACK_E4_DAMAGE, BACK_E5_AMP},
            skill_effects, MERIT, SKILL,
        },
        support::{change, grant},
    },
    content::{currency_wars::height, prelude::*},
    mechanics::attributes::Attribute,
    modifiers::{ModifierDefinition, Property, StackMode},
};

const PASSIVE: ModifierKey = ModifierKey::new("cerydra.back.passive");

/// 组装时确定的赛季增益和可触发普攻奇袭的队员实例。
pub(crate) struct S2 {
    pub(crate) combo: Vec<UnitId>,
    pub(crate) crit: f64,
    pub(crate) pen: f64,
    pub(crate) attack: f64,
    pub(crate) additional: f64,
    pub(crate) merit_crit: f64,
}

/// 按前台槽位、队员权重和当前军功归属选择后台战技目标。
fn targeting(scene: &mut CharacterSetup<'_>, team: &Team) {
    let grid = scene
        .trait_status()
        .iter()
        .any(|t| t.id == Some(200402) && t.active_threshold > 0);
    let power = |id| {
        team.input
            .scores
            .get(&id)
            .map_or(0., |s| s.carry_weight.max(0.))
    };
    let total: f64 = scene.participants().map(|(_, u)| power(u.id)).sum();
    let weights = scene
        .participants()
        .filter(|(i, _)| scene.line_row(*i) == Some(BattleRow::Front))
        .map(|(i, u)| {
            let share = if total > 0. { power(u.id) / total } else { 0. };
            let mut score = 1000. * (60. + 40. * share);
            if team.form_ids.get(&u.id) == Some(&141302) {
                score *= 0.5;
            }
            if grid && scene.line_slot(i) == Some(0) {
                score += 1_000_000.;
            }
            (u.id, score)
        })
        .collect();
    scene.target_other_character(SKILL, true);
    scene.set_ally_target(SKILL.name(), Some(weights));
    scene.ally_score_modifier(SKILL, MERIT, 0.1, 1.);
}

/// 登记后台行动速度、星魂增益和自动战技。
fn install_back(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    params: &Season,
) -> Result<(), String> {
    scene.set_automatic();
    scene.scale_speed(params.speed);
    let amp = BACK_E3_AMP * f64::from(u8::from(b.eidolons >= 3))
        + BACK_E5_AMP * f64::from(u8::from(b.eidolons >= 5));
    scene.add_team_multiplier(amp, amp);
    if b.eidolons >= 4 {
        scene.add_team_damage_bonus(BACK_E4_DAMAGE);
    }
    scene.register_modifier(
        PASSIVE.name(),
        ModifierDefinition {
            properties: vec![
                change(Property::Bonus(Attribute::CritRate), 1.),
                change(Property::CritDamage, params.self_crit),
            ],
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
        },
        None,
    )?;
    scene.add_opening(
        priority::EnterBattle::CharacterBuff,
        vec![grant(PASSIVE, Target::SelfUnit)],
    );
    scene.set_actions(vec![Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        energy_cost: 0.,
        energy_gain: 0.,
        sp_cost: 0,
        sp_gain: 0,
        effects: skill_effects(b, true),
    }]);
    targeting(scene, team);
    Ok(())
}

/// 按一至四星写入面板和连击率。仅后台启用赛季战技和普攻奇袭。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    if !(1..=4).contains(&b.stars) {
        return Err("Cerydra requires 1 to 4 stars".into());
    }
    let i = usize::from(b.stars - 1);
    let params = season(i);
    let power = params.power;
    scene.set_panel_base(Some(power), Some(power), 0.5, 0.)?;
    scene.set_value(CURRENCY_WARS_BASE_COMBO_RATE.into(), params.combo_rate);
    if scene.row() == BattleRow::Front {
        return install_with(scene, b, team, None);
    }
    let layers = height(scene.trait_status(), b)?;
    let combo = team
        .form_ids
        .iter()
        .filter_map(|(&unit, &form)| {
            matches!(
                form,
                121102 | 121202 | 121502 | 131302 | 140202 | 140502 | 141202
            )
            .then_some(unit)
        })
        .collect();
    let s2 = S2 {
        combo,
        crit: params.crit,
        pen: params.pen,
        attack: params.attack,
        additional: params.additional,
        merit_crit: params.merit_crit * (1. + layers),
    };
    install_with(scene, b, team, Some(s2))?;
    install_back(scene, b, team, &params)
}
