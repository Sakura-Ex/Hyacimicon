//! 先解析实际环境，再按开局展示顺序处理词缀，最后核对回放与装备目录。
use super::*;
use EnvironmentError::{Affix, Missing, Replay};

impl ActiveEnvironment {
    pub(super) fn resolve<const N: usize>(
        selected: EnvironmentId,
        opening: &StandardOpening<N>,
        inputs: &EnvironmentInputs,
        simulate: bool,
    ) -> Result<Self, EnvironmentError> {
        let id = inputs.target(selected)?;
        let mut affixes = inputs.checked_enemy_affixes()?;
        let original_affixes = affixes.as_deref().map(Arc::<[u32]>::from);
        let absorbed = affixes.as_deref().map_or(0, absorbed_prefix);
        if let Some(list) = &mut affixes {
            list.drain(..absorbed);
        }
        let effect = if id.portal_id == 146 {
            inputs.disable_affix(&mut affixes, absorbed, simulate)?
        } else {
            inputs.effect(id, opening, simulate)?
        };
        inputs.check_equipment(&effect)?;
        Ok(Self {
            selected,
            id,
            affixes: if absorbed == 0 && !matches!(effect, Effect::DisableAffix(_)) {
                original_affixes.clone()
            } else {
                affixes.map(Arc::from)
            },
            original_affixes,
            effect,
        })
    }
}

impl EnvironmentInputs {
    fn target(&self, selected: EnvironmentId) -> Result<EnvironmentId, EnvironmentError> {
        if selected.portal_id != 113 {
            return Ok(selected);
        }
        let portal_id = self
            .blue_ocean_result
            .ok_or(Missing(RequiredInput::BlueOceanResult))?;
        let target = EnvironmentId {
            portal_id,
            ..selected
        };
        if target == selected {
            return Err(Replay(ReplayError::RecursiveBlueOcean));
        }
        target.check_season()?;
        Ok(target)
    }

    fn disable_affix(
        &self,
        affixes: &mut Option<Vec<u32>>,
        absorbed: usize,
        simulate: bool,
    ) -> Result<Effect, EnvironmentError> {
        if simulate && affixes.as_ref().is_some_and(Vec::is_empty) {
            return Ok(Effect::NoAffixes);
        }
        let id = self
            .disabled_affix
            .ok_or(Missing(RequiredInput::DisabledAffix))?;
        check_enemy_affix(id)?;
        let ids = affixes
            .as_mut()
            .ok_or(Missing(RequiredInput::EnemyAffixes))?;
        let slot = ids
            .iter()
            .position(|&item| item == id)
            .ok_or(Affix(AffixError::AffixNotGenerated(id)))?;
        ids.remove(slot);
        Ok(Effect::DisableAffix(DisabledAffix {
            id,
            slot: slot + absorbed,
        }))
    }

    fn rotation(&self, simulate: bool) -> Result<Rotation, EnvironmentError> {
        if simulate {
            return Ok(Rotation {
                current: 1,
                costs: None,
            });
        }
        let costs = self
            .rotation_trial_costs
            .ok_or(Missing(RequiredInput::RotationCosts))?;
        for (index, &cost) in costs.iter().enumerate() {
            if !(1..=5).contains(&cost) {
                return Err(Replay(ReplayError::RotationCost {
                    entry: index + 1,
                    cost,
                }));
            }
        }
        Ok(Rotation {
            current: costs[0],
            costs: Some(costs),
        })
    }

    fn check_equipment(&self, effect: &Effect) -> Result<(), EnvironmentError> {
        let required_equipment = match *effect {
            Effect::Concept(pack, _) => Some((pack.equipment, EquipmentKind::Basic)),
            Effect::Diamond(definition) => Some((definition, EquipmentKind::Diamond)),
            Effect::Contract(ContractDraws {
                emblem: definition, ..
            })
            | Effect::Emblem(definition) => Some((definition, EquipmentKind::StarEmblem)),
            _ => None,
        };
        if let Some((definition, expected)) = required_equipment
            && self.equipment.kind(definition) != Some(expected)
        {
            return Err(Missing(RequiredInput::Equipment {
                definition,
                expected,
            }));
        }
        let box_kind = match *effect {
            Effect::Boxes { kind, .. } => Some(kind),
            Effect::Diamond(_) => Some(EquipmentBoxKind::Basic),
            _ => None,
        };
        if let Some(kind) = box_kind
            && !self.equipment.can_offer_box(kind)
        {
            return Err(Missing(RequiredInput::BoxOffers(kind)));
        }
        Ok(())
    }

    fn effect<const N: usize>(
        &self,
        id: EnvironmentId,
        opening: &StandardOpening<N>,
        simulate: bool,
    ) -> Result<Effect, EnvironmentError> {
        use crate::route::NodeId;
        use EnvironmentRoute::{ExtraInvestment, Quality};
        use InvestmentQuality::{Gold, Prismatic, Silver};
        Ok(match id.portal_id {
            101 => Effect::Boxes {
                plane: 0,
                kind: EquipmentBoxKind::Basic,
                count: 2,
            },
            102 => Effect::Boxes {
                plane: 1,
                kind: EquipmentBoxKind::Privilege,
                count: 1,
            },
            103 => Effect::CoinCrystals(
                self.crystal_qualities
                    .ok_or(Missing(RequiredInput::CrystalQualities))?,
            ),
            104 => Effect::Arena,
            105 => Effect::Route(EnvironmentRoute::Trotters(TrotterTheme::Normal)),
            106 => Effect::SecondHand {
                scope: CountedRefreshes::AllManual,
            },
            107 => Effect::Route(EnvironmentRoute::SupplyBeforeBoss),
            108 => Effect::Route(EnvironmentRoute::TwoSupplyItems),
            109 => {
                let character = self.recruit.ok_or(Missing(RequiredInput::Recruit))?;
                if !opening.catalog.tier_range(3).contains(&character.index()) {
                    return Err(Replay(ReplayError::Recruit(character)));
                }
                Effect::Recruit(character)
            }
            110 => Effect::Route(Quality(QualityRule::Always(Prismatic))),
            111 => Effect::Route(Quality(QualityRule::Always(Gold))),
            112 => Effect::Route(Quality(QualityRule::Always(Silver))),
            114 => Effect::Rotation(self.rotation(simulate)?),
            115 => Effect::Peppy(peppy::Companion::resolve(4, self, false)?),
            116 => Effect::Peppy(peppy::Companion::resolve(7, self, simulate)?),
            117 => Effect::Route(EnvironmentRoute::ThirdPlaneEncounters),
            118 => {
                let draws = self.contract.ok_or(Missing(RequiredInput::ContractDraws))?;
                draws.check_members(&opening.catalog)?;
                Effect::Contract(draws)
            }
            119 => Effect::Route(EnvironmentRoute::Trotters(TrotterTheme::Super)),
            120 => Effect::LongTerm,
            121 if simulate => Effect::TwoStar(Box::new(two_star::TwoStarShelf::random())),
            121 => {
                let trials = self
                    .two_star_trials
                    .as_ref()
                    .ok_or(Missing(RequiredInput::TwoStarTrials))?;
                Effect::TwoStar(Box::new(two_star::TwoStarShelf::new(
                    trials,
                    opening.layout.offers,
                )?))
            }
            122 => Effect::Route(ExtraInvestment(NodeId(2, 6))),
            123 => Effect::Route(Quality(QualityRule::PrismaticAt(NodeId(1, 3)))),
            124 => Effect::Route(Quality(QualityRule::PrismaticAt(NodeId(3, 2)))),
            131 => Effect::Diamond(350601),
            132 => Effect::Diamond(350602),
            133 => Effect::Hero {
                unit: None,
                remaining: 19,
            },
            134 => {
                let contents = self
                    .gift_contents
                    .as_deref()
                    .ok_or(Missing(RequiredInput::Gift))?;
                if !CrystalReward::valid_contents(contents, &opening.catalog, &self.equipment) {
                    return Err(Replay(ReplayError::Gift));
                }
                Effect::Gift {
                    remaining: 12,
                    contents: contents.into(),
                }
            }
            135 => Effect::Route(Quality(QualityRule::Mixed)),
            136 | 137 => Effect::Growth {
                unit: None,
                replay: GrowthReplay::resolve(id.portal_id, &opening.catalog, self)?,
                count: 0,
            },
            138 => Effect::Experience,
            144 => Effect::TalentReserve,
            145 => Effect::Evolution(Default::default()),
            147 => Effect::Route(EnvironmentRoute::StrategyMaster),
            149 => Effect::Spotlight(crate::spotlight::Environment::Early),
            151 => Effect::Spotlight(crate::spotlight::Environment::Purchase),
            150 => Effect::FreeRefreshes {
                policy: self
                    .unused_refreshes
                    .ok_or(Missing(RequiredInput::RefreshPolicy))?,
            },
            152 => Effect::RookieVeterans,
            portal @ 2100..=2199 => Effect::Emblem(
                crate::generated_run_catalog::invitation_emblem(portal)
                    .ok_or(EnvironmentError::Unsupported(id))?,
            ),
            _ => Effect::Concept(
                id.concept_pack().ok_or(EnvironmentError::Unsupported(id))?,
                self.concept_balance
                    .ok_or(Missing(RequiredInput::ConceptBalance))?,
            ),
        })
    }
}
