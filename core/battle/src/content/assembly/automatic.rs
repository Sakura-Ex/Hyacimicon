//! TurnBasedGameData 4.8.0 1d1c113d，按实际使用的本体或 S2 阵位读取 AITagList。
//! 键为游戏动态值编号。只在装配阶段解释图鉴编号，运行时按参战实例查询。
use super::*;
use crate::content::characters::nihility::cipher::PATRON;

/// GridFightRoleAutoWeight.OverWriteDamageCarry 的正值。-1 和缺行沿用本体，
/// 此时只能从组队输入取得原始数值。装备对输出权重的修正由调用方提供。
pub(super) fn season_damage_carry(id: u32) -> Option<f64> {
    Some(match id {
        121802 | 140602 => 1.,
        122202 | 132102 => 20.,
        140902 => 40.,
        130402 => 50.,
        100402 | 110302 | 121002 | 122402 | 141002 | 150102 | 150402 | 150702 | 131402 | 141302
        | 604202 | 151112 | 151122 | 151132 => 80.,
        100502 | 120402 | 121402 | 122002 | 130702 | 130802 | 131002 | 131502 | 131702 | 140102
        | 140202 | 140402 | 140702 | 150502 | 150602 | 151002 => 100.,
        140802 => 200.,
        _ => return None,
    })
}

/// 角色提供标签的同时可作为其他角色的自动决策输入。
pub(super) fn register_tags(
    m: &mut Mechanics,
    build: &CharacterBuild,
    reg: &CharacterRegistration,
    row: BattleRow,
) {
    use AutoTag::*;
    let owner = build.owner;
    let id = reg.id;
    let back = row == BattleRow::Back && reg.form != CharacterForm::Base;
    let mut tag = |t| {
        m.auto_profiles.entry(owner).or_default().tags.insert(t);
    };
    // 4.8 AITagList.Floats[-325110748]。前台阿格莱雅没有对应的后台形态。
    if matches!(reg.base_id, 1112 | 1204 | 1407 | 1413) || (!back && reg.base_id == 1402) {
        tag(HasSummon);
    }
    // Avatar_GridFight_S2_Castorice_00_Ability，PointB1 显式设置 OverHeal。
    if !back && reg.base_id == 1407 && build.traces.b1 {
        tag(OverHeal);
    }
    // BPSkillPriority (-447313187)，后台另读事件表。
    if !back
        && matches!(
            id,
            1005 | 100502
                | 1204
                | 120402
                | 1205
                | 120502
                | 1212
                | 121202
                | 1220
                | 122002
                | 1308
                | 130802
                | 1317
                | 131702
                | 1407
                | 140702
                | 1408
                | 140802
                | 1504
                | 1507
                | 150702
                | 1510
                | 151002
        )
    {
        tag(PreferSkill);
    }
    if !back && matches!(id, 1220 | 1308 | 1407 | 122002 | 130802 | 140702) {
        tag(NoNeedCharge);
    }
    // BPHealingSkill (-833189093) 和 AlwaysNeedBP (-1351158859)。
    if matches!(
        id,
        1001 | 1105 | 1110 | 1203 | 1211 | 1221 | 1222 | 1301 | 1409 | 8003 | 8004
    ) || matches!(id, 122102 | 122202 | 140902)
        || matches!((id, back), (120302, false) | (110502 | 121102, true))
    {
        tag(HealingSkill);
    }
    if matches!(id, 1208 | 120802) {
        tag(AlwaysNeedsPoint);
    }
    // AdvancedBPReserve (1332349138) 仅 S2 前台的火花和饮月带有初始标记。
    if !back && matches!(id, 150102 | 121302) {
        tag(AdvancedReserve);
    }
    if matches!(id, 1310 | 1501 | 131002) || (back && id == 150102) {
        tag(IgnoreReserve);
    }
    if reg.path == Some(CharacterPath::Preservation) {
        tag(ExemptAdvancedReserve);
    }
    // DamageIncreaseTypeBP (-2136914891)。后台选择 BattleEvent 的标签。
    if matches!(
        id,
        1006 | 1009
            | 1101
            | 1202
            | 1207
            | 1208
            | 1215
            | 1225
            | 1303
            | 1306
            | 1309
            | 1313
            | 1403
            | 1410
            | 1502
            | 1512
            | 8007
            | 8008
    ) || matches!(id, 122502 | 141002 | 151202)
        || matches!(
            (id, back),
            (130602 | 130902 | 131302 | 140302, false) | (120802 | 121002 | 150202 | 121502, true)
        )
    {
        tag(DamageBuffSkill);
    }
    if !back && matches!(id, 1208 | 120802) {
        // Avatar_FuXuan_00_Ability 在穷观阵刷新时清零，进入最后一回合时重新留点。
        let turns = crate::content::characters::preservation::fu_xuan::TURNS;
        m.auto_profiles.entry(owner).or_default().reserve_expiry = Some(turns.id());
    }
}

/// 饲饵和老主顾随实际状态生效，移除、转移之后立即按新持有者选敌。
pub(super) fn register_target_flags(m: &mut Mechanics) {
    for key in [ASHVEIL_BAIT, PATRON.name()] {
        if m.modifier_definitions.contains_key(key) {
            m.auto_target_priorities
                .insert(key.into(), AutoTargetPriority::Higher);
        }
    }
}
