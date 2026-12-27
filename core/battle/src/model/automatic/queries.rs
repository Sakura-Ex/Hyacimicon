// 4.8.0 1d1c113d 第二季前后台。配置名用于离线转换，运行时按枚举分派。
#[derive(Clone, Copy)]
pub(crate) enum Binding {
    State,
    Team,
    Draw,
    Role,
    Unknown,
    Target(&'static str),
    Actor(&'static str),
    Layers(&'static str),
    OwnLayers(&'static str),
    Variable(&'static str),
    Average(&'static str),
    Sum(&'static str),
}
macro_rules! queries {
    ($( $key:ident, $name:literal, $note:literal, $route:ident; )*) => {
        /// 单次自动决策的输入。施放者、当前候选和有序候选集由决策阶段提供。
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        pub enum AutoQuery { $( #[doc=$note] $key, )* }
        impl AutoQuery {
            /// 4.8 第二季配置名及来源说明，供转换器逐项核对。
            pub const ALL: &'static [(Self,&'static str,&'static str)] = &[$((Self::$key,$name,$note),)*];
            pub(crate) fn binding(self)->Binding {
                match self {$(Self::$key=>queries!(@route $route $note),)*}
            }
        }
    };
    (@route State $note:literal)=>{Binding::State};
    (@route Team $note:literal)=>{Binding::Team};
    (@route Draw $note:literal)=>{Binding::Draw};
    (@route Role $note:literal)=>{Binding::Role};
    (@route Unknown $note:literal)=>{Binding::Unknown};
    (@route $kind:ident $note:literal)=>{Binding::$kind($note)};
}
queries! {
    Higher, "HigherPriority", "目标高优先标记", State;
    Lower, "LowerPriority", "目标低优先标记", State;
    Strength, "GetStrengthLevel", "普通、精英、首领强度", State;
    Weakness, "SourceWeaknessCompare", "当前攻击属性命中自然或附加弱点", State;
    Broken, "TargetFlag_Break", "目标弱点击破", State;
    HpRatio, "Ratio_CurrentHP_MaxHP", "目标当前生命比例", State;
    Overheal, "OverhealPriority", "溢出治疗（目标标签、治疗战技、至少两点、全队半血以上）", State;
    Random01, "SourceRandom01", "每个候选的独立随机值", Draw;
    Chaos, "Chaos", "混乱选敌暂按未触发，允许显式提供0或1", State;
    PreferBasic, "PreferBasic", "施放者普攻优先", State;
    Spend, "AllowsSpending", "施放者当前动作留点检查", State;
    PreferSkill, "PreferSkill", "施放者战技优先", State;
    Flag900, "ActorFlag900", "cyrene.wait_for_blessing", Actor;
    ReadyRatio, "SourceSPNeedRatio", "普通能量或独立终结技资源进度", State;
    WaitBuff, "WaitForBuff", "首次增益战技等待", State;
    Points, "BattleGlobalData_TeamBoostPoint", "施放者所在侧战技点", State;
    Neighbours, "BattleGlobalData_TargetNeighbourCount", "合法候选中的相邻人数", State;
    Lowest, "FirstLowestSelectableHp", "同血量取候选中首位", State;
    CarryDraw, "CarrySquaredDraw", "输出权重平方抽选", Draw;
    Stance, "Property_CurrentStance", "目标剩余韧性", State;
    Knot, "ModifierDefault_MAvatar_Acheron_00_PassiveFlag01", "acheron.knot", Layers;
    Carry, "TargetSourceAITag_DamageCarry", "目标输出标签", Team;
    TeamReserve, "AllTeamMemberCombineLightMax_TargetSourceAITag_AdvancedBPReserve", "存活队员中有高耗点标签", State;
    Debuffs, "ModifierTypeNumber_Debuff", "目标负面状态数", State;
    Enemies, "BattleGlobalData_EnemyAlive", "存活敌人数", State;
    TeamHp, "AllTeamMemberCombineLightMin_Ratio_CurrentHP_MaxHP", "存活队员最低生命比例", State;
    DptShare, "SourceValueInTeamRatio_DPT", "敌人当前可见伤害占比", State;
    EnergyRatio, "Ratio_CurrentSP_MaxSP", "目标普通能量比例", State;
    Assist, "AssistAvailable", "助战技可用性", State;
    Path, "GetAvatarBaseType", "第二季命途评分档（欢愉9，其余0）", Team;
    SelfTarget, "SourceTargetIsActor", "目标为施放者", State;
    PowerShare, "SourceValueInTeamRatio_FormulaTotalPower", "目标战力权重占比（沿用回能拉条口径）", Team;
    Controlled, "TargetFlag_STAT_CTRL", "目标处于控制状态", State;
    TwoPoints, "ActorHas_MAvatar_GridFight_2011_BPTeamAttacker_2BP_TAG", "仅第一季2011第二战力且羁绊等级至少2，第二季为零", State;
    EmptyPoints, "ActorHas_MAvatar_GridFight_2011_BPTeamAttacker_EmptyBP_TAG", "仅第一季2011第二战力且羁绊等级至少3，第二季为零", State;
    Reserve, "ActorSourceAITag_AdvancedBPReserve", "施放者高耗点标签", State;
    MaxCarry, "AllTeamMemberCombineLightMax_TargetSourceAITag_DamageCarry", "存活队员最大输出标签", Team;
    AttackDraw, "Draw_DamageNeedAttack_0_1_2_0_1_0_false_false", "攻击收益抽选", Draw;
    EmptyScore, "EmptyGroupScore", "空评分组默认分", Unknown;
    CarryShare, "SourceValueInTeamRatio_AITag_DamageCarry", "目标输出标签占存活队员总值的比例", Team;
    Bleed, "TargetFlag_STAT_DOT_Bleed", "裂伤", State;
    EvernightMode, "ActorHas_MAvatar_Evernight_00_UltraMode", "长夜月强化状态", Role;
    HimekoRank, "ActorHas_MAvatar_HimekoNova_00_Rank06", "六魂姬子·启行", State;
    HimekoPower, "ActorSourceDynamicValue_HimekoNova_PowerCount", "himeko_departure.source", Variable;
    SummonDraw, "Draw_HadServant_0_1_2_0_1_1_false_true", "召唤物偏好抽选", Draw;
    Interpretation, "ModifierLayer_MAvatar_TheHerta_00_Passive_MagicMark", "the_herta.interpretation", Layers;
    Burn, "TargetFlag_STAT_DOT_Burn", "灼烧", State;
    Shock, "TargetFlag_STAT_DOT_Electric", "触电", State;
    WindShear, "TargetFlag_STAT_DOT_Poison", "风化", State;
    MaxCost, "TargetSourceMaxTeamBPCost", "目标动作最大实际耗点（星期日只区分零和正值）", State;
    Highest, "ActorHas_MAvatar_GridFight_2011_BPTeam_HighestPower_Tag", "施放者最高战力羁绊标记", State;
    WithSpriteCarry, "RetargetTargetAndServant_TargetSourceAITag_DamageCarry", "主人和忆灵的输出标签合并方式", Unknown;
    Dot, "TargetFlag_STAT_DOT", "持续伤害标记", State;
    Anaxa, "TargetHas_MAvatar_Anaxa_00_Passive_Mark", "那刻夏质性揭露", Role;
    Debt, "TargetHas_MAvatar_Topaz_BETargetTag", "topaz.debt", Target;
    HasSummon, "TargetSourceAITag_HadServant", "第二季目标的HadServant标签（-325110748）", State;
    NoCharge, "TargetSourceAITag_NoNeedCharge", "无需充能标签", State;
    LingShi, "AllTeamMemberCombineLightMax_TargetHas_MAvatar_Nihilux_10_Skill02_Buff_LingShi", "阿哈队伍中存在令使", State;
    HeavySummonDraw, "Draw_HadServant_0_8_2_0_1_1_false_true", "召唤物偏好抽选（参数8）", Draw;
    Thread, "TargetHas_MAvatar_Aglaea_00_GoldenSword_Mark", "阿格莱雅当前金织线目标", State;
    Taunt, "TargetHas_MCommon_CTRL_Taunt", "目标被嘲讽", State;
    AnaxaTrace, "ActorHas_MAvatar_Anaxa_00_SkillTree02_Sub", "那刻夏额外能力", Role;
    AventurineRank, "ActorHas_MAvatar_Aventurine_Rank02_Mark", "砂金二魂", State;
    JadeRank, "ActorHas_MAvatar_Jade_00_Rank06_Check", "翡翠六魂", State;
    Song, "ActorHas_MAvatar_Robin_00_Skill02_DmgUpCasterListener", "robin.song", Actor;
    Scales, "ActorSourceDynamicValue_BPExChange", "imbibitor_lunae.scales", OwnLayers;
    Enhance, "ActorSourceDynamicValue_CurEnhance", "波提欧强化档", Role;
    AttackTime, "ActorSourceDynamicValue_Lingsha_AttackTime", "lingsha.remaining", Variable;
    Scourge, "ActorSourceDynamicValue_Skill22_Energy", "phainon.scourge", Variable;
    SummonCount, "ActorSourceValue_SummonCount", "风堇的小伊卡在场数", State;
    Vulnerable, "AllTargetCombineDefaultAvg_TargetHas_MAvatar_Harscyline_00_AllDamageTypeTakenRatio", "hysilens.vulnerability", Average;
    Selectable, "BattleGlobalData_SelectableEnemyAlive", "可选敌人数", State;
    CritDraw, "Draw_DamageNeedNoCrit_0_1_2_0_1_0_true_false", "暴击收益抽选", Draw;
    Buffs, "ModifierTypeNumber_Buff", "目标增益状态数", State;
    Delay, "Property_ActionDelay", "目标剩余行动值", State;
    SpecialMax, "Property_MaxSpecialSP", "目标独立终结技资源门槛", State;
    KeepDelay, "RetargetAllDark_TargetFlag_STAT_AITargetKeepActionDelay", "敌方存在保留行动延迟标记", State;
    SkillWeight, "SourceMaxSkillTagWeight", "目标最高技能标签权重", Team;
    Shield, "TargetHas_MAvatar_Aventurine_StackableShield", "砂金施放的坚垣筹码", State;
    Duel, "TargetHas_MAvatar_Boothill_00_DuelTarget", "波提欧决斗目标", Role;
    Burden, "TargetHas_WMAvatar_Hanya_BpZhanYin", "hanya.burden", Target;
    Marks, "AllTargetCombineDefaultSum_TargetHas_MAvatar_Klara_00_BPSkill_Revenge", "clara.mark", Sum;
    PlainDraw, "Draw_None_0_0_2_0_1_0_false_true", "无附加标签的抽选", Draw;
    BreakEffect, "Property_BreakDamageAddedRatio", "目标击破特攻", State;
    LightActor, "RetargetLight_SourceTargetIsActor", "知更鸟检查行动条首位时的重定向规则", Unknown;
    EvernightPassive, "TargetHas_MAvatar_GridFight_Evernight_00_PC_PassiveSkill01", "长夜月赛季被动", Role;
    Bait, "TargetHas_MAvatar_GridFight_S2_Ashveil_00_Skill02_Debuff", "ashveil.bait", Target;
    RobinLock, "TargetHas_MAvatar_RobinS_00_Rank06_Skill03_AITargetLock", "robin_sp.ai_lock", Target;
    Advanced, "TargetHas_MBattleEvent_GridFight_S2_Sunday_10_Skill02_JustAdvanced", "sunday.just_advanced", Target;
    Fugue, "ActorHas_MAvatar_GridFight_S2_Fugue_00_BPSkillBuffListen", "fugue.torrid", Actor;
    Riddle, "ActorHas_MAvatar_GridFight_S2_Sparkle_00_Riddle", "sparkle.riddle", Actor;
    Link, "ActorHas_MAvatar_GridFight_S2_Sunday_10_Skill03_Link_ForCaster", "sunday.link", Actor;
    Revelation, "ActorHas_MAvatar_GridFight_S2_Tribbie_00_DivineRevelation", "tribbie.revelation", Actor;
    EventSprite, "IsBattleEventServant", "后台战斗事件持有的忆灵", State;
    Sprite, "IsServant", "忆灵身份", State;
    FrontPower, "Property_ExtraTotalFrontPower", "目标当前前台战力", State;
    Blessed, "TargetHas_MAvatar_GridFight_S2_Sunday_10_Skill03_Link_Speed", "sunday.blessed", Target;
    Cerydra, "TargetHas_MBattleEvent_GridFight_S2_Cerydra_00_Skill02_Target", "刻律德菈战技目标", Role;
    EventRobinLock, "TargetHas_MBattleEvent_GridFight_S2_RobinS_00_Rank06_Skill03_AITargetLock", "robin_sp.ai_lock", Target;
    EventBlessed, "TargetHas_MBattleEvent_GridFight_S2_Sunday_10_Skill03_Link_Speed", "sunday.blessed", Target;
    EventDebt, "TargetHas_MBattleEvent_GridFight_S2_Topaz_BETargetTag", "topaz.debt", Target;
    Origin, "TargetHas_MGridFight_Origin_200402_Grid_Bonus", "200402入场加成（两人前台首格，四人起另含后台首格）", State;
}
