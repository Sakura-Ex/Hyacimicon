//! 货币战争 S2 赛飞儿后台形态（140602）。数据来自 4.8.0 的 TurnBasedGameData@1d1c113d0。
//! GridFightRoleStar 提供面板，GridFightBackBESkillConfig 和 GridFightBackRoleRank
//! 提供技能及星魂数值。翻飞之币按 PassiveSkillPC01 的层数计算记录加成，
//! GridFightChimeraInfo 的 511 号奇美拉按星级提供 10、20 或 40 点基础充能。
use crate::{
    content::characters::{n, nihility::cipher::Kit, set, var},
    content::prelude::*,
    expression::Expression as Expr,
};

/// 本人实际累计的击杀充能。槽位 0 至 5 留给本体与后台共用的技能变量。
const COINS: VariableKey = VariableKey::new(6, "cipher/coins");

/// 按 CoinEquip 的层数计算每次命中的额外记录倍率。
/// 将本场基础充能与当前实际累计相加后，每满十点增加一档。跨档前的记录保留原值。
fn extra_record(step: f64, bonus_coins: u32) -> Expr {
    let total = Expr::Add {
        left: Box::new(var(COINS.name())),
        right: Box::new(n(f64::from(bonus_coins))),
    };
    let tiers = Expr::Floor {
        value: Box::new(Expr::Divide {
            left: Box::new(total),
            right: Box::new(n(10.)),
        }),
    };
    Expr::Multiply {
        left: Box::new(tiers),
        right: Box::new(n(step)),
    }
}

/// 从运营层恢复翻飞之币，每消灭一名敌人增加一点，跨波次保留。
/// 按敌人最终退场计数，原地复活和转阶段保留当前充能。
/// 对应脚本单独写入属性 117 的击杀增量。运营层读回的累计值始终排除奇美拉基础充能。
fn install_coins(scene: &mut CharacterSetup<'_>, initial: u32) -> Result<(), String> {
    scene.set_variable(COINS, f64::from(initial))?;
    let next = Expr::Add {
        left: Box::new(var(COINS.name())),
        right: Box::new(n(1.)),
    };
    scene.add_trigger(Trigger::new(
        "",
        BattleEvent::EnemyDefeated,
        vec![set(COINS.name(), next)],
    ));
    Ok(())
}

/// 按一至三星安装后台面板、自动行动、翻飞之币和全队增幅，再交给共用技能结算。
/// 三魂、五魂各提高全队 3% 独立伤害增幅。后台技能倍率直接随星级取值。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let front = [100., 160., 220.][i];
    let back = [150., 240., 330.][i];
    scene.set_panel_base(Some(front), Some(back), 1., 0.)?;
    scene.set_automatic();
    scene.scale_speed([1.6, 2., 2.4][i]);
    let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
    let bonus = 0.03 * f64::from(ranks);
    scene.add_team_multiplier(bonus, bonus);
    install_coins(scene, team.input.cipher_coins)?;

    let kit = Kit {
        back: true,
        skill: [2., 2.5, 3.6][i],
        weaken: [0.1, 0.125, 0.15][i],
        skill_vulnerability: [0.2, 0.25, 0.3][i],
        atk_buff: [0.4, 0.6, 0.8][i],
        ultimate: [2.8, 3.5, 5.04][i],
        blast: [1.6, 2., 2.88][i],
        follow: [2.4, 3., 4.32][i],
        vulnerability: [0.3, 0.4, 0.5][i],
        main_ratio: [0.2, 0.24, 0.32][i],
        other_ratio: [0.1, 0.12, 0.16][i],
        extra_record: Some(extra_record(
            [0.005, 0.006, 0.008][i],
            team.input.cipher_bonus_coins,
        )),
    };
    kit.install(scene, b, team)
}
