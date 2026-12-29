//! 把状态声明分派给施加、属性查询、命中和持续伤害。各步骤只消费属于自己的输入。
//! [`PropertyChange::binding`] 同时决定求值单位和取值时机，建索引与执行共用这份分类。

use super::{Attribute, Element, Expression, HitFilter, HitStat, Layer, Property, PropertyChange};
use crate::dynamic_scope::DynamicScope;
use crate::mechanics::binding::{CapturePoint, ValueBinding};
use crate::model::UnitId;

/// 属性表达式的求值单位。状态传递后来源保持原值，持有者随实例变化。
pub(crate) enum Evaluator {
    Source,
    Holder,
}

impl Evaluator {
    pub(crate) fn unit(self, source: UnitId, holder: UnitId) -> UnitId {
        match self {
            Self::Source => source,
            Self::Holder => holder,
        }
    }
}

/// 需要来源面板的持续伤害公式。只记录建快照需要的参数，目标生命留到结算时读取。
#[derive(Clone, Copy)]
pub(crate) enum DotFormula {
    Attack,
    PerStack,
    TargetHp,
    CapPerStack { max_hp_percent: u16 },
    CapTotal { source_hp_percent: u32 },
}

/// 每名接收者独立决定沿用旧面板还是首次捕获。
#[derive(Clone)]
pub(crate) struct DotBinding<'a> {
    pub(crate) element: Element,
    /// 直接指定基础伤害时无需来源面板，也不限制元素。
    pub(crate) formula: Option<DotFormula>,
    pub(crate) amount: ValueBinding<&'a Expression>,
}

/// 借用声明中的表达式。只有施加时的普通贡献写入实例的每层数值表。
pub(crate) enum PropertyBinding<'a> {
    Contribution {
        property: Property,
        value: ValueBinding<&'a Expression>,
    },
    Conversion {
        target: Attribute,
        layer: Layer,
        evaluator: Evaluator,
        value: ValueBinding<&'a Expression>,
    },
    Hit {
        filter: HitFilter,
        stat: HitStat,
        value: ValueBinding<&'a Expression>,
    },
    Dot(DotBinding<'a>),
}

impl PropertyBinding<'_> {
    /// 建立属性索引时沿用查询所选的目标，实时转化不进入实例的固定贡献表。
    pub(super) fn attribute(&self) -> Option<Attribute> {
        match self {
            Self::Contribution { property, .. } => property.contribution_attribute(),
            Self::Conversion { target, .. } => Some(*target),
            Self::Hit { .. } | Self::Dot(_) => None,
        }
    }
}

impl PropertyChange {
    /// 命中和转化只在筛选通过后读取。持续伤害按目标捕获，其他贡献按整次施加捕获。
    pub(crate) fn binding(&self) -> PropertyBinding<'_> {
        use Property::*;
        let value = &self.value;
        let (element, formula) = match self.property {
            Conversion { target, layer } => {
                return PropertyBinding::Conversion {
                    target,
                    layer,
                    evaluator: Evaluator::Source,
                    value: ValueBinding::live(value),
                };
            }
            HolderConversion(target) => {
                return PropertyBinding::Conversion {
                    target,
                    layer: Layer::Extra,
                    evaluator: Evaluator::Holder,
                    value: ValueBinding::live(value),
                };
            }
            HitBonus { filter, stat } => {
                return PropertyBinding::Hit {
                    filter,
                    stat,
                    value: ValueBinding::live(value),
                };
            }
            Dot(element) | UnscaledDot(element) => (element, Some(DotFormula::Attack)),
            FormulaDot(element) => (element, Some(DotFormula::PerStack)),
            BaseDamageDot(element) => (element, None),
            MaxHpBleed => (Element::Physical, Some(DotFormula::TargetHp)),
            CappedBleed { max_hp_percent } => (
                Element::Physical,
                Some(DotFormula::CapPerStack { max_hp_percent }),
            ),
            TotalCappedBleed { source_hp_percent } => (
                Element::Physical,
                Some(DotFormula::CapTotal { source_hp_percent }),
            ),
            property => {
                return PropertyBinding::Contribution {
                    property,
                    value: ValueBinding::Snapshot(CapturePoint::ModifierApplication, value),
                };
            }
        };
        // 只有直接传入的任务槽会在同源刷新时替换倍率。固定基础伤害始终沿用首次数值。
        let point = match (formula, value) {
            (
                Some(_),
                Expression::ScopedVariable {
                    scope: DynamicScope::TaskTemplate,
                    ..
                },
            ) => CapturePoint::DotInstall,
            _ => CapturePoint::DotFirstInstall,
        };
        PropertyBinding::Dot(DotBinding {
            element,
            formula,
            amount: ValueBinding::Snapshot(point, value),
        })
    }
}
