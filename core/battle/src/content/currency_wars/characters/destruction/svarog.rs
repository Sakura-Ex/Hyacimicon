//! 4.8.0 战斗事件 62608。Klara 的 CreateSvarog 在第一波创建事件，默认关闭自然回合。
//! 响指顺序来自 BattleEvent_GridFight_S2_Svarog_00_Skill07_Phase02。
use crate::content::prelude::*;
use crate::expression::Expression;
use crate::modifiers::{ModifierDefinition, Property, PropertyChange, StackMode};

/// 响指的行动速度、伤害增益上限和每次触发的拉条与增伤比例。
struct Snap {
    speed: Option<f64>,
    layers: u32,
    advance: f64,
    bonus: f64,
}

impl Snap {
    fn new(build: &SvarogBuild) -> Self {
        // GridFightClaraLinkRelation：持有 3001 时，每个关联部件提升一级。
        // 同一升级可能已经显式登记，合并后只安装最高级，不向选择记录追加条目。
        let explicit = (3001..=3004).rev().find(|&id| build.has(id));
        let linked = if build.has(3001) {
            1 + (3005..=3007).filter(|&id| build.has(id)).count()
        } else {
            0
        };
        let level = linked.max(explicit.map_or(0, |id| (id - 3000) as usize));
        // GridFightTraitMazebuffS2 110000043–046、050。天命模组使用 Lv.2 参数。
        let ultra = build.has(5001);
        let (speed, layers) = match (level, ultra) {
            (0, _) => (None, 0),
            (1, _) => (None, 1),
            (2, false) => (Some(160.), 2),
            (2, true) => (Some(240.), 4),
            (3, false) => (Some(240.), 3),
            (3, true) => (Some(480.), 6),
            (_, false) => (Some(400.), 4),
            (_, true) => (Some(720.), 8),
        };
        let multiplier = match (build.has(3008), ultra) {
            (true, true) => 1.6,
            (true, false) => 1.3,
            _ => 1.,
        };
        Self {
            speed: speed.map(|base| base * multiplier),
            layers,
            advance: if ultra { 0.24 } else { 0.12 },
            bonus: if ultra { 3. } else { 0.3 },
        }
    }
}

fn friendly(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

fn apply(id: String, target: Target) -> Effect {
    Effect::AddModifier {
        id,
        stacks: Expression::Constant { value: 1. },
        target,
    }
}

fn register(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    max_stacks: u32,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks,
                lifetime: None,
                properties,
            },
            None,
        )
        .map_err(|id| format!("conflicting Svarog modifier {id}"))
}

fn action(id: ActionKey, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

/// 开场与周期响指复用同一组效果。每次叠加一层，层数按施加者独立记录。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, build: &SvarogBuild) -> Result<(), String> {
    let snap = Snap::new(build);
    let owner = scene.owner().to_owned();
    let mut effects = Vec::new();
    if snap.layers > 0 {
        const DAMAGE: ModifierKey = ModifierKey::new("svarog.damage");
        let buff = format!("{}/{owner}", DAMAGE.name());
        register(
            scene,
            &buff,
            snap.layers,
            vec![PropertyChange {
                property: Property::DamageBonus,
                value: Expression::Constant { value: snap.bonus },
            }],
        )?;
        effects.push(friendly(
            TargetArea::RosterRow(BattleRow::Front),
            vec![Effect::Advance {
                fraction: snap.advance,
                target: Target::ContextTarget,
            }],
        ));
        effects.push(apply(buff, Target::AllAllies));
    }
    effects.extend(super::svarog_parts::on_snap(build));
    if build.has(2006) {
        effects.push(Effect::Conditional {
            condition: Condition::HasSelectableEnemy,
            then_effects: vec![Effect::RequestAreaSkill {
                action: crate::content::characters::destruction::clara::SKILL.into(),
            }],
            else_effects: vec![],
        });
    }
    if snap.layers > 0 {
        scene.add_trigger_at(
            priority::EnterBattle::CharacterBuff as i32,
            Trigger {
                uses: 1,
                ..Trigger::new(&owner, BattleEvent::BattleStart, effects.clone())
            },
        );
    }
    if let Some(speed) = snap.speed {
        const SNAP: ActionKey = ActionKey::new("svarog.snap");
        scene.add_summon(TraditionalSummon {
            id: format!("svarog/{owner}"),
            owner,
            speed,
            action: action(SNAP, effects.clone()),
        })?;
    }
    if build.has(3009) {
        emergency(scene, effects)?;
    }
    Ok(())
}

// 110000051 在前台扣血后严格比较 30%。将已触发标记写在克拉拉身上，
// 同一段群攻的后续受击者也能看到它。响指由克拉拉执行，沿用同一增伤来源。
fn emergency(scene: &mut CharacterSetup<'_>, effects: Vec<Effect>) -> Result<(), String> {
    const MARKER: ModifierKey = ModifierKey::new("svarog.emergency");
    let marker = format!("{}/{}", MARKER.name(), scene.owner());
    register(scene, &marker, 1, vec![])?;
    let mut activate = vec![
        apply(marker.clone(), Target::ContextTarget),
        friendly(
            TargetArea::Row(BattleRow::Front),
            vec![Effect::Dispel {
                kind: StatusKind::Control,
                count: None,
                target: Target::ContextTarget,
            }],
        ),
    ];
    if !effects.is_empty() {
        const EMERGENCY: ActionKey = ActionKey::new("svarog.emergency_snap");
        scene.add_action(action(EMERGENCY, effects));
        activate.push(Effect::Request {
            kind: RequestKind::FollowUp,
            action: Some(EMERGENCY.into()),
            target: Target::ContextTarget,
        });
    }
    let trigger = friendly(
        TargetArea::Ally(scene.index()),
        vec![Effect::Conditional {
            condition: Condition::Not {
                condition: Box::new(Condition::HasModifier {
                    id: marker,
                    target: Target::ContextTarget,
                }),
            },
            then_effects: activate,
            else_effects: vec![],
        }],
    );
    scene.add_front_hp_lost_triggers(vec![Effect::Conditional {
        condition: Condition::EventHpBelow { fraction: 0.3 },
        then_effects: vec![trigger],
        else_effects: vec![],
    }]);
    Ok(())
}
