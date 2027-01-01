use super::{
    CharacterId, ChoiceError, EnvironmentId, EquipmentBoxKind, EquipmentKind, OpeningError,
    TwoStarTrial,
};

/// 开局或刷新失败的具体原因。失败时保留菜单和版本，可修正输入后重试。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvironmentError {
    /// 开局选择的身份、候选或刷新次数不符。
    Selection(SelectionError),
    /// 开局目录或回放缺少当前环境所需的输入。
    Missing(RequiredInput),
    /// 词缀列表与本次指定的禁用目标不一致。
    Affix(AffixError),
    /// 环境专属的回放值超出范围或与目录不符。
    Replay(ReplayError),
    /// 标准开局检查未通过，包含具体阵容或站位错误。
    Opening(OpeningError),
    /// 环境有关联记录，但缺少该赛季的可用规则。
    Unsupported(EnvironmentId),
}

/// 开局选择的身份、候选或刷新次数不符。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionError {
    /// 赛季与环境编号没有关联。
    OutsideSeason(EnvironmentId),
    /// 本次待选已成功开局。
    AlreadyConfirmed,
    /// 动作属于另一份菜单。
    WrongSelection,
    /// 动作引用了刷新前的版本。
    StaleRevision,
    /// 当前三项中找不到该候选编号。
    UnknownOption,
    /// 未解锁全盘刷新，或已经使用过。
    RefreshSpent,
    /// 刷新候选重复了首屏环境或同屏另一项。
    DuplicateEnvironment(EnvironmentId),
    /// 候选结构与刷新规则冲突。
    Menu(ChoiceError),
}

/// 开局目录或回放缺少当前环境所需的输入。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequiredInput {
    /// 跨位面保留免费刷新的规则。
    RefreshPolicy,
    /// 每次正式入场选中的费用。
    RotationCosts,
    /// 按发牌次序和货位记录的二星机会。
    TwoStarTrials,
    /// 蓝海揭晓的实际环境编号。
    BlueOceanResult,
    /// 开局生成的词缀列表。
    EnemyAffixes,
    /// 开局实际禁用的词缀编号。
    DisabledAffix,
    /// 三个位面的晶矿品质。
    CrystalQualities,
    /// 概念礼包与初始余额的合计方式。
    ConceptBalance,
    /// 开局角色目录中的赛季角色绑定。
    S2Roles,
    /// 合约星徽和首领奖励记录。
    ContractDraws,
    /// 佩佩的星徽与转移记录。
    PeppyReplay,
    /// 命运礼物的内容。
    Gift,
    /// 获赠角色与逐次成长记录。
    GrowthReplay,
    /// 英雄登场的五费角色。
    Hero,
    /// 开局招募的四费角色。
    Recruit,
    /// 没有可供指定装备箱抽取的候选。
    BoxOffers(EquipmentBoxKind),
    /// 装备定义缺失或类别与规则要求不符。
    Equipment {
        definition: u32,
        expected: EquipmentKind,
    },
}

/// 词缀列表与本次指定的禁用目标不一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AffixError {
    /// 无法识别的敌人词缀编号。
    UnknownEnemyAffix(u32),
    /// 开局列表中的重复编号。
    DuplicateEnemyAffix(u32),
    /// 指定禁用的词缀未生成或已被吸收。
    AffixNotGenerated(u32),
}

/// 环境专属的回放值超出范围或与目录不符。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayError {
    /// 发牌次数或货位越界。
    TwoStarTrial(TwoStarTrial),
    /// 轮换费用不在一至五费范围内。
    RotationCost { entry: usize, cost: u8 },
    /// 蓝海的目标又指向蓝海。
    RecursiveBlueOcean,
    /// 概念礼包中固定角色的赛季编号不匹配。
    WrongConceptRole { expected: u32, actual: u32 },
    /// 角色不属于本次礼包的可选范围。
    ConceptDraw(CharacterId),
    /// 合约星徽没有对应的赛季成员表。
    ContractEmblem(u32),
    /// 该位面奖励的角色不属于合约星徽。
    ContractMember { plane: u8, character: CharacterId },
    /// 佩佩携带的装备不属于可用星徽。
    PeppyEmblem(u32),
    /// 转移记录指向无效槽位。
    PeppyTransfer(usize),
    /// 礼物中的奖励与开局目录不符。
    Gift,
    /// 获赠角色的费用、星级上限或赛季定位不符合成长要求。
    GrowthRecruit(CharacterId),
    /// 增量数量与起算节点不符。
    GrowthLength { expected: usize, actual: usize },
    /// 指定入场序号的属性增量为零。
    EmptyGrowthGain { entry: usize },
    /// 角色不满足五费及二星上限要求。
    Hero(CharacterId),
    /// 角色不在四费目录中。
    Recruit(CharacterId),
}
