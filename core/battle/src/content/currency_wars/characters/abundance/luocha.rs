//! 4.7 S2。GridFightFrontSkill 12030202/03/04、GridFightBackBESkillConfig
//! 120302021–023、041–043 及 BattleEvent_GridFight_S2_Luocha_00_Ability。
use crate::{
    content::characters::abundance::luocha::{base, Cleanse, Kit, Rescue, Skills},
    content::prelude::*,
};

fn automatic_heal(kit: &Kit, b: &CharacterBuild) -> Action {
    Action {
        id: "luocha.back.skill".into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![
            kit.gain(),
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::Row(BattleRow::Front),
                    order: TargetOrder::LowestHpRatio,
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: kit.treatment(b, Target::ContextTarget),
            },
            kit.request(false),
        ],
    }
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _team: &TeamBuild,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let base_strength = [150., 240., 330.][i];
    scene
        .set_panel_base(Some(base_strength), Some(base_strength), 0.5, 0.)
        .map_err(|_| "missing Luocha panel")?;
    let damage = [0.3, 0.6, 1.2][i];
    if scene.row() == BattleRow::Front {
        let mut kit = base(b, [1., 1.5, 2.][i]);
        kit.permanent = true;
        kit.rescue = Rescue::Charges {
            initial: 1.,
            limit: None,
        };
        kit.damage = Some(damage);
        return kit.attach(
            scene,
            b,
            Skills::Standard {
                ultimate_scale: [1., 1.25, 1.8][i],
            },
        );
    }
    scene.set_automatic();
    scene.scale_speed([1.6, 2., 2.4][i]);
    let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
    let bonus = 0.03 * f64::from(ranks);
    scene.add_team_multiplier(bonus, bonus);
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        event: BattleEvent::HpLost,
        subject: Some(scene.owner().into()),
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects: vec![Effect::RestoreEventHp { fraction: 0.001 }],
    });
    let flat = [400., 600., 800.][i];
    let kit = Kit {
        permanent: true,
        // GridFightRoleStar.BackInitialEnergyBar，三星级均为一层。
        rescue: Rescue::Charges {
            initial: 1.,
            limit: Some(4.),
        },
        cleanse: Cleanse::AfterHeal,
        recovery_row: Some(BattleRow::Front),
        aura_penetration: (b.eidolons >= 6).then_some(0.2),
        skill: ([0.64, 0.96, 1.28][i], flat),
        talent: ([0.32, 0.48, 0.64][i], flat),
        others: Some(([0.16, 0.24, 0.32][i], flat * 0.5)),
        damage: Some(damage),
    };
    kit.attach(scene, b, Skills::Automatic(automatic_heal(&kit, b)))
}
