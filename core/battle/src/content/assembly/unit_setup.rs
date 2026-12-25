//! 角色、光锥和遗器套装共用的单位装配接口。
//! 阵容转化结束后，装配方用最终友方下标和来源标识一次安装。

use super::*;
use crate::modifiers::ModifierDefinition;
use crate::variables::{VariableId, VariableRegistrar};

/// 同一单位的效果来源。同一套装的各件数效果共用一个来源。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitSource {
    /// 当前角色及其玩法形态。
    Character,
    /// 当前单位装备的光锥。
    LightCone,
    /// 当前单位穿戴的指定遗器套装。
    RelicSet(RelicSetId),
}

impl UnitSource {
    fn scoped_name(self, local: &str) -> Result<String, String> {
        if local.trim().is_empty() {
            return Err("empty unit source local name".into());
        }
        Ok(match self {
            Self::Character => format!("character.{local}"),
            Self::LightCone => format!("cone.{local}"),
            Self::RelicSet(id) => format!("relic.{}.{local}", id.raw()),
        })
    }
}

/// 只读访问持有者，按当前来源登记变量、修饰器和触发器。
///
/// 各来源共用持有者的变量布局，登记名分别加上 `character.`、`cone.`
/// 或 `relic.<套装编号>.` 前缀。绑定变量时传入局部名即可。
///
/// # 跨单位访问
///
/// 局部槽号只在持有者的布局内有效。读取跟随当前求值单位，写入跟随施放者。
/// 例如在队友身上求值时，持有者的槽号可能读到队友的同号变量。
/// 跨单位访问应明确指定目标，并使用带来源前缀的具名表达式或效果。
pub struct UnitSetup<'a> {
    index: usize,
    source: UnitSource,
    unit: &'a Unit,
    mechanics: &'a mut Mechanics,
    after_install: &'a mut setup::AfterInstall,
}

impl<'a> UnitSetup<'a> {
    /// 使用转化后已确认参战的友方下标。
    pub(super) fn new(
        index: usize,
        source: UnitSource,
        unit: &'a Unit,
        mechanics: &'a mut Mechanics,
        after_install: &'a mut setup::AfterInstall,
    ) -> Self {
        Self {
            index,
            source,
            unit,
            mechanics,
            after_install,
        }
    }

    /// 持有者在最终友方名单和运行时单位数组中的下标。
    pub fn index(&self) -> usize {
        self.index
    }

    /// 本次安装的效果来源。
    pub fn source(&self) -> UnitSource {
        self.source
    }

    /// 持有者在本场战斗中的单位 ID。
    pub fn owner(&self) -> &str {
        &self.unit.id
    }

    /// 读取持有者当前的面板和已安装动作。
    pub fn unit(&self) -> &Unit {
        self.unit
    }

    /// 按单位下标和来源登记修饰器定义及可选状态规则，返回效果引用的完整 ID。
    /// 同一来源重复登记同名定义会报错。实际施加对象由效果指定。
    pub fn register_modifier(
        &mut self,
        local: &str,
        definition: ModifierDefinition,
        status: Option<StatusRule>,
    ) -> Result<String, String> {
        let name = self.source.scoped_name(local)?;
        let id = format!("unit.{}.{name}", self.index);
        self.mechanics
            .register_modifier(&id, definition, status)
            .map_err(|id| format!("duplicate modifier {id}"))?;
        Ok(id)
    }

    /// 登记复活时施加的队伍加速，使同档的速度快照在这些加速生效后取值。
    pub fn add_speed_aura(&mut self, trigger: Trigger) -> Result<(), String> {
        if trigger.event != BattleEvent::Revive {
            return Err("speed aura requires revive event".into());
        }
        self.add_trigger_at(0, trigger)?;
        self.after_install
            .after_speed_aura(self.mechanics.triggers.len());
        Ok(())
    }

    /// 按指定优先级登记持有者的触发器。
    ///
    /// 空 `owner` 自动填入当前单位 ID，指定其他持有者会报错。
    /// `subject` 保留调用方的事件主体筛选，因此可以监听队友的事件。
    pub fn add_trigger_at(&mut self, priority: i32, mut trigger: Trigger) -> Result<(), String> {
        if trigger.owner.is_empty() {
            trigger.owner.clone_from(&self.unit.id);
        } else if trigger.owner != self.unit.id {
            return Err(format!(
                "trigger owner {:?} does not match {:?}",
                trigger.owner,
                self.owner()
            ));
        }
        self.mechanics.register_trigger_at(priority, trigger);
        Ok(())
    }
}

impl VariableRegistrar for UnitSetup<'_> {
    fn variable(&mut self, name: &str, initial: f64) -> Result<VariableId, String> {
        let name = self.source.scoped_name(name)?;
        self.mechanics
            .variables_for(&self.unit.id)
            .variable(&name, initial)
    }
}
