//! 4.8 批量评分器与现有自动策略共用的只读查询。候选顺序由调用方固定。
use super::*;
use crate::{model::queries::Binding, variables::ValueKey};

/// 选人和按目标预检时传入有序候选集。每次抽选的结果由同一批候选共享。
pub(super) struct Frame<'a> {
    pub actor: UnitId,
    pub action: ActionId,
    pub target: Option<UnitId>,
    pub element: Option<Element>,
    pub candidates: Option<&'a [UnitId]>,
    pub draws: &'a [(AutoQuery, UnitId)],
    pub random: Option<f64>,
    /// 提供角色特例、待核对项或显式混乱标记。
    pub supplied: &'a [(AutoQuery, f64)],
}
impl Frame<'_> {
    pub(super) fn precheck(actor: UnitId, action: ActionId) -> Self {
        Self {
            actor,
            action,
            target: None,
            element: None,
            candidates: None,
            draws: &[],
            random: None,
            supplied: &[],
        }
    }
}
fn flag(value: bool) -> f64 {
    f64::from(u8::from(value))
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn auto_input(&self, frame: &Frame<'_>, q: AutoQuery) -> Result<f64, String> {
        use AutoQuery::*;
        let actor = frame.actor;
        let caster = &self.units[actor.index()];
        let target = || {
            frame
                .target
                .ok_or_else(|| format!("{q:?} requires a target"))
        };
        let ids = || {
            frame
                .candidates
                .ok_or_else(|| format!("{q:?} requires candidates"))
        };
        let profile = |i: UnitId| self.units[i.index()].spec.actions.choices.auto_profile;
        let carry = |i: UnitId| {
            profile(i)
                .and_then(|p| p.damage_carry)
                .ok_or_else(|| format!("missing DamageCarry for {i:?}"))
        };
        let hp = |i: UnitId| {
            let u = &self.units[i.index()];
            u.hp / u.health.max_hp
        };
        let enemies = || {
            self.field
                .side(false)
                .iter()
                .copied()
                .filter(|i| self.units[i.index()].alive())
        };
        let value = match q {
            Higher => {
                flag(self.auto_target_priority(target()?) == Some(AutoTargetPriority::Higher))
            }
            Lower => flag(self.auto_target_priority(target()?) == Some(AutoTargetPriority::Lower)),
            Strength => [1., 3., 4.][self.enemy_rank(target()?)],
            Weakness => {
                let i = target()?;
                let natural = self
                    .input
                    .mechanics
                    .natural_weaknesses
                    .get(&self.units[i.index()].spec.rule_id);
                flag(self.matches_weakness(
                    i,
                    frame.element.ok_or("missing attack element")?,
                    natural.map_or(&[], Vec::as_slice),
                ))
            }
            Broken => flag(self.units[target()?.index()].toughness_broken),
            HpRatio => hp(target()?),
            Overheal => flag(
                self.sp[self.side(actor)] >= 2
                    && self.auto_tag(actor, AutoTag::HealingSkill)
                    && self.living_participants().all(|i| hp(i) >= 0.5)
                    && self.auto_tag(target()?, AutoTag::OverHeal),
            ),
            MaxCost => {
                let i = target()?;
                f64::from(
                    self.units[i.index()]
                        .spec
                        .actions
                        .entries()
                        .map(|(_, a)| self.sp_payment(i, a, CastMode::Normal).0)
                        .max()
                        .unwrap_or_default(),
                )
            }
            // 4.8 只导出了混乱选敌的评分方式，常规战斗先按未触发处理。
            Chaos => match frame
                .supplied
                .iter()
                .find(|(k, _)| *k == Chaos)
                .map(|&(_, v)| v)
            {
                None | Some(0.) => 0.,
                Some(1.) => 1.,
                _ => return Err("invalid chaos flag".into()),
            },
            Random01 => frame
                .random
                .filter(|x| (0.0..=1.).contains(x))
                .ok_or("missing or invalid candidate draw")?,
            PreferBasic => flag(self.auto_tag(actor, AutoTag::PreferBasic)),
            PreferSkill => flag(self.auto_tag(actor, AutoTag::PreferSkill)),
            Spend => flag(self.allows_spending(actor, caster.spec.actions.get(frame.action))),
            ReadyRatio => {
                let (amount, max) = caster
                    .ultimate_resource
                    .map_or((caster.energy, caster.spec.max_energy), |r| {
                        (r.amount(caster), r.threshold(caster))
                    });
                if max <= 0. {
                    return Err("missing ultimate threshold".into());
                }
                amount / max
            }
            WaitBuff => flag(self.wait_for_buff(actor)),
            Points => f64::from(self.sp[self.side(actor)]),
            Neighbours => self.neighbour_count(ids()?, target()?) as f64,
            Lowest => flag(self.lowest_current_hp(ids()?, true) == Some(target()?)),
            Stance => self.units[target()?.index()].toughness,
            DptShare => self
                .input
                .mechanics
                .enemy_dpt_ratio
                .get(&self.units[target()?.index()].spec.rule_id)
                .copied()
                .unwrap_or_default(),
            SummonCount => flag(self.owned_memosprite(actor).is_some()),
            LingShi => flag(self.designated_ally().is_some()),
            Thread => flag(
                self.companion_target(actor, caster.spec.actions.get(frame.action))
                    == Some(target()?),
            ),
            Shield => {
                let Some(AutoHeal::ReinforceShield { key, .. }) =
                    self.selection(actor, frame.action).heal
                else {
                    return Err("missing automatic shield key".into());
                };
                flag(self.units[target()?.index()].shields.has(actor, *key))
            }
            Path => {
                9. * flag(
                    profile(target()?)
                        .and_then(|p| p.elation_path)
                        .ok_or("missing character path")?,
                )
            }
            PowerShare => {
                let power = |i| {
                    profile(i)
                        .and_then(|p| p.power_weight)
                        .unwrap_or_default()
                        .max(0.)
                };
                let total = finite(self.living_participants().map(power).sum(), "team power")?;
                if total > 0. {
                    power(target()?) / total
                } else {
                    0.
                }
            }
            Carry => carry(target()?)?,
            TeamReserve => flag(
                self.living_participants()
                    .any(|i| self.auto_tag(i, AutoTag::AdvancedReserve)),
            ),
            Debuffs => self.debuff_count(target()?) as f64,
            Enemies => enemies().count() as f64,
            TeamHp => self
                .living_participants()
                .map(hp)
                .reduce(f64::min)
                .ok_or("no living participants")?,
            EnergyRatio => {
                let unit = &self.units[target()?.index()];
                if unit.spec.max_energy > 0. {
                    unit.energy / unit.spec.max_energy
                } else {
                    0.
                }
            }
            Assist => flag(self.auto_assist(self.turn_owner(), actor, frame.action)),
            SelfTarget => flag(actor == target()?),
            Controlled => flag(self.has_control_status(target()?)),
            Reserve => flag(self.auto_tag(actor, AutoTag::AdvancedReserve)),
            MaxCarry | CarryShare => {
                let mut total = 0.;
                let mut max: f64 = 0.;
                for i in self.living_participants() {
                    let w = carry(i)?.max(0.);
                    total += w;
                    max = max.max(w)
                }
                if q == MaxCarry {
                    max
                } else if total > 0. {
                    carry(target()?)?.max(0.) / total
                } else {
                    0.
                }
            }
            Bleed | Burn | Shock | WindShear | Dot => {
                let mods = &self.units[target()?.index()].modifiers;
                flag(match q {
                    Bleed => mods.has_dot(Element::Physical),
                    Burn => mods.has_dot(Element::Fire),
                    Shock => mods.has_dot(Element::Thunder),
                    WindShear => mods.has_dot(Element::Wind),
                    _ => mods
                        .instances
                        .iter()
                        .any(|m| m.dot.is_some() || m.dot_element().is_some()),
                })
            }
            Highest => flag(self.auto_tag(actor, AutoTag::BoostPointCarry)),
            HasSummon => flag(self.auto_tag(target()?, AutoTag::HasSummon)),
            NoCharge => flag(self.auto_tag(target()?, AutoTag::NoNeedCharge)),
            Taunt => flag(self.taunt_source(target()?).is_some()),
            HimekoRank | JadeRank | AventurineRank => {
                let rank = profile(actor)
                    .and_then(|p| p.eidolons)
                    .ok_or("missing actor eidolons")?;
                flag(rank >= if q == AventurineRank { 2 } else { 6 })
            }
            Selectable => self.candidates(actor, false).count() as f64,
            Buffs => self.buff_count(target()?, usize::MAX) as f64,
            Delay => self.advance_delay(target()?),
            SpecialMax => {
                let u = &self.units[target()?.index()];
                u.ultimate_resource.map_or(0., |r| r.threshold(u))
            }
            KeepDelay => flag(
                self.modifier_index
                    .auto_priorities
                    .iter()
                    .any(|&(key, kind)| {
                        kind == AutoTargetPriority::KeepActionDelay
                            && enemies().any(|i| self.units[i.index()].modifiers.contains(key))
                    }),
            ),
            SkillWeight => profile(target()?)
                .and_then(|p| p.skill_weight)
                .ok_or("missing skill tag weight")?,
            BreakEffect => self.total(target()?, Attribute::BreakEffect)?,
            // GridFightTraitBasicInfo 2011 仅在第一季。第二季的 201102 是另一条羁绊。
            TwoPoints | EmptyPoints => 0.,
            Origin => {
                let i = target()?;
                let level = self
                    .input
                    .mechanics
                    .trait_status
                    .iter()
                    .find(|t| t.id == Some(200402))
                    .map_or(0, |t| t.active_threshold);
                // OnEnterBattle 只给首格的角色发标记。后续换位保留原持有者。
                let m = &self.input.mechanics;
                flag(self.roster_position(i).is_some_and(|index| {
                    let row = m.ally_row(index);
                    let threshold = if row == BattleRow::Front { 2 } else { 4 };
                    level >= threshold
                        && match m.ally_positions.get(index) {
                            Some(pos) => matches!(pos, BattlePosition::Line { slot: 0, .. }),
                            None => !(0..index).any(|j| m.ally_row(j) == row),
                        }
                }))
            }
            Sprite | EventSprite => flag(self.memosprite_owner(target()?).is_some_and(|owner| {
                let back = self.input.mechanics.ally_row(owner.index()) == BattleRow::Back;
                back == (q == EventSprite)
            })),
            FrontPower => self.front_power_score(target()?)?,
            _ => match q.binding() {
                Binding::Draw => {
                    let winner = frame
                        .draws
                        .iter()
                        .find(|(k, _)| *k == q)
                        .ok_or_else(|| format!("missing draw {q:?}"))?
                        .1;
                    flag(winner == target()?)
                }
                Binding::Variable(name) => *caster
                    .dynamic_values
                    .get(&ValueKey::from(name))
                    .ok_or_else(|| format!("missing {name}"))?,
                Binding::Unknown | Binding::Role => frame
                    .supplied
                    .iter()
                    .find(|(k, _)| *k == q)
                    .map(|&(_, v)| v)
                    .ok_or_else(|| format!("unbound automatic input {q:?}"))?,
                Binding::State | Binding::Team => {
                    return Err(format!("unbound automatic input {q:?}"))
                }
                route => {
                    let key = |s: &str| {
                        self.modifier_index
                            .resolve(s)
                            .ok_or_else(|| format!("unregistered automatic modifier {s}"))
                    };
                    let has = |i: UnitId, k| flag(self.units[i.index()].modifiers.contains(k));
                    match route {
                        // 没有昔涟与前台白厄同场时不登记此跨角色状态。
                        Binding::Actor(s) if q == Flag900 => {
                            self.modifier_index.resolve(s).map_or(0., |k| has(actor, k))
                        }
                        Binding::Actor(s) => has(actor, key(s)?),
                        Binding::Target(s) => has(target()?, key(s)?),
                        Binding::Layers(s) | Binding::OwnLayers(s) => {
                            let i = if matches!(route, Binding::OwnLayers(_)) {
                                actor
                            } else {
                                target()?
                            };
                            let k = key(s)?;
                            self.units[i.index()]
                                .modifiers
                                .instances
                                .iter()
                                .find(|m| m.state.id == k && m.state.source == actor)
                                .map_or(0., |m| f64::from(m.state.stacks))
                        }
                        Binding::Sum(s) | Binding::Average(s) => {
                            let k = key(s)?;
                            let list = ids()?;
                            let sum = list.iter().map(|&i| has(i, k)).sum::<f64>();
                            if matches!(route, Binding::Average(_)) && !list.is_empty() {
                                sum / list.len() as f64
                            } else {
                                sum
                            }
                        }
                        _ => return Err(format!("invalid automatic binding {q:?}")),
                    }
                }
            },
        };
        finite(value, "automatic input")
    }
}
