use battle_core::model::{
    BattlePosition, BattleResult, BattleRow, CharacterBuild, Mechanics, Outcome, Scenario,
    SvarogBuild, TeamBuild, TwinDragonsBuild,
};
use run_core::{
    CrystalDrop, FRONT_SLOTS, NodeResult, NodeSettlement,
    route::{FinishNodeError, RouteChange},
    session::{BattleCounters, BattleMember, BattleStart, MatchSession},
};
pub trait BattleStartExt {
    /// 从运营星级的有效面板预览当场星级和试用配置。猫咪神偷的全队幸运一击率
    /// 由组装时的花园提供，正式安装仍传未加这项增益的原模板。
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
    /// 每件结算后核对运营确定的阵容、羁绊和普通装备件数。越权修改会中止组装并保留原场景。
    fn install_lineup_with_equipment(
        &self,
        game: &MatchSession,
        scene: &mut Scenario,
        team: TeamBuild,
        configure: impl FnMut(run_core::UnitId, &mut CharacterBuild),
        equip: impl FnMut(&mut Scenario, usize, run_core::Equipment) -> Result<(), String>,
    ) -> Result<(), String>;
    /// 用当前尝试安装后的场景和最终战果结算节点，进度取本节点的实际计分结果。
    ///
    /// 胜负已定时，按原场格核对前台飞霄的战勋和后台赛飞儿的翻飞之币充能。
    /// 场景和战果各须有唯一的本人实例及对应累计值。任一项无效时保留原记录和掉落。
    fn finish_battle(
        &self,
        game: &mut MatchSession,
        scene: &Scenario,
        battle: &BattleResult,
        progress: f64,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError>;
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
        equip: impl FnMut(&mut Scenario, usize, run_core::Equipment) -> Result<(), String>,
    ) -> Result<(), String> {
        let roster = game.battle_roster(self.id)?;
        let members = &roster.members;
        let (mut prepared, lineup) = prepare(self, game, scene, members, configure)?;
        merge_svarog(&roster.svarog, &mut team.svarog)?;
        team.trait_status = roster.traits;
        // 转化前把运营成员与战斗实例一一绑定，后续按实例 ID 查找共享羁绊。
        team.member_traits = members
            .iter()
            .zip(&lineup)
            .map(|(member, build)| (build.owner.clone(), member.trait_ids.clone()))
            .collect();
        // 按运营名单计入仅贡献羁绊的成员，星级取本场升星后的值。
        const TRAILBLAZE: u32 = 100502;
        team.trailblaze_stars = team
            .trait_status
            .iter()
            .any(|t| t.id == Some(TRAILBLAZE) && t.active_threshold > 0)
            .then(|| {
                members
                    .iter()
                    .zip(&lineup)
                    .filter(|(member, _)| member.trait_ids.contains(&TRAILBLAZE))
                    .map(|(_, build)| u32::from(build.stars))
                    .sum()
            });
        team.phainon_flame = roster.phainon_flame;
        team.feixiao_merit = roster.feixiao_merit;
        team.cipher_coins = roster.cipher_coins;
        team.cipher_bonus_coins = roster.cipher_bonus_coins;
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
        prepared.install_lineup_with_items(
            &lineup,
            team,
            |original| members[original].equipment.iter().copied(),
            equip,
        )?;
        *scene = prepared;
        Ok(())
    }

    fn finish_battle(
        &self,
        game: &mut MatchSession,
        scene: &Scenario,
        battle: &BattleResult,
        progress: f64,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        game.require_attempt(self.id)?;
        let result = match battle.outcome {
            Outcome::Victory => NodeResult::Win,
            Outcome::Defeat => NodeResult::Loss,
            Outcome::Draw | Outcome::Incomplete => return Err(FinishNodeError::InvalidOutcome),
        };
        let run = game.run();
        let counters = BattleCounters {
            feixiao_merit: settled_counter(
                scene,
                battle,
                run.feixiao_field(),
                run.feixiao_merit(),
                "feixiao/merit",
            )?,
            cipher_coins: settled_counter(
                scene,
                battle,
                run.cipher_field(),
                run.cipher_coins(),
                "cipher/coins",
            )?,
        };
        game.finish_battle_with_counters(self.id, result, progress, counters, drops, below)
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
    let lucky_hit_rate = game.run().garden_lucky_hit_rate();
    if lucky_hit_rate > 0. {
        let panels = &mut prepared.mechanics.currency_wars;
        if panels.is_empty() {
            panels.resize_with(members.len(), Default::default);
        }
        for panel in panels {
            panel.lucky_hit_rate += lucky_hit_rate;
        }
    }
    start.apply_to(game, &mut prepared.mechanics, &fields)?;
    let weakening = game.run().silver_wolf_weakening(game.route().current().id);
    if weakening != 0 {
        let factor = 1.0 - f64::from(weakening) / 100.0;
        let mut weakened = std::collections::BTreeSet::new();
        for enemy in prepared.waves.iter_mut().flatten() {
            enemy.stats.max_hp *= factor;
            enemy.initial_hp *= factor;
            enemy.stats.independent_multiplier *= factor;
            enemy.stats.speed *= factor;
            // 各波实例分别削弱，按名称共享的白值和阶段表只处理一次。
            if !weakened.insert(enemy.id.as_str()) {
                continue;
            }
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

/// 按原场格定位持有者，核对开场累计值后按实例读取战后总数。
/// 阵亡仍计入本场累计。未启用对应形态时沿用此前记录。
fn settled_counter(
    scene: &Scenario,
    battle: &BattleResult,
    field: Option<usize>,
    previous: u32,
    key: &str,
) -> Result<u32, FinishNodeError> {
    use FinishNodeError::InvalidOutcome;

    let Some(field) = field else {
        return Ok(previous);
    };
    let positions = &scene.mechanics.ally_positions;
    let mut indices = positions
        .iter()
        .enumerate()
        .filter_map(|(index, &pos)| (pos == position(field)).then_some(index));
    let index = indices.next().ok_or(InvalidOutcome)?;
    let owner = scene.allies.get(index).ok_or(InvalidOutcome)?;
    if positions.len() != scene.allies.len()
        || indices.next().is_some()
        || !scene.is_participant(index)
        || owner.id.trim().is_empty()
        || scene
            .allies
            .iter()
            .filter(|unit| unit.id == owner.id)
            .count()
            != 1
        || scene.waves.iter().flatten().any(|unit| unit.id == owner.id)
    {
        return Err(InvalidOutcome);
    }
    let initial = f64::from(previous);
    if scene
        .mechanics
        .dynamic_values
        .get(&owner.id)
        .and_then(|values| values.get(key))
        != Some(&initial)
    {
        return Err(InvalidOutcome);
    }
    let mut results = battle.units.iter().filter(|unit| unit.id == owner.id);
    let unit = results.next().ok_or(InvalidOutcome)?;
    if results.next().is_some() || !unit.ally || unit.absent {
        return Err(InvalidOutcome);
    }
    let &total = unit.dynamic_values.get(key).ok_or(InvalidOutcome)?;
    if !(initial..=f64::from(u32::MAX)).contains(&total) || total.fract() != 0. {
        return Err(InvalidOutcome);
    }
    Ok(total as u32)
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
