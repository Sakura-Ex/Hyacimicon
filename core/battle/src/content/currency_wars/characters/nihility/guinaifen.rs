//! 货币战争桂乃芬（121002）。战技预选弹射落点，整次攻击结束后按实际受击者叠加燎印。
use crate::{
    content::characters::{
        n,
        nihility::guinaifen::{self as base, Burn},
        skill_growth_steps as growth,
        support::*,
    },
    content::prelude::*,
    modifiers::Property,
};
use Target::{AbilityTarget, ContextTarget, SelfUnit, TeamAuraRecipients};

const MARK: ModifierKey = ModifierKey::new("guinaifen.scorch_mark");
const ATTACK: ModifierKey = ModifierKey::new("guinaifen.team_attack");
const SPEED: ModifierKey = ModifierKey::new("guinaifen.back_speed");

/// 登记小队攻击力加成与燎印。多段命中同一目标时只进行一次燎印判定。
fn empowerment(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    burn: &Burn,
    bonus: f64,
    back: bool,
) -> Result<(), String> {
    base::register(
        scene,
        ATTACK,
        change(Property::AttackAddedRatio, bonus),
        1,
        None,
    )?;
    let aura = grant(ATTACK, TeamAuraRecipients);
    scene.add_opening(priority::EnterBattle::CharacterBuff, vec![aura.clone()]);
    for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
        scene.add_trigger(Trigger::new(b.owner, event, vec![aura.clone()]));
    }
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(b.owner, BattleEvent::Death, vec![revoke(ATTACK)])
    });
    let apply = vec![burn.apply(ContextTarget, 1.2)];
    let targets = if back {
        Effect::ForEachAttackTarget { effects: apply }
    } else {
        base::area(TargetArea::AttackTargets, TargetOrder::Random, apply)
    };
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(b.owner, BattleEvent::AfterAttack, vec![targets])
    });
    Ok(())
}

/// 按一至四星和站位选择弹射段数、灼烧倍率与小队增益。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let strength = [100., 160., 220., 280.][i];
    scene.set_panel_base(Some(strength), Some(strength), 4., 0.)?;
    let back = scene.row() == BattleRow::Back;
    let factor = [1., 1.25, 1.8, 2.8][i];
    let (main, extra, ratio, firekiss) = if back {
        scene.set_automatic();
        scene.disable_energy();
        scene.ensure_base_speed(106.);
        scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
        let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
        scene.add_team_multiplier(0.05 * f64::from(ranks), 0.);
        if b.eidolons >= 4 {
            base::register(
                scene,
                SPEED,
                change(Property::SpeedAddedRatio, 0.15),
                1,
                None,
            )?;
            scene.add_opening(
                priority::EnterBattle::CharacterBuff,
                vec![grant(SPEED, SelfUnit)],
            );
        }
        let ratio = 4.8 * factor + if b.eidolons >= 2 { 0.6 } else { 0. };
        (
            2.4 * factor,
            1.2 * factor,
            ratio,
            Some([0.07, 0.08, 0.09, 0.1][i]),
        )
    } else {
        let level = b.levels.skill + 2 * u8::from(b.eidolons >= 3);
        (
            0.8 * factor * (1. + growth(level) / 10.),
            0.4 * factor,
            3.2 * factor,
            None,
        )
    };
    let burn = Burn {
        key: MARK,
        ratio,
        conditional_bonus: !back && b.eidolons >= 2,
    };
    empowerment(scene, b, &burn, [0.4, 0.6, 0.9, 1.2][i], back)?;
    let volley = Effect::PreselectedVolley {
        count: n(f64::from(b.stars + 2)),
        opening: base::blast(b, AbilityTarget, main, main / 2., None),
        effects: base::blast(b, ContextTarget, extra, extra / 2., None),
    };
    base::install_kit(scene, b, burn, vec![volley], firekiss, true)
}
