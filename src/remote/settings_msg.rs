//! Wire types for the remote settings editor: the `settings` message the PC
//! sends and the typed payloads of the phone's `set_*` commands.
//!
//! Only shape and types are checked here. Value ranges, busy state and the
//! battle-step rule are checked when the change is applied (UI thread), so the
//! ack can carry a translated message.

use serde::de::IntoDeserializer;
use serde::{Deserialize, Serialize};

use crate::routine::{Action, DiamondHourglassSettings, EmporiumSettings, Routine};

/// Battle options shared by every battle action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BattleDto {
    pub suggested: bool,
    pub current_first: bool,
    pub skip_manual: bool,
    pub max_formations: u32,
    pub attempts_per_formation: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AfkStagesPatch {
    pub season: bool,
    pub normal: bool,
    pub battle: BattleDto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegendTrialPatch {
    pub towers: [bool; 4],
    pub battle: BattleDto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnionCampaignPatch {
    pub battle: BattleDto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DurasTrialsPatch {
    pub sweep: bool,
    pub battle: BattleDto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArenaPatch {
    pub attempts: u32,
    pub claim_free: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpponentDto {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupremeArenaPatch {
    pub attempts: u32,
    pub opponent: OpponentDto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DreamRealmPatch {
    pub battle_limit: u32,
    pub spend_gold: bool,
}

/// The complete new settings of one remote action (spec §7). There is no
/// `daily` variant: the Daily routine has its own command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "a", content = "v", rename_all = "snake_case")]
pub enum ActionPatch {
    AfkStages(AfkStagesPatch),
    LegendTrial(LegendTrialPatch),
    UnionCampaign(UnionCampaignPatch),
    DurasTrials(DurasTrialsPatch),
    Arena(ArenaPatch),
    SupremeArena(SupremeArenaPatch),
    DreamRealm(DreamRealmPatch),
}

impl ActionPatch {
    /// Builds the patch from the `a` and `v` wire fields. Missing or unknown
    /// fields, an unknown action id and `daily` are all `None`.
    pub fn from_wire(a: &str, v: serde_json::Value) -> Option<Self> {
        serde_json::from_value(serde_json::json!({ "a": a, "v": v })).ok()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmporiumDto {
    pub diamonds: u32,
    pub pal_coins: u32,
    pub dream_fragments: u32,
    pub full_price_affinity: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiamondDto {
    pub purchases: u32,
    pub budget: u32,
}

impl From<&EmporiumSettings> for EmporiumDto {
    fn from(e: &EmporiumSettings) -> Self {
        Self {
            diamonds: e.diamonds,
            pal_coins: e.pal_coins,
            dream_fragments: e.dream_fragments,
            full_price_affinity: e.full_price_affinity,
        }
    }
}

impl From<&DiamondHourglassSettings> for DiamondDto {
    fn from(d: &DiamondHourglassSettings) -> Self {
        Self {
            purchases: d.purchases,
            budget: d.budget,
        }
    }
}

/// A whole routine: Daily or a custom one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutineDto {
    pub steps: Vec<String>,
    pub emporium: EmporiumDto,
    pub diamond: DiamondDto,
}

impl RoutineDto {
    /// Maps the step ids (the `Action` serde names) to a [`Routine`]. An
    /// unknown id is an error. Which steps are allowed is not checked here.
    pub fn to_routine(&self) -> Result<Routine, String> {
        let steps = self
            .steps
            .iter()
            .map(|id| {
                Action::deserialize(id.as_str().into_deserializer())
                    .map_err(|_: serde::de::value::Error| format!("unknown step: {id}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Routine {
            steps,
            diamond_hourglasses: DiamondHourglassSettings {
                purchases: self.diamond.purchases,
                budget: self.diamond.budget,
            },
            emporium: EmporiumSettings {
                diamonds: self.emporium.diamonds,
                pal_coins: self.emporium.pal_coins,
                dream_fragments: self.emporium.dream_fragments,
                full_price_affinity: self.emporium.full_price_affinity,
            },
            // Not edited on the phone; the app keeps its own values.
            homestead: crate::routine::HomesteadSettings::default(),
        })
    }
}

/// The `v` of `set_routine`: `id` absent or null creates a new routine.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetRoutineBody {
    #[serde(default)]
    pub id: Option<u32>,
    pub name: String,
    pub steps: Vec<String>,
    pub emporium: EmporiumDto,
    pub diamond: DiamondDto,
}

/// One custom routine in the `settings` message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineEntry {
    pub id: u32,
    pub name: String,
    pub steps: Vec<String>,
    pub emporium: EmporiumDto,
    pub diamond: DiamondDto,
}

/// One step the phone may show, with its label in the PC's language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    pub label: String,
    pub category: String,
    /// Allowed as a step of a custom routine.
    pub custom: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SettingsMessage {
    pub t: String,
    pub s: String,
    pub q: u64,
    pub time: u64,
    pub ver: String,
    pub proto: u32,
    /// Counter bumped on every settings change in this session.
    pub rev: u64,
    pub busy: bool,
    /// Per remote action id, its fields (spec §7).
    pub actions: serde_json::Map<String, serde_json::Value>,
    pub daily: RoutineDto,
    pub routines: Vec<RoutineEntry>,
    pub catalog: Vec<CatalogEntry>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::protocol::{MAX_OUTGOING_PLAINTEXT, PROTO};
    use crate::routine::custom_routine_allows;

    fn battle() -> serde_json::Value {
        serde_json::json!({"suggested":true,"current_first":false,"skip_manual":true,
            "max_formations":3,"attempts_per_formation":2})
    }

    #[test]
    fn every_action_patch_parses() {
        let cases = [
            (
                "afk_stages",
                serde_json::json!({"season":true,"normal":false,"battle":battle()}),
            ),
            (
                "legend_trial",
                serde_json::json!({"towers":[true,false,true,false],"battle":battle()}),
            ),
            ("union_campaign", serde_json::json!({"battle":battle()})),
            (
                "duras_trials",
                serde_json::json!({"sweep":true,"battle":battle()}),
            ),
            ("arena", serde_json::json!({"attempts":3,"claim_free":true})),
            (
                "supreme_arena",
                serde_json::json!({"attempts":4,"opponent":"middle"}),
            ),
            (
                "dream_realm",
                serde_json::json!({"battle_limit":12,"spend_gold":false}),
            ),
        ];
        for (a, v) in cases {
            assert!(ActionPatch::from_wire(a, v).is_some(), "{a}");
        }
        assert_eq!(
            ActionPatch::from_wire("arena", serde_json::json!({"attempts":3,"claim_free":true})),
            Some(ActionPatch::Arena(ArenaPatch {
                attempts: 3,
                claim_free: true
            }))
        );
    }

    #[test]
    fn action_patch_rejects_bad_shapes() {
        let arena = |v| ActionPatch::from_wire("arena", v);
        assert!(arena(serde_json::json!({"attempts":3})).is_none());
        assert!(arena(serde_json::json!({"attempts":3,"claim_free":true,"x":1})).is_none());
        assert!(arena(serde_json::json!({"attempts":-1,"claim_free":true})).is_none());
        let bad_battle = serde_json::json!({"battle":{"suggested":true}});
        assert!(ActionPatch::from_wire("union_campaign", bad_battle).is_none());
        let extra = serde_json::json!({"battle":{"suggested":true,"current_first":false,
            "skip_manual":true,"max_formations":3,"attempts_per_formation":2,"z":1}});
        assert!(ActionPatch::from_wire("union_campaign", extra).is_none());
        let daily = serde_json::json!({"attempts":3,"claim_free":true});
        assert!(ActionPatch::from_wire("daily", daily.clone()).is_none());
        assert!(ActionPatch::from_wire("fishing", daily).is_none());
        let opponent = serde_json::json!({"attempts":4,"opponent":"top"});
        assert!(ActionPatch::from_wire("supreme_arena", opponent).is_none());
        let towers = serde_json::json!({"towers":[true,false],"battle":battle()});
        assert!(ActionPatch::from_wire("legend_trial", towers).is_none());
    }

    fn dto(steps: &[&str]) -> RoutineDto {
        RoutineDto {
            steps: steps.iter().map(|s| s.to_string()).collect(),
            emporium: EmporiumDto {
                diamonds: 100_000,
                pal_coins: 100_000,
                dream_fragments: 100_000,
                full_price_affinity: true,
            },
            diamond: DiamondDto {
                purchases: 10,
                budget: 5000,
            },
        }
    }

    #[test]
    fn routine_dto_maps_step_ids() {
        let dto: RoutineDto = serde_json::from_value(serde_json::json!({
            "steps":["afk_rewards","afk_stages"],
            "emporium":{"diamonds":1,"pal_coins":2,"dream_fragments":3,"full_price_affinity":true},
            "diamond":{"purchases":2,"budget":60}
        }))
        .unwrap();
        let routine = dto.to_routine().unwrap();
        assert_eq!(routine.steps, vec![Action::AfkRewards, Action::AfkStages]);
        assert_eq!(routine.emporium.pal_coins, 2);
        assert_eq!(routine.diamond_hourglasses.budget, 60);
        assert!(dto_with("nope").to_routine().is_err());
    }

    fn dto_with(step: &str) -> RoutineDto {
        dto(&[step])
    }

    #[test]
    fn set_routine_body_id_is_optional() {
        let base = serde_json::json!({"name":"x","steps":[],
            "emporium":{"diamonds":0,"pal_coins":0,"dream_fragments":0,"full_price_affinity":false},
            "diamond":{"purchases":1,"budget":50}});
        let body: SetRoutineBody = serde_json::from_value(base.clone()).unwrap();
        assert_eq!(body.id, None);
        let mut with_id = base.clone();
        with_id["id"] = 7.into();
        assert_eq!(
            serde_json::from_value::<SetRoutineBody>(with_id)
                .unwrap()
                .id,
            Some(7)
        );
        let mut extra = base;
        extra["zzz"] = 1.into();
        assert!(serde_json::from_value::<SetRoutineBody>(extra).is_err());
    }

    #[test]
    fn settings_message_round_trips() {
        let msg = SettingsMessage {
            t: "settings".into(),
            s: "abc".into(),
            q: 1,
            time: 2,
            ver: "1.0".into(),
            proto: PROTO,
            rev: 1,
            busy: false,
            actions: serde_json::Map::new(),
            daily: dto(&["afk_rewards"]),
            routines: vec![RoutineEntry {
                id: 1,
                name: "n".into(),
                steps: vec!["afk_rewards".into()],
                emporium: dto(&[]).emporium,
                diamond: dto(&[]).diamond,
            }],
            catalog: vec![CatalogEntry {
                id: "afk_rewards".into(),
                label: "AFK-Belohnungen".into(),
                category: "rewards".into(),
                custom: true,
            }],
        };
        let json = serde_json::to_string(&msg).unwrap();
        assert_eq!(serde_json::from_str::<SettingsMessage>(&json).unwrap(), msg);
    }

    #[test]
    fn worst_case_settings_message_fits() {
        let all: Vec<Action> = crate::routine::DailyCategory::ALL
            .iter()
            .flat_map(|c| c.actions().iter().copied())
            .collect();
        let step_id = |a: &Action| {
            serde_json::to_value(a)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        };
        let allowed: Vec<String> = all
            .iter()
            .filter(|a| custom_routine_allows(**a))
            .map(step_id)
            .collect();
        assert!(!allowed.is_empty());
        // The real Daily may hold every action, battles included.
        let every: Vec<String> = all.iter().map(step_id).collect();
        let daily = dto(&every.iter().map(String::as_str).collect::<Vec<_>>());
        let full = dto(&allowed.iter().map(String::as_str).collect::<Vec<_>>());
        // Four-byte characters: the longest name the PC accepts (30 chars).
        let name = "\u{1F600}".repeat(crate::custom_routine::MAX_NAME_CHARS);
        let routines = (0..crate::custom_routine::MAX_ROUTINES as u32)
            .map(|i| RoutineEntry {
                id: u32::MAX - i,
                name: name.clone(),
                steps: full.steps.clone(),
                emporium: full.emporium,
                diamond: full.diamond,
            })
            .collect();
        let long_label = "Diamant-Sanduhren im Laden kaufen (Eigene Routine)";
        let catalog = all
            .iter()
            .map(|a| {
                let id = step_id(a);
                CatalogEntry {
                    custom: custom_routine_allows(*a),
                    label: long_label.into(),
                    category: "Belohnungen".into(),
                    id,
                }
            })
            .collect();
        let battle = battle();
        let mut actions = serde_json::Map::new();
        for id in [
            "afk_stages",
            "legend_trial",
            "union_campaign",
            "duras_trials",
            "arena",
            "supreme_arena",
            "dream_realm",
        ] {
            actions.insert(
                id.into(),
                serde_json::json!({"season":true,"normal":true,"towers":[true,true,true,true],
                    "sweep":true,"attempts":10,"claim_free":true,"opponent":"middle",
                    "battle_limit":30,"spend_gold":true,"battle":battle}),
            );
        }
        let msg = SettingsMessage {
            t: "settings".into(),
            s: "A".repeat(22),
            q: u64::MAX,
            time: u64::MAX,
            ver: "99.99.99-beta.99".into(),
            proto: PROTO,
            rev: u64::MAX,
            busy: true,
            actions,
            daily,
            routines,
            catalog,
        };
        let len = serde_json::to_string(&msg).unwrap().len();
        assert!(len <= MAX_OUTGOING_PLAINTEXT, "{len} bytes");
    }
}
