use battle_core::model::{
    BattlePosition, BattleRow, CharacterBuild, Mechanics, Scenario, SvarogBuild, TeamBuild,
    TwinDragonsBuild,
};
use run_core::{
    FRONT_SLOTS,
    session::{BattleMember, BattleStart, MatchSession},
};
pub trait BattleStartExt {
    /// 从运营星级的有效面板预览当场星级和试用配置。正式安装仍传原模板。
    fn prepare_lineup(
        &self,
        game: &MatchSession,
        scene: &Scenario,
    ) -> Result<(Scenario, Vec<CharacterBuild>), String>;
    /// allies 按 field 跳过空格后的顺序提供。沿用已有面板和战斗端试用技能等级。
    fn install_lineup(&self, game: &MatchSession, scene: &mut Scenario) -> Result<(), String>;
    /// 传入签发本次尝试的会话，按运营实例补充已确认的培养配置。
    /// 显式站位须与跳过空格后的场格顺序一致。整队参数由战斗端解释。
    /// 阵容身份、星级和场格来自本次运营局面。失败时原场景保持不变。
    fn install_lineup_with(
        &self,
        game: &MatchSession,
        scene: &mut Scenario,
        team: TeamBuild,
        configure: impl FnMut(run_core::UnitId, &mut CharacterBuild),
    ) -> Result<(), String>;
    /// 从未计装备的面板安装。每件装备按实际受益者调用一次，保留原实例及穿戴者。
    fn install_lineup_with_equipment(
        &self,
        game: &MatchSession,
        scene: &mut Scenario,
        team: TeamBuild,
        configure: impl FnMut(run_core::UnitId, &mut CharacterBuild),
        equip: impl FnMut(&mut Scenario, usize, run_core::Equipment) -> Result<(), String>,
    ) -> Result<(), String>;
    /// 按 allies 顺序传入场格下标。重用场景时覆盖上次的倍率与开场效果。
    fn apply_to(
        &self,
        game: &MatchSession,
        mechanics: &mut Mechanics,
        fields: &[usize],
    ) -> Result<(), String>;
}
impl BattleStartExt for BattleStart {
    fn prepare_lineup(
        &self,
        game: &MatchSession,
        scene: &Scenario,
    ) -> Result<(Scenario, Vec<CharacterBuild>), String> {
        let roster = game.battle_roster(self.id)?;
        prepare(self, game, scene, &roster.members, |_, _| {})
    }

    fn install_lineup(&self, game: &MatchSession, scene: &mut Scenario) -> Result<(), String> {
        self.install_lineup_with(game, scene, TeamBuild::default(), |_, _| {})
    }

    fn install_lineup_with(
        &self,
        game: &MatchSession,
        scene: &mut Scenario,
        team: TeamBuild,
        configure: impl FnMut(run_core::UnitId, &mut CharacterBuild),
    ) -> Result<(), String> {
        // 常规入口沿用调用方提供的有效面板。需要从装备定义构造效果时用下方入口。
        self.install_lineup_with_equipment(game, scene, team, configure, |_, _, _| Ok(()))
    }

    fn install_lineup_with_equipment(
        &self,
        game: &MatchSession,
        scene: &mut Scenario,
        mut team: TeamBuild,
        configure: impl FnMut(run_core::UnitId, &mut CharacterBuild),
        mut equip: impl FnMut(&mut Scenario, usize, run_core::Equipment) -> Result<(), String>,
    ) -> Result<(), String> {
        let roster = game.battle_roster(self.id)?;
        let members = &roster.members;
        let (mut prepared, lineup) = prepare(self, game, scene, members, configure)?;
        merge_svarog(&roster.svarog, &mut team.svarog)?;
        team.trait_status = roster.traits;
        // 取本次开场升星后的星级。固有和额外羁绊重合时同一成员只计一次。
        let run = game.run();
        team.trailblaze_stars = team
            .trait_status
            .iter()
            .find(|t| t.id == Some(100502) && t.active_threshold > 0)
            .map(|_| {
                members
                    .iter()
                    .zip(&lineup)
                    .filter(|(member, _)| {
                        let character = run.unit(member.unit).character;
                        run.catalog()
                            .get(character)
                            .innate_traits
                            .iter()
                            .chain(run.extra_traits(character))
                            .any(|&id| run.catalog().trait_definition(id).s2_id == Some(100502))
                    })
                    .map(|(_, build)| u32::from(build.stars))
                    .sum()
            });
        team.phainon_flame = roster.phainon_flame;
        team.level_base_attack = f64::from(self.level_base_attack);
        team.imbibitor_lunae = roster.imbibitor_paths;
        team.twin_dragons = if let Some((moon, companion)) = roster.twin_dragons {
            let owner = |id| {
                members
                    .iter()
                    .position(|m| m.unit == id)
                    .map(|i| lineup[i].owner.clone())
                    .ok_or("missing Twin Dragons field member")
            };
            Some(TwinDragonsBuild {
                imbibitor: owner(moon)?,
                companion: owner(companion)?,
                level_base_attack: team.level_base_attack,
            })
        } else {
            None
        };
        prepared.install_lineup_with_equipment(&lineup, team, |battle, index, original| {
            for &item in &members[original].equipment {
                equip(battle, index, item)?;
            }
            Ok(())
        })?;
        *scene = prepared;
        Ok(())
    }

    fn apply_to(
        &self,
        game: &MatchSession,
        mechanics: &mut Mechanics,
        fields: &[usize],
    ) -> Result<(), String> {
        game.require_attempt(self.id)
            .map_err(|_| "stale battle attempt")?;
        mechanics.ally_positions.clear();
        mechanics
            .ally_positions
            .extend(fields.iter().copied().map(position));
        for (panel, pos) in mechanics
            .currency_wars
            .iter_mut()
            .zip(&mechanics.ally_positions)
        {
            if let BattlePosition::Line { row, .. } = pos {
                panel.row = *row;
            }
        }
        self.front_damage
            .write_for_fields(&mut mechanics.ally_damage_percent, fields.iter().copied());
        mechanics.opening_enemy_hp_loss_percent = self.opening_enemy_loss;
        let shields = &mut mechanics.opening_ally_shield_percent;
        shields.clear();
        if self.opening_front_shield > 0 {
            shields.extend(fields.iter().map(|&i| {
                if i < FRONT_SLOTS {
                    self.opening_front_shield
                } else {
                    0
                }
            }));
        }
        Ok(())
    }
}

fn prepare(
    start: &BattleStart,
    game: &MatchSession,
    scene: &Scenario,
    members: &[BattleMember],
    mut configure: impl FnMut(run_core::UnitId, &mut CharacterBuild),
) -> Result<(Scenario, Vec<CharacterBuild>), String> {
    if members.is_empty() || members.len() != scene.allies.len() {
        return Err("expected one ally per occupied field and a nonempty lineup".into());
    }
    let fields: Vec<_> = members.iter().map(|m| m.field).collect();
    let mut lineup = Vec::with_capacity(members.len());
    for (index, (member, ally)) in members.iter().zip(&scene.allies).enumerate() {
        let mut build = CharacterBuild::new(&ally.id, member.role);
        build.stars = member.stars;
        if let Some(panel) = scene.mechanics.currency_wars.get(index) {
            build.eidolons = panel.eidolons;
        }
        lineup.push(build);
    }
    let expected = fields.iter().copied().map(position);
    let positions = &scene.mechanics.ally_positions;
    if !positions.is_empty() && positions.iter().copied().ne(expected) {
        return Err("ally positions must follow occupied field order".into());
    }
    // 站位、开场效果与装备一起回滚，失败时保留调用方的原始面板。
    let mut prepared = scene.clone();
    start.apply_to(game, &mut prepared.mechanics, &fields)?;
    let weakening = game.run().silver_wolf_weakening(game.route().current().id);
    if weakening != 0 {
        let factor = 1.0 - f64::from(weakening) / 100.0;
        for enemy in prepared.waves.iter_mut().flatten() {
            enemy.stats.max_hp *= factor;
            enemy.initial_hp *= factor;
            enemy.stats.independent_multiplier *= factor;
            enemy.stats.speed *= factor;
            if let Some(speed) = prepared.mechanics.base_speed.get_mut(&enemy.id) {
                *speed *= factor;
            }
            if let Some(phases) = prepared.mechanics.enemy_phases.get_mut(&enemy.id) {
                for phase in phases {
                    phase.max_hp *= factor;
                }
            }
        }
    }
    // 战斗层在羁绊列表为空时沿用模板，运营空列表表示本次没有羁绊。
    prepared.mechanics.trait_status.clear();
    prepared.apply_soulglad(&mut lineup, start.seed)?;
    for ((member, build), ally) in members.iter().zip(&mut lineup).zip(&prepared.allies) {
        let stars = build.stars;
        configure(member.unit, build);
        build
            .silver_wolf_console
            .clone_from(&member.silver_wolf_console);
        build.extra_height = build
            .extra_height
            .checked_add(member.extra_height)
            .ok_or("height overflow")?;
        build.equipment_ids = member
            .equipment
            .iter()
            .map(|item| item.definition_id)
            .collect();
        if build.owner != ally.id || build.id != member.role || build.stars != stars {
            return Err(format!(
                "cannot override field {} identity or stars",
                member.field
            ));
        }
    }
    Ok((prepared, lineup))
}

fn position(field: usize) -> BattlePosition {
    let (row, slot) = if field < FRONT_SLOTS {
        (BattleRow::Front, field)
    } else {
        (BattleRow::Back, field - FRONT_SLOTS)
    };
    BattlePosition::Line { row, slot }
}

fn merge_svarog(selected: &[u32], build: &mut SvarogBuild) -> Result<(), String> {
    if selected.is_empty() {
        return Ok(());
    }
    build.validate()?;
    // 手填配置和运营记录会重叠。每次选择抵消一条手填记录，保留两边较多的次数。
    let mut unmatched = build.enhancements.clone();
    for &id in selected {
        if let Some(index) = unmatched.iter().position(|&manual| manual == id) {
            unmatched.swap_remove(index);
        } else {
            build.enhancements.push(id);
        }
    }
    build.validate()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svarog_matches_overlapping_selections_one_for_one() {
        for (manual, selected) in [(3, 1), (1, 3), (2, 2), (0, 2)] {
            let mut build = SvarogBuild {
                enhancements: vec![4001; manual],
            };
            build.enhancements.push(1001);
            let mut choices = vec![1001];
            choices.extend(vec![4001; selected]);
            merge_svarog(&choices, &mut build).unwrap();
            assert_eq!(
                build.enhancements.iter().filter(|&&id| id == 4001).count(),
                manual.max(selected)
            );
            assert_eq!(
                build.enhancements.iter().filter(|&&id| id == 1001).count(),
                1
            );
        }
        let mut invalid = SvarogBuild {
            enhancements: vec![1001, 1001],
        };
        assert!(merge_svarog(&[1001], &mut invalid).is_err());
    }
}
