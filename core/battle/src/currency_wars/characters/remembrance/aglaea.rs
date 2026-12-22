//! 4.7 S2 前台 140202「金玫之剑舞」。TurnBasedGameData dfdfe3337，
//! GridFightRoleStar、GridFightFrontSkill 1402029901..=1402029903。
//! 下方行号对应 Avatar_GridFight_S2_Aglaea_00_Ability.json。
use crate::{
    characters::remembrance::aglaea::assembly,
    model::{
        AglaeaBuild, CharacterBuild, CharacterRegistration, CharacterSetup, Team,
        AGLAEA_ENHANCED_BASIC, AGLAEA_ULTIMATE,
    },
};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    install_build(scene, input.stars, assembly::build(input), true)
}

pub(crate) fn install_build(
    scene: &mut CharacterSetup<'_>,
    stars: u8,
    build: AglaeaBuild,
    prepared: bool,
) -> Result<(), String> {
    let rates = Rates::at(stars)?;
    let id = assembly::prepare(scene, build, prepared)?;
    scene.prepare_aglaea_panel(build.eidolons)?;
    scene.set_panel_base(Some(rates.front), None, 0.25, 0.)?;
    if !prepared && scene.unit().initial_energy == 0. {
        scene.set_initial_energy(330.);
    }
    assembly::install_pair(scene, &id, build, Some(stars))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rates {
    front: f64,
    ultimate: u16,
    own: u16,
    consecutive: u16,
    teammate: u16,
    bonus: f64,
    damage: f64,
    combo: f64,
}

impl Rates {
    fn at(stars: u8) -> Result<Self, String> {
        let i = match stars {
            1..=3 => usize::from(stars - 1),
            _ => return Err("Aglaea requires 1 to 3 stars".into()),
        };
        Ok(Self {
            front: [200., 320., 2000.][i],
            ultimate: [20, 30, 50][i],
            own: [10, 10, 100][i],
            consecutive: [5, 5, 50][i],
            teammate: [5, 5, 50][i],
            bonus: [2., 3., 4.][i],
            // 三个星级的参数 6 和 7 均相等。
            damage: [0.12, 0.24, 1.][i],
            combo: [0.25, 0.30, 0.50][i],
        })
    }
}

/// 主人和衣匠共用一份连携记录，保留每个目标首次命中的顺序。
#[derive(Clone, Default)]
pub(crate) struct PairHits(Vec<(usize, f64)>);

impl PairHits {
    pub(crate) fn record(&mut self, target: usize, amount: f64) {
        if let Some((_, sum)) = self.0.iter_mut().find(|(i, _)| *i == target) {
            *sum += amount;
        } else {
            self.0.push((target, amount));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SwordDance {
    rates: Rates,
    edge: u16,
    layers: u8,
    previous_self: bool,
    enhanced: bool,
}

impl SwordDance {
    /// 入战只初始化一次（299–396），跨波次和姿态切换保留。
    pub(crate) fn new(stars: u8) -> Result<Self, String> {
        Ok(Self {
            rates: Rates::at(stars)?,
            edge: 0,
            layers: 1,
            previous_self: false,
            enhanced: false,
        })
    }

    pub(crate) fn combo_rate(&self) -> f64 {
        self.rates.combo
    }

    pub(crate) fn edge(&self) -> u16 {
        self.edge
    }

    pub(crate) fn layers(&self) -> u8 {
        self.layers
    }

    fn gain(&mut self, points: u16) {
        let cap = if self.layers == 4 { 100 } else { 200 };
        self.edge = (self.edge + points).min(cap);
    }

    /// 12–238。所有行动均通知。队友包含后台，排除战斗事件和本人。
    /// 至高之姿外跳过整个监听，姿态内任意其他行动都会打断连续。
    pub(crate) fn before_action(&mut self, supreme: bool, is_self: bool, is_teammate: bool) {
        if !supreme {
            return;
        }
        if is_self {
            let extra = if self.previous_self {
                self.rates.consecutive
            } else {
                0
            };
            self.gain(self.rates.own + extra);
        } else if is_teammate {
            self.gain(self.rates.teammate);
        }
        self.previous_self = is_self;
    }

    /// 244–298。每次 Skill03 施放后触发，包括刷新姿态。
    pub(crate) fn after_ultimate(&mut self) {
        self.gain(self.rates.ultimate);
    }

    /// 主人收招时取走双方的命中。真伤逐层结算完才消耗强化和兑换剑锋。
    pub(crate) fn owner_action_end(
        &mut self,
        action: &str,
        hits: &mut PairHits,
    ) -> Option<Vec<(usize, f64)>> {
        if action == AGLAEA_ULTIMATE {
            self.after_ultimate();
        }
        (action == AGLAEA_ENHANCED_BASIC && !hits.0.is_empty()).then(|| std::mem::take(&mut hits.0))
    }

    /// 3356–3618。行动后至多兑换一次。升至四层时余量已至多 100。
    pub(crate) fn after_action(&mut self) {
        if self.edge >= 100 && self.layers < 4 {
            self.edge -= 100;
            self.layers += 1;
            self.enhanced = true;
        }
    }

    /// 3265–3355、3481–3503。双方 AglasaPairsDamage 各段加入通用增伤区。
    pub(crate) fn pair_bonus(&self) -> f64 {
        if self.enhanced {
            self.rates.bonus
        } else {
            0.
        }
    }

    /// 仅在已命中连携段的攻击结束后调用，双方共用本次强化。
    pub(crate) fn finish_pair(&mut self) {
        self.enhanced = false;
    }

    /// 475–1108。至高之姿下按受击目标累计连携段 Result_FinalDamageBase，
    /// 排除忆灵自己的回合。攻击结束、兑换前，对每个正合计目标按层分别结算。
    pub(crate) fn true_damage(&self, target_total: f64) -> f64 {
        target_total.max(0.) * self.rates.damage * (1. + f64::from(self.edge) / 100.)
    }
}
