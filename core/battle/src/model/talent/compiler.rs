//! 逐行编译声明和有界嵌套块。所有引用先声明后使用。
use super::*;
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    modifiers::{Property, PropertyChange, StackMode},
};

struct Parser<'a> {
    lines: std::iter::Enumerate<std::str::Lines<'a>>,
    line: usize,
    rank: usize,
    params: BTreeMap<&'a str, f64>,
}

pub(super) fn compile(source: &str, stars: u8) -> Result<TalentTemplate, String> {
    if !(1..=3).contains(&stars) {
        return Err("talent requires 1 to 3 stars".into());
    }
    let mut parser = Parser {
        lines: source.lines().enumerate(),
        line: 1,
        rank: usize::from(stars - 1),
        params: BTreeMap::new(),
    };
    parser
        .parse()
        .map_err(|e| format!("talent line {}: {e}", parser.line))
}

/// 编译独立状态，施加时机由动作决定。
pub(super) fn compile_status(
    source: &str,
) -> Result<(String, ModifierDefinition, StatusRule), String> {
    use crate::modifiers::{Lifetime, TickUnit};
    let mut lines = source
        .lines()
        .enumerate()
        .filter_map(|(i, line)| tokens(line).map(|t| (i + 1, t)));
    let (line, header) = lines.next().ok_or("empty status")?;
    let ["status", "1", id, "4.7"] = header.as_slice() else {
        return Err(format!("status line {line}: expected status 1 NAME 4.7"));
    };
    let id = name(id)?;
    let (line, body) = lines.next().ok_or("missing status property")?;
    let mut rule = StatusRule {
        kind: StatusKind::Debuff,
        dispellable: false,
        chance: None,
    };
    let mut def = ModifierDefinition {
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: None,
        burn_ratio: None,
        properties: vec![],
    };
    match body.as_slice() {
        ["replace_global", "recoverable_hp_reduction", value] => {
            let ratio = literal(value)?;
            if !(0.0..=1.0).contains(&ratio) {
                return Err(format!("status line {line}: reduction outside [0,1]"));
            }
            def.stack_mode = StackMode::ReplaceGlobal;
            def.properties.push(PropertyChange {
                property: Property::RecoverableHpReduction,
                value: constant(ratio),
            });
        }
        [kind @ ("control" | "immunity"), duration, props @ ..] if !props.is_empty() => {
            rule.kind = if *kind == "control" {
                StatusKind::Control
            } else {
                StatusKind::Buff
            };
            def.lifetime = Some(
                if *duration == "source_break" && rule.kind == StatusKind::Control {
                    Lifetime {
                        event: BattleEvent::Break,
                        unit: TickUnit::Source,
                        ticks: 1,
                    }
                } else {
                    let ticks = duration
                        .strip_prefix("turns=")
                        .and_then(|v| v.parse().ok())
                        .filter(|&v| v > 0)
                        .ok_or("expected positive turns")?;
                    rule.dispellable = true;
                    Lifetime {
                        event: BattleEvent::TurnEnd,
                        unit: TickUnit::Owner,
                        ticks,
                    }
                },
            );
            for prop in props {
                let property = match (*kind, *prop) {
                    ("immunity", "control") => Property::Immunity(StatusKind::Control),
                    ("immunity", "debuff") => Property::Immunity(StatusKind::Debuff),
                    ("control", "action") => Property::Restrict(Permission::Action),
                    ("control", "skill") => Property::Restrict(Permission::Skill),
                    ("control", "ultimate") => Property::Restrict(Permission::Ultimate),
                    ("control", "follow_up") => Property::Restrict(Permission::FollowUp),
                    ("control", "target") => Property::Restrict(Permission::Target),
                    _ => return Err(format!("status line {line}: invalid property {prop}")),
                };
                def.properties.push(PropertyChange {
                    property,
                    value: constant(1.0),
                });
            }
        }
        _ => return Err(format!("status line {line}: invalid property")),
    }
    if let Some((line, parts)) = lines.next() {
        let chance = match parts.as_slice() {
            ["base_chance", p] => Chance::Base(literal(p)?),
            ["fixed_chance", p] => Chance::Fixed(literal(p)?),
            _ => return Err(format!("status line {line}: unexpected declaration")),
        };
        chance.validate()?;
        rule.chance = Some(chance);
    }
    if lines.next().is_some() {
        return Err("unexpected status declaration".into());
    }
    Ok((format!("cw/status/{id}"), def, rule))
}

fn selection(side: &str, area: &str, options: &[&str]) -> Result<TargetSelection, String> {
    use TargetArea as A;
    use TargetOrder as O;
    let mut q = TargetSelection::new(match side {
        "friendly" => TargetSide::Friendly,
        "opposing" => TargetSide::Opposing,
        _ => return Err("unknown target side".into()),
    });
    let index = |s: &str| s.parse::<usize>().map_err(|_| "invalid target index");
    q.area = match area {
        "all" => A::All,
        "front" => A::Row(BattleRow::Front),
        "back" => A::Row(BattleRow::Back),
        "support" => A::Support,
        "beyond" => A::Beyond,
        "neighbors" => A::Neighbors,
        "blast" => A::Blast,
        "splash" => A::Splash,
        "attack_targets" => A::AttackTargets,
        _ => match area.split_once('=') {
            Some(("front", i)) => A::Slot {
                row: BattleRow::Front,
                slot: index(i)?,
            },
            Some(("back", i)) => A::Slot {
                row: BattleRow::Back,
                slot: index(i)?,
            },
            Some(("ally", i)) => A::Ally(index(i)?),
            Some(("ally_blast", i)) => A::AllyBlast(index(i)?),
            _ => return Err("unknown target area".into()),
        },
    };
    for &option in options {
        match option {
            "exclude_self" if !q.exclude_self => q.exclude_self = true,
            "repeat" if !q.repeat => q.repeat = true,
            s if s.starts_with("count=") && q.count.is_none() => {
                q.count = Some(s[6..].parse().map_err(|_| "invalid target count")?)
            }
            s if q.order == O::Formation => {
                q.order = match s {
                    "lowest_hp" => O::LowestHp,
                    "lowest_hp_ratio" => O::LowestHpRatio,
                    "highest_hp" => O::HighestHp,
                    "highest_max_hp" => O::HighestMaxHp,
                    "highest_attack" => O::HighestAttack,
                    "fastest" => O::Fastest,
                    "random" => O::Random,
                    _ => return Err(format!("invalid target option {option}")),
                }
            }
            _ => return Err(format!("duplicate or invalid target option {option}")),
        }
    }
    q.validate()?;
    Ok(q)
}

fn tokens(line: &str) -> Option<Vec<&str>> {
    let body = line
        .split_once('#')
        .map_or(line, |(before, _)| before)
        .trim();
    (!body.is_empty()).then(|| body.split_whitespace().collect())
}

fn name(s: &str) -> Result<&str, String> {
    if s.is_empty() || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return Err(format!("invalid name {s:?}"));
    }
    Ok(s)
}
fn literal(s: &str) -> Result<f64, String> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("invalid number {s:?}"))
}
fn constant(value: f64) -> Expr {
    Expr::Constant { value }
}
fn once(key: &str, effects: Vec<Effect>) -> Result<Effect, String> {
    Ok(Effect::Limited {
        scope: LimitScope::Action,
        key: key
            .parse()
            .map_err(|_| format!("invalid limit key {key:?}"))?,
        max_uses: 1,
        effects,
    })
}

impl<'a> Parser<'a> {
    fn next(&mut self) -> Option<Vec<&'a str>> {
        for (index, line) in self.lines.by_ref() {
            self.line = index + 1;
            if let Some(words) = tokens(line) {
                return Some(words);
            }
        }
        None
    }

    fn value(&self, token: &str) -> Result<f64, String> {
        match token.strip_prefix('$') {
            Some(key) => self
                .params
                .get(key)
                .copied()
                .ok_or_else(|| format!("unknown parameter {token}")),
            None => literal(token),
        }
    }

    fn fraction(&self, token: &str) -> Result<f64, String> {
        let v = self.value(token)?;
        if v > 0.0 && v <= 1.0 {
            Ok(v)
        } else {
            Err(format!("fraction outside (0,1]: {token}"))
        }
    }

    fn parse(&mut self) -> Result<TalentTemplate, String> {
        let head = self.next().ok_or("empty file")?;
        let (id, row, version) = match head.as_slice() {
            ["talent", "1", id, "front", version] => (*id, Some(BattleRow::Front), *version),
            ["talent", "1", id, "back", version] => (*id, Some(BattleRow::Back), *version),
            ["affix", "1", id, version] => (*id, None, *version),
            _ => return Err("expected talent 1 NAME ROW VERSION or affix 1 NAME VERSION".into()),
        };
        let mut t = TalentTemplate {
            name: name(id)?.into(),
            version: version.into(),
            row,
            variables: BTreeMap::new(),
            modifiers: BTreeMap::new(),
            support: None,
            actions: vec![],
            listeners: vec![],
        };
        while let Some(line) = self.next() {
            match line.as_slice() {
                ["rank", key, a, b, c] => {
                    let values = [literal(a)?, literal(b)?, literal(c)?];
                    if self.params.insert(name(key)?, values[self.rank]).is_some() {
                        return Err(format!("duplicate parameter {key}"));
                    }
                }
                ["var", key, initial] => {
                    let key = format!("{id}.{}", name(key)?);
                    if t.variables
                        .insert(key.clone(), self.value(initial)?)
                        .is_some()
                    {
                        return Err(format!("duplicate variable {key}"));
                    }
                }
                ["buff", key, "damage_bonus", value]
                | ["replace", key, "max_hp_flat" | "recoverable_hp_reduction", value] => {
                    let (property, value, stack_mode, max_stacks) = if line[0] == "replace" {
                        let reduction = line[2] == "recoverable_hp_reduction";
                        let prefix = if reduction { "@" } else { "-@" };
                        let var = value
                            .strip_prefix(prefix)
                            .ok_or_else(|| format!("expected {prefix}variable"))?;
                        let key = format!("{id}.{var}");
                        if !t.variables.contains_key(&key) {
                            return Err(format!("unknown variable {var}"));
                        }
                        let amount = Box::new(Expr::Variable { key });
                        let (property, value) = if reduction {
                            // 损血累计以点数保存，状态按入场上限的比例结算。
                            (
                                Property::RecoverableHpReduction,
                                Expr::Divide {
                                    left: amount,
                                    right: Box::new(Expr::InitialMaxHp),
                                },
                            )
                        } else {
                            (Property::MaxHpFlat, Expr::Negate { value: amount })
                        };
                        (property, value, StackMode::ReplaceBySource, 1)
                    } else {
                        (
                            Property::DamageBonus,
                            constant(self.value(value)?),
                            StackMode::AddBySource,
                            u32::MAX,
                        )
                    };
                    let def = ModifierDefinition {
                        stack_mode,
                        max_stacks,
                        lifetime: None,
                        burn_ratio: None,
                        properties: vec![PropertyChange { property, value }],
                    };
                    if t.modifiers.insert(name(key)?.into(), def).is_some() {
                        return Err(format!("duplicate buff {key}"));
                    }
                }
                ["support_cost", ratio, cap, threshold, step, bonus] => {
                    let steps = HpStepBonus {
                        threshold: self.value(threshold)?,
                        step: self.value(step)?,
                        bonus: self.value(bonus)?,
                    };
                    let cost = SupportCost {
                        ratio: self.value(ratio)?,
                        max_hp_fraction: self.fraction(cap)?,
                        hp_steps: Some(steps),
                    };
                    if t.support.is_some() || !cost.is_valid() {
                        return Err("duplicate or invalid support cost".into());
                    }
                    t.support = Some(cost);
                }
                ["follow_up", key] => {
                    let action_id = format!("{id}.{}", name(key)?);
                    if t.actions.iter().any(|a| a.id == action_id) {
                        return Err(format!("duplicate action {key}"));
                    }
                    let effects = self.block(&t, None, 0, false)?;
                    t.actions.push(Action {
                        id: action_id,
                        kind: ActionKind::FollowUp,
                        sp_cost: 0,
                        sp_gain: 0,
                        energy_cost: 0.0,
                        energy_gain: 0.0,
                        effects,
                    });
                }
                ["on", event] => {
                    let event = match *event {
                        "turn_start" => BattleEvent::TurnStart,
                        "hp_lost" => BattleEvent::HpLost,
                        "after_attack" => BattleEvent::AfterAttack,
                        _ => return Err(format!("unknown event {event}")),
                    };
                    let effects = self.block(&t, Some(event), 0, false)?;
                    t.listeners.push((event, effects));
                }
                _ => return Err(format!("invalid declaration {}", line.join(" "))),
            }
        }
        if t.listeners.is_empty() {
            return Err("missing event listener".into());
        }
        Ok(t)
    }

    fn block(
        &mut self,
        t: &TalentTemplate,
        event: Option<BattleEvent>,
        depth: usize,
        selected: bool,
    ) -> Result<Vec<Effect>, String> {
        if depth >= 24 {
            return Err("effect nesting exceeds 24 levels".into());
        }
        let mut effects = vec![];
        let variable = |key: &str| {
            let key = format!("{}.{key}", t.name);
            if t.variables.contains_key(&key) {
                Ok(key)
            } else {
                Err(format!("unknown variable {key}"))
            }
        };
        let hp_event = event == Some(BattleEvent::HpLost);
        while let Some(line) = self.next() {
            let effect = match line.as_slice() {
                ["end"] if !effects.is_empty() => return Ok(effects),
                ["targets", side, area, options @ ..] => {
                    let selection = selection(side, area, options)?;
                    if selection.area == TargetArea::AttackTargets
                        && event != Some(BattleEvent::AfterAttack)
                    {
                        return Err("attack_targets requires on after_attack".into());
                    }
                    Effect::WithTargets {
                        selection,
                        effects: self.block(t, event, depth + 1, true)?,
                    }
                }
                ["shield_selected", amount, turns] if selected => {
                    let flat = self.value(amount)?;
                    let duration_turns = turns.parse().map_err(|_| "invalid shield duration")?;
                    if flat <= 0.0 || duration_turns == 0 {
                        return Err("shield requires positive amount and duration".into());
                    }
                    Effect::Shield {
                        scale: Scale::MaxHp,
                        ratio: 0.0,
                        flat,
                        max_total: flat,
                        duration_turns,
                        target: Target::ContextTarget,
                    }
                }
                ["stack_selected", id] if selected && t.modifiers.contains_key(*id) => {
                    Effect::AddModifier {
                        id: (*id).into(),
                        target: Target::ContextTarget,
                        stacks: constant(1.0),
                    }
                }
                ["if", ..] => {
                    let condition = match line.as_slice() {
                        ["if", "hp_below", threshold] if hp_event => Condition::EventHpBelow {
                            fraction: self.fraction(threshold)?,
                        },
                        ["if", key, op, value] => Condition::Compare {
                            left: Expr::Variable {
                                key: variable(key)?,
                            },
                            comparison: match *op {
                                "<" => Comparison::Less,
                                ">" => Comparison::Greater,
                                "==" => Comparison::Equal,
                                _ => return Err(format!("unknown comparison {op}")),
                            },
                            right: constant(self.value(value)?),
                        },
                        _ => return Err("invalid condition or event".into()),
                    };
                    Effect::Conditional {
                        condition,
                        then_effects: self.block(t, event, depth + 1, selected)?,
                        else_effects: vec![],
                    }
                }
                ["once_per_action", key] => once(key, self.block(t, event, depth + 1, selected)?)?,
                ["reserve", key] => once(key, vec![])?,
                ["restore", value] if hp_event => Effect::RestoreEventHp {
                    fraction: self.fraction(value)?,
                },
                ["stack", id] if t.modifiers.contains_key(*id) => Effect::AddModifier {
                    id: (*id).into(),
                    target: Target::SelfUnit,
                    stacks: constant(1.0),
                },
                ["accumulate_hp_loss", key, rate, limit] if hp_event => {
                    let key = variable(key)?;
                    let limit = self.fraction(limit)?;
                    if limit >= 1.0 {
                        return Err("loss cap must be below 1".into());
                    }
                    let increment = Expr::Multiply {
                        left: Box::new(Expr::Event {
                            field: EventValue::HpLoss,
                        }),
                        right: Box::new(constant(self.fraction(rate)?)),
                    };
                    let total = Expr::Add {
                        left: Box::new(Expr::Variable { key: key.clone() }),
                        right: Box::new(increment),
                    };
                    let cap = Expr::Multiply {
                        left: Box::new(Expr::InitialMaxHp),
                        right: Box::new(constant(limit)),
                    };
                    Effect::SetDynamicValue {
                        key,
                        value: Expr::Minimum {
                            left: Box::new(total),
                            right: Box::new(cap),
                        },
                        target: Target::SelfUnit,
                    }
                }
                ["set" | "add", key, value] => {
                    let key = variable(key)?;
                    let mut value = constant(self.value(value)?);
                    if line[0] == "add" {
                        value = Expr::Add {
                            left: Box::new(Expr::Variable { key: key.clone() }),
                            right: Box::new(value),
                        };
                    }
                    Effect::SetDynamicValue {
                        key,
                        value,
                        target: Target::SelfUnit,
                    }
                }
                ["request", key] if event.is_some() => {
                    let id = format!("{}.{key}", t.name);
                    if !t.actions.iter().any(|a| a.id == id) {
                        return Err(format!("unknown follow-up {key}"));
                    }
                    Effect::Request {
                        kind: RequestKind::FollowUp,
                        action: Some(id),
                        target: Target::SelfUnit,
                    }
                }
                ["hit_all" | "hit_selected", element, "max_hp", ratio]
                    if event.is_none() && (line[0] == "hit_all" || selected) =>
                {
                    let element = match *element {
                        "wind" => Element::Wind,
                        "fire" => Element::Fire,
                        "physical" => Element::Physical,
                        "ice" => Element::Ice,
                        "thunder" => Element::Thunder,
                        "quantum" => Element::Quantum,
                        "imaginary" => Element::Imaginary,
                        _ => return Err(format!("unknown element {element}")),
                    };
                    let ratio = self.value(ratio)?;
                    if ratio < 0.0 {
                        return Err("negative damage ratio".into());
                    }
                    Effect::ElementalDamage {
                        scale: Scale::MaxHp,
                        ratio: constant(ratio),
                        flat: constant(0.0),
                        element: DamageElement::Fixed { element },
                        attack_type: AttackType::Pursued,
                        can_crit: true,
                        target: if line[0] == "hit_all" {
                            Target::AllEnemies
                        } else {
                            Target::ContextTarget
                        },
                    }
                }
                ["attack_finish"] if event.is_none() => Effect::AttackFinish,
                ["consume_max_hp", fraction] => Effect::ConsumeHp {
                    cost: HpCost::Max {
                        ratio: self.fraction(fraction)?,
                    },
                    minimum_hp: 0.0,
                    target: Target::SelfUnit,
                },
                _ => {
                    return Err(format!(
                        "invalid instruction or context: {}",
                        line.join(" ")
                    ))
                }
            };
            effects.push(effect);
        }
        Err("missing end".into())
    }
}
