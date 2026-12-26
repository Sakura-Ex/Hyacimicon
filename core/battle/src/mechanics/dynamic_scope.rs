//! 按单位和调用范围保存能力、任务模板的临时变量。
//!
//! 规则为每帧显式分配槽号，表达式和写入效果共用这组编号。每次调用退出时整帧释放。
use crate::model::UnitId;
use crate::variables::VariableId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 一次能力或任务模板调用的临时变量范围。
pub enum DynamicScope {
    /// 当前能力调用的临时变量范围。
    Ability,
    /// 当前任务模板调用的临时变量范围。
    TaskTemplate,
}

impl DynamicScope {
    /// 返回规则标识对应的稳定字符串，供诊断记录使用。
    #[cfg(feature = "diagnostics")]
    pub fn name(self) -> &'static str {
        match self {
            Self::Ability => "ability",
            Self::TaskTemplate => "task_template",
        }
    }
}

/// 归属于特定单位与调用范围的临时变量表。
#[derive(Clone)]
struct Frame {
    /// 本次调用所属的单位索引。
    owner: UnitId,
    /// 临时变量所属调用范围。
    scope: DynamicScope,
    /// 按槽号保存本次调用的值。跳过的槽保持未写入状态。
    values: Vec<Option<f64>>,
}

#[derive(Clone, Default)]
/// 临时调用帧栈，最内层匹配帧遮蔽外层调用。
pub(crate) struct ScopeFrames(Vec<Frame>);

impl ScopeFrames {
    /// 为 owner 的本次 scope 调用创建空变量帧。
    pub fn push(&mut self, owner: UnitId, scope: DynamicScope) {
        self.0.push(Frame {
            owner,
            scope,
            values: Vec::new(),
        });
    }
    /// 移除当前最内层调用帧。
    pub fn pop(&mut self) {
        self.0.pop();
    }
    /// 从最内层匹配 owner 与 scope 的帧中读取变量。
    pub fn get(&self, owner: UnitId, scope: DynamicScope, id: VariableId) -> Option<f64> {
        // 先确定调用帧，再查槽。内层帧未写入的槽也会遮蔽外层同号槽。
        self.0
            .iter()
            .rev()
            .find(|f| f.owner == owner && f.scope == scope)
            .and_then(|f| f.values.get(id.index()).copied().flatten())
    }
    /// 写入最内层匹配帧，缺少活动调用时返回错误。
    pub fn set(
        &mut self,
        owner: UnitId,
        scope: DynamicScope,
        id: VariableId,
        value: f64,
    ) -> Result<(), String> {
        let frame = self
            .0
            .iter_mut()
            .rev()
            .find(|f| f.owner == owner && f.scope == scope)
            .ok_or_else(|| format!("no active {scope:?} dynamic scope for owner"))?;
        let index = id.index();
        if index >= frame.values.len() {
            frame.values.resize(index + 1, None);
        }
        frame.values[index] = Some(value);
        Ok(())
    }
}
