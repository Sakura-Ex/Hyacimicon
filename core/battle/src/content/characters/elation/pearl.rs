//! 真珠的学习目标、强化普攻、好活减伤和欢愉技。
mod actions;
mod damage;
mod generated_bonuses;
mod generated_keys;
mod generated_listeners;
mod generated_segments;
mod generated_skills;
mod learning;
mod passive;
mod targeting;

use crate::{
    content::{
        characters::{
            attack_toughness, n,
            support::{change, grant, has, revoke, when},
        },
        prelude::*,
    },
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::performers::{
        registration::{Bonus, Registration, Rule, Scope},
        Panel, Values,
    },
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use generated_bonuses as bonus;
use generated_keys::*;
use generated_skills::Params;

/// 真珠的组装形态决定一魂欢愉度和二魂增笑的受益范围。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct Pearl {
    /// 后台真珠的星魂加成同时覆盖前后台。
    back: bool,
    team_elation: f64,
    merrymaking: f64,
}

impl Pearl {
    /// 登记本场生效的队伍属性和欢愉技。
    pub(crate) fn register(&self) -> Registration<'_> {
        let mut rules = Vec::new();
        let scope = if self.back {
            Scope::Allies
        } else {
            Scope::AlliesExceptRow(BattleRow::Back)
        };
        if self.team_elation > 0. {
            rules.push(Rule::Attribute(Attribute::Elation, scope, self));
        }
        if self.merrymaking > 0. {
            rules.push(Rule::ScopedMerrymaking(scope, self.merrymaking));
        }
        Registration {
            base: ELATION.name(),
            counters: None,
            rules,
        }
    }
}

impl Bonus for Pearl {
    fn bonus(&self, stat: Attribute, _: Panel, _: &dyn Values) -> f64 {
        if stat == Attribute::Elation {
            self.team_elation
        } else {
            0.
        }
    }
}

/// 由货币战争后台形态提供的星级参数，安装时替换对应的本体数值。
pub(crate) struct Back {
    pub speed: f64,
    pub damage: f64,
    pub basic_stance: f64,
    pub basic_banger: f64,
    pub basic_energy: f64,
    pub ultimate_banger: f64,
    pub low_hp_reduction: f64,
    pub heal: f64,
    pub flat: f64,
    pub banger_damage: f64,
    pub model_damage: f64,
    pub refund: f64,
    pub next_attack: [f64; 4],
}

struct Kit {
    p: Params,
    back: bool,
    basic_banger: f64,
    /// 本体和前台取前台欢愉队员，后台取前后台欢愉队员。顺序沿用整队组装时的实例顺序。
    elation_members: Vec<UnitId>,
    refund: f64,
    cleanse: bool,
    rank: u8,
}

impl Kit {
    fn new(
        scene: &CharacterSetup<'_>,
        b: &CharacterBuild,
        team: &Team,
        back: Option<Back>,
    ) -> Self {
        let mut p = generated_skills::resolve(b);
        let is_back = back.is_some();
        let elation_members = team
            .paths
            .iter()
            .filter_map(|(&id, &path)| {
                let row = scene.line_row(id.index())?;
                (path == CharacterPath::Elation && (is_back || row == BattleRow::Front))
                    .then_some(id)
            })
            .collect();
        let basic_banger = back.as_ref().map_or(0., |rules| rules.basic_banger);
        let refund = if let Some(rules) = back {
            p.elation_basic = rules.damage;
            p.elation_basic_heal = rules.heal;
            p.elation_basic_heal_flat = rules.flat;
            p.elation_basic_bonus = rules.banger_damage;
            p.elation_basic_stance = rules.basic_stance;
            p.elation_basic_energy = rules.basic_energy;
            p.model_elation = rules.model_damage;
            p.ultimate_banger = rules.ultimate_banger;
            p.ultimate_energy = 0.;
            p.low_hp_reduction = rules.low_hp_reduction;
            [
                p.elation_one,
                p.elation_two,
                p.elation_three,
                p.elation_four_plus,
            ] = rules.next_attack;
            rules.refund
        } else if b.traces.b3 {
            bonus::ENERGY_REFUND
        } else {
            0.
        };
        Self {
            p,
            back: is_back,
            basic_banger,
            elation_members,
            refund,
            cleanse: is_back || b.traces.b2,
            rank: b.eidolons,
        }
    }

    /// 忆灵入场或队友复活时，按本场形态检查是否补发光环。
    fn aura_recipient(&self) -> Condition {
        if self.back {
            Condition::EventTargetInTeam
        } else {
            all(vec![
                Condition::EventTargetInTeam,
                not(Condition::EventTargetOnRow {
                    row: BattleRow::Back,
                }),
            ])
        }
    }

    fn register(&self, scene: &mut CharacterSetup<'_>) -> Result<(), String> {
        let team_elation = match (self.rank, self.elation_members.len()) {
            (0, _) | (_, 0..=1) => 0.,
            (_, 2) => bonus::E1_ELATION_TWO,
            (_, 3) => bonus::E1_ELATION_THREE,
            _ => bonus::E1_ELATION_FOUR_PLUS,
        };
        scene.register_pearl(Pearl {
            back: self.back,
            team_elation,
            merrymaking: if self.rank >= 2 {
                bonus::E2_MERRYMAKING
            } else {
                0.
            },
        })?;
        if !scene.register_elation_skill(ElationSkillRules {
            borrow: if self.back { 1. } else { 0. },
            ..Default::default()
        }) {
            return Err("duplicate Pearl elation rules".into());
        }
        scene.register_banger_guard(BangerGuard {
            max_banger: self.p.banger_cap,
            promoted_max_banger: 75.,
            value_per_banger: self.p.block_per_banger,
            damage_ratio: self.p.block_ratio,
            front_only: self.back,
            scale_with_shield: self.back,
        })?;
        scene.register_performer(ELATION.name(), 104)
    }
}

/// 安装本体与前台形态。学习对象、欢愉人数和开场秘技目标取自已确认的队伍。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    install_with(scene, b, team, None)
}

/// 使用同一套学习和保护条件安装技能。提供后台参数时按星级修正速度、伤害和治疗。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    back: Option<Back>,
) -> Result<(), String> {
    scene.ensure_base_speed(99.);
    if let Some(rules) = &back {
        scene.scale_speed(rules.speed);
    }
    let kit = Kit::new(scene, b, team, back);
    kit.register(scene)?;
    passive::install(scene, b, &kit)?;
    let initial = targeting::install(scene, b, team, &kit)?;
    learning::install(scene, b, &kit, initial)?;
    actions::install(scene, b, team, &kit);
    damage::install(scene, team, &kit)
}

fn each(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

/// 给前台、后援和界外忆灵施加同一来源的光环。前台暂时不可选时仍能获得该状态。
fn front_aura(key: ModifierKey) -> Vec<Effect> {
    [
        TargetArea::RowIncludingUnselectable(BattleRow::Front),
        TargetArea::Support,
        TargetArea::Beyond,
    ]
    .map(|area| each(area, vec![grant(key, Target::ContextTarget)]))
    .into()
}

fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}

fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}

fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: condition.into(),
    }
}

fn listen(
    scene: &mut CharacterSetup<'_>,
    event: BattleEvent,
    subject: Option<UnitId>,
    effects: Vec<Effect>,
) {
    scene.add_trigger(Trigger {
        subject: subject.map(Into::into),
        ..Trigger::new(scene.owner(), event, effects)
    });
}
