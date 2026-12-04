//! Mission facts and physical use targets. Text belongs to the presenter.
use super::{MapDecorationKind, MapPresentation};
use crate::movement::Solid;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MISSION_PARTY_LIMIT: usize = 4;
pub const USE_DISTANCE: f32 = 2.5;
const EPILOGUE_IDS_LEN: usize = super::EPILOGUE_OBJECTIVE_IDS.len();
pub const CAMPAIGN_CONTINUES: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CampaignRunStatus {
    Playing,
    Continue,
    Failed,
    Complete,
    Abandoned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignRunState {
    pub id: Uuid,
    pub status: CampaignRunStatus,
    pub continues: u8,
    pub level_start_continues: u8,
}

impl CampaignRunState {
    pub fn validate_attempt(&self, attempt: u32) -> Result<(), &'static str> {
        if self.id.is_nil()
            || self.level_start_continues > CAMPAIGN_CONTINUES
            || self.continues > self.level_start_continues
            || attempt != u32::from(self.level_start_continues - self.continues) + 1
            || (self.status == CampaignRunStatus::Continue && self.continues == 0)
            || (self.status == CampaignRunStatus::Failed && self.continues != 0)
        {
            return Err("invalid campaign run identity or allowance");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionContinue {
    pub id: MissionId,
    pub run_id: Uuid,
    pub attempt: u32,
}

/// Revision changes when campaign tell timing or the rules wire shape changes.
/// Revision 2 removed magazines and reloading: guards no longer pause to reload
/// and a scatter blast is seven pellets. Revision 3 adds Notary photograph
/// timing; earlier enemy timings remain unchanged. Revision 4 adds the
/// Assessor's counted canister attack and Arc bypass for registered armor
/// plates. Supply amounts and visual pursuit memory are not a new revision.
pub const CAMPAIGN_RULES_REVISION: u32 = 4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum CampaignDifficulty {
    Assisted,
    #[default]
    Standard,
    Severe,
}

/// A campaign grant the difficulty tier may scale. Explosives stay authored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CampaignSupply {
    Ammunition,
    Health,
    Armor,
    /// The claim site does not construct this. Tests use it to show the count
    /// stays authored. Grenades and mines never pass through the scaler.
    #[cfg_attr(not(test), allow(dead_code))]
    Explosive,
}

impl CampaignDifficulty {
    /// Grant before the carrier's capacity cap.
    ///
    /// Secrets, Standard, explosive counts, and non-positive amounts stay
    /// authored. Assisted recovery stock is `ceil(authored * 3 / 2)`. Severe
    /// ammunition, health, and armor are `max(1, authored * 2 / 3)`.
    pub(crate) fn supply_grant(self, supply: CampaignSupply, authored: i32, secret: bool) -> i32 {
        if secret || authored <= 0 {
            return authored;
        }
        match (self, supply) {
            (Self::Standard, _) | (_, CampaignSupply::Explosive) => authored,
            (
                Self::Assisted,
                CampaignSupply::Ammunition | CampaignSupply::Health | CampaignSupply::Armor,
            ) => authored.saturating_mul(3).saturating_add(1) / 2,
            (
                Self::Severe,
                CampaignSupply::Ammunition | CampaignSupply::Health | CampaignSupply::Armor,
            ) => (authored.saturating_mul(2) / 3).max(1),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignRules {
    pub difficulty: CampaignDifficulty,
    pub revision: u32,
}

impl CampaignRules {
    pub fn new(difficulty: CampaignDifficulty) -> Self {
        Self {
            difficulty,
            revision: CAMPAIGN_RULES_REVISION,
        }
    }
}

impl Default for CampaignRules {
    fn default() -> Self {
        Self::new(CampaignDifficulty::default())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
#[value(rename_all = "snake_case")]
pub enum MissionId {
    RecallNotice,
    PersonsUnknown,
    ScheduledService,
    NoticeToVacate,
    NoForwardingAddress,
    PortOfEntry,
    CustodianOfRecord,
    DeclaredGoods,
    PassengerManifest,
    CommonCarrier,
    RightOfSearch,
    TermsOfCooperation,
    WeightOfPermission,
    LaunchAuthority,
    CivicPressureValve,
    FreedomOfMovement,
    PeaceWithoutInterruption,
    AllSystemsNormal,
    PlannedWorks,
    LocalException,
    /// The survival-gated epilogue. Not a campaign stage: no continues, no
    /// save of its own, and only a recorded survival opens it.
    StillHere,
}

impl MissionId {
    /// Current connected-mission admission, shared by native and local readiness.
    pub const fn gameplay_version(self) -> u32 {
        match self {
            Self::PassengerManifest | Self::CommonCarrier => super::RECEIPT_GAMEPLAY_VERSION,
            Self::PlannedWorks => super::M19_GAMEPLAY_VERSION,
            Self::LocalException => super::M20_GAMEPLAY_VERSION,
            Self::StillHere => super::STILL_HERE_GAMEPLAY_VERSION,
            // Missions that place a Ranged Sweeper can send a broken mast.
            Self::DeclaredGoods
            | Self::WeightOfPermission
            | Self::LaunchAuthority
            | Self::AllSystemsNormal => super::ZONES_GAMEPLAY_VERSION,
            Self::PeaceWithoutInterruption => super::M17_GAMEPLAY_VERSION,
            Self::FreedomOfMovement => super::M16_GAMEPLAY_VERSION,
            Self::CivicPressureValve => super::M15_GAMEPLAY_VERSION,
            Self::TermsOfCooperation => super::M12_GAMEPLAY_VERSION,
            _ => super::ASSESSOR_GAMEPLAY_VERSION,
        }
    }
    /// Playable campaign stages in progression order. Pending destinations are
    /// strings in saved exits until their actual mission is implemented.
    pub const ALL: [Self; 20] = [
        Self::RecallNotice,
        Self::PersonsUnknown,
        Self::ScheduledService,
        Self::NoticeToVacate,
        Self::NoForwardingAddress,
        Self::PortOfEntry,
        Self::DeclaredGoods,
        Self::CustodianOfRecord,
        Self::PassengerManifest,
        Self::CommonCarrier,
        Self::RightOfSearch,
        Self::TermsOfCooperation,
        Self::WeightOfPermission,
        Self::LaunchAuthority,
        Self::CivicPressureValve,
        Self::FreedomOfMovement,
        Self::PeaceWithoutInterruption,
        Self::AllSystemsNormal,
        Self::PlannedWorks,
        Self::LocalException,
    ];

    /// Phase of a live attempt once the party is ready. Recall Notice opens
    /// on the transfer record. Every later stage, including a pending
    /// Continue reopened from disk, is already in progress.
    pub const fn ready_phase(self) -> MissionPhase {
        match self {
            Self::RecallNotice => MissionPhase::FindTransfer,
            _ => MissionPhase::InProgress,
        }
    }

    /// Every bundled mission a local child can run and a participant can
    /// ready for: the campaign stages, then the epilogue.
    pub const PLAYABLE: [Self; 21] = {
        let mut playable = [Self::StillHere; 21];
        let mut index = 0;
        while index < Self::ALL.len() {
            playable[index] = Self::ALL[index];
            index += 1;
        }
        playable
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MissionPhase {
    #[default]
    Briefing,
    FindTransfer,
    ReachLift,
    InProgress,
    Departed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionKind {
    TransferRecord,
    LiftDeparture,
    ObjectiveUse,
    ClinicShutter,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region3 {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Region3 {
    pub fn contains(&self, point: [f32; 3]) -> bool {
        (0..3).all(|axis| point[axis] >= self.min[axis] && point[axis] <= self.max[axis])
    }

    pub fn valid(&self, half_extent: f32) -> bool {
        (0..3).all(|axis| {
            let (min, max) = (self.min[axis], self.max[axis]);
            min.is_finite()
                && max.is_finite()
                && min < max
                && if axis == 1 {
                    min >= 0.0 && max <= crate::movement::MAX_HALF_EXTENT * 2.0
                } else {
                    min >= -half_extent && max <= half_extent
                }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UseTarget {
    /// Index in MapPresentation.decorations, so the use point cannot drift from art.
    pub decoration: usize,
    pub approach: [f32; 3],
}

impl UseTarget {
    pub fn point(&self, presentation: &MapPresentation, solids: &[Solid]) -> Option<[f32; 3]> {
        let panel = presentation.decorations.get(self.decoration)?;
        Some(panel.point(solids.get(panel.solid)?))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionGeometry {
    pub id: MissionId,
    pub record: UseTarget,
    pub departure: UseTarget,
    pub boarding: Region3,
}

impl MissionGeometry {
    pub fn validate(
        &self,
        half_extent: f32,
        solids: &[Solid],
        presentation: Option<&MapPresentation>,
    ) -> Result<(), &'static str> {
        let presentation = presentation.ok_or("mission requires panel presentation")?;
        if !self.boarding.valid(half_extent) || self.record.decoration == self.departure.decoration
        {
            return Err("invalid mission boarding area or duplicate target");
        }
        for (target, kind) in [
            (&self.record, MapDecorationKind::Terminal),
            (&self.departure, MapDecorationKind::LiftControl),
        ] {
            let panel = presentation
                .decorations
                .get(target.decoration)
                .ok_or("mission references an unknown panel")?;
            if panel.kind != kind || target.point(presentation, solids).is_none() {
                return Err("invalid mission panel kind or host");
            }
            if target.approach.iter().any(|v| !v.is_finite())
                || target.approach[0].abs() > half_extent
                || target.approach[2].abs() > half_extent
                || !(0.0..=crate::movement::MAX_HALF_EXTENT * 2.0).contains(&target.approach[1])
            {
                return Err("invalid mission approach");
            }
        }
        if !self.boarding.contains(self.departure.approach) {
            return Err("departure control must be inside the boarding area");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionMember {
    pub id: Uuid,
    pub name: String,
    pub ready: bool,
    pub alive: bool,
    pub aboard: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionPrompt {
    pub player_id: Uuid,
    pub kind: InteractionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionReady {
    pub id: MissionId,
    pub attempt: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MissionObjectiveAction {
    Arrival {
        region: Region3,
        feet: [f32; 3],
    },
    Use {
        target: UseTarget,
    },
    Shoot {
        solid: usize,
        approach: [f32; 3],
        aim: [f32; 3],
    },
}

/// Shared strict boundary for the late campaign's fixed, ordered objectives.
pub(super) fn validate_ordered_progress(
    completed: &[String],
    current: Option<&MissionObjective>,
    ids: &[&str],
    use_indices: &[usize],
    phase: MissionPhase,
    tick: u64,
) -> Result<usize, &'static str> {
    let n = completed.len();
    let name = |index| ids.get(index).copied().unwrap_or("party_departed");
    if !matches!(
        phase,
        MissionPhase::Briefing | MissionPhase::InProgress | MissionPhase::Departed
    ) || n > ids.len() + 1
        || completed.iter().enumerate().any(|(i, id)| id != name(i))
        || (phase == MissionPhase::Departed) != (n == ids.len() + 1)
        || current.is_some() != (n <= ids.len())
        || phase == MissionPhase::Briefing && n != 0
        || phase == MissionPhase::Departed && tick == 0
    {
        return Err("invalid ordered mission progression");
    }
    if let Some(objective) = current {
        let use_expected = n == ids.len() || use_indices.contains(&n);
        let valid = match &objective.action {
            MissionObjectiveAction::Arrival { region, feet } => {
                !use_expected
                    && region.valid(512.0)
                    && feet.iter().all(|v| v.is_finite())
                    && region.contains(*feet)
            }
            MissionObjectiveAction::Use { target } => {
                use_expected
                    && target.decoration < super::MAX_MAP_DECORATIONS
                    && target.approach.iter().all(|v| v.is_finite())
                    && target.approach[0].abs() <= 512.0
                    && target.approach[2].abs() <= 512.0
                    && (0.0..=512.0).contains(&target.approach[1])
            }
            MissionObjectiveAction::Shoot { .. } => false,
        };
        if objective.id != name(n) || !valid {
            return Err("invalid ordered mission current objective");
        }
    }
    Ok(n)
}

pub const M03_MAST_MAX_HP: i32 = 40;
pub const M03_MAX_CARS: usize = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct M03MastGeometry {
    pub solid: usize,
    pub approach: [f32; 3],
    pub aim: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct M03CarGeometry {
    pub id: String,
    pub release: Region3,
    pub held: [[f32; 3]; 2],
    pub safe: [[f32; 3]; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct M03MapGeometry {
    pub mast_shutdown: bool,
    pub mast: M03MastGeometry,
    pub departure: UseTarget,
    pub boarding: Region3,
    pub cars: Vec<M03CarGeometry>,
    pub companion_start: [f32; 3],
}

fn mission_identifier(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

pub(crate) fn m03_pending_siding(difficulty: CampaignDifficulty, cars: &[M03CarState]) -> bool {
    difficulty == CampaignDifficulty::Severe
        && cars
            .iter()
            .any(|car| car.id == "siding_car" && !car.released)
}

impl M03MapGeometry {
    pub(crate) fn siding_objective(&self) -> Option<MissionObjective> {
        let car = self.cars.iter().find(|car| car.id == "siding_car")?;
        let region = &car.release;
        // Prefer the platform side, inside the bundled siding watch's trigger.
        // Every authored car registers its first held position inside the release.
        let feet = if region.contains(car.safe[0]) {
            car.safe[0]
        } else {
            car.held[0]
        };
        Some(MissionObjective {
            id: car.id.clone(),
            action: MissionObjectiveAction::Arrival {
                region: region.clone(),
                feet,
            },
        })
    }

    pub fn validate(
        &self,
        half: f32,
        solids: &[Solid],
        presentation: Option<&MapPresentation>,
    ) -> Result<(), &'static str> {
        let presentation = presentation.ok_or("M03 requires presentation")?;
        let pod = solids
            .get(self.mast.solid)
            .ok_or("M03 mast solid is missing")?;
        let valid_point = |point: [f32; 3]| {
            point.iter().all(|v| v.is_finite())
                && point[0].abs() <= half
                && point[2].abs() <= half
                && (0.0..=crate::movement::MAX_HALF_EXTENT * 2.0).contains(&point[1])
        };
        if !valid_point(self.mast.approach)
            || !valid_point(self.mast.aim)
            || !valid_point(self.companion_start)
            || !self.boarding.valid(half)
            || !self.boarding.contains(self.departure.approach)
            || !valid_point(self.departure.approach)
            || self.cars.is_empty()
            || self.cars.len() > M03_MAX_CARS
        {
            return Err("invalid M03 geometry");
        }
        if !self.mast_shutdown
            && !(self.mast.aim[0] >= pod.min_x
                && self.mast.aim[0] <= pod.max_x
                && self.mast.aim[1] >= pod.bottom
                && self.mast.aim[1] <= pod.top
                && self.mast.aim[2] >= pod.min_z
                && self.mast.aim[2] <= pod.max_z)
        {
            return Err("M03 mast aim misses registered pod");
        }
        if presentation
            .decorations
            .get(self.departure.decoration)
            .is_none_or(|panel| {
                !matches!(
                    panel.kind,
                    MapDecorationKind::LiftControl | MapDecorationKind::M03BoardTrain
                )
            })
            || self.departure.point(presentation, solids).is_none()
        {
            return Err("invalid M03 departure control");
        }
        let mut ids = std::collections::HashSet::new();
        for car in &self.cars {
            if !mission_identifier(&car.id)
                || !ids.insert(&car.id)
                || !car.release.valid(half)
                || !car.release.contains(car.held[0])
                || car
                    .held
                    .iter()
                    .chain(&car.safe)
                    .any(|point| !valid_point(*point))
                || car
                    .held
                    .iter()
                    .zip(car.safe)
                    .any(|(held, safe)| (held[1] - safe[1]).abs() > 0.01)
            {
                return Err("invalid M03 car geometry");
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct M03CarState {
    pub id: String,
    pub released: bool,
    pub captives: [[f32; 3]; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct M03ObjectiveState {
    pub mast_hp: i32,
    pub mast_secured: bool,
    pub train_secured: bool,
    pub cars: Vec<M03CarState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<MissionObjective>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionObjective {
    pub id: String,
    pub action: MissionObjectiveAction,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct M02ObjectiveState {
    pub completed: Vec<String>,
    pub total: u8,
    pub gate_mask: u8,
    /// Authoritative ward encounter is complete; correction has stopped.
    pub ward_secured: bool,
    /// Optional side ward guards are defeated; captives may free themselves.
    pub side_ward_secured: bool,
    /// Present on maps that author the optional side-ward encounter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evacuation: Option<M02EvacuationState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<MissionObjective>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum M02EvacuationPhase {
    Held,
    Freeing,
    Ready,
    Moving,
    Waiting,
    Evacuated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct M02EvacuationState {
    pub phase: M02EvacuationPhase,
    /// Grounded world feet, in the same coordinate frame as authored map feet.
    pub captives: [[f32; 3]; 2],
    pub evacuated: bool,
}

impl M02EvacuationState {
    pub const HELD_FEET: [[f32; 3]; 2] = [[22.6, 0.0, 9.0], [24.5, 0.0, 9.0]];
    pub const WAIT_FEET: [[f32; 3]; 2] = [[-5.2, 0.0, 11.0], [-3.5, 0.0, 11.0]];

    pub fn held() -> Self {
        Self {
            phase: M02EvacuationPhase::Held,
            captives: Self::HELD_FEET,
            evacuated: false,
        }
    }

    fn valid(&self, side_ward_secured: bool, briefing: bool) -> bool {
        const DOCK_SAFE_MIN: [f32; 3] = [-2.5, 0.0, 19.0];
        const DOCK_SAFE_MAX: [f32; 3] = [4.0, 1.0, 23.0];
        self.evacuated == (self.phase == M02EvacuationPhase::Evacuated)
            && (side_ward_secured || self.phase == M02EvacuationPhase::Held)
            && (!briefing || self.phase == M02EvacuationPhase::Held)
            && (self.phase != M02EvacuationPhase::Held
                || self
                    .captives
                    .iter()
                    .zip(Self::HELD_FEET)
                    .all(|(feet, held)| (0..3).all(|axis| (feet[axis] - held[axis]).abs() <= 0.01)))
            && (self.phase != M02EvacuationPhase::Waiting
                || self
                    .captives
                    .iter()
                    .zip(Self::WAIT_FEET)
                    .all(|(feet, wait)| (0..3).all(|axis| (feet[axis] - wait[axis]).abs() <= 0.25)))
            && self.captives.iter().all(|feet| {
                feet.iter()
                    .all(|v| v.is_finite() && v.abs() <= crate::movement::MAX_HALF_EXTENT)
                    && (self.phase != M02EvacuationPhase::Evacuated
                        || (0..3).all(|axis| {
                            feet[axis] >= DOCK_SAFE_MIN[axis] && feet[axis] <= DOCK_SAFE_MAX[axis]
                        }))
            })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionState {
    pub id: MissionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<CampaignRunState>,
    pub rules: CampaignRules,
    pub attempt: u32,
    pub phase: MissionPhase,
    pub changed_at: u64,
    pub party: Vec<MissionMember>,
    pub prompts: Vec<InteractionPrompt>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub m20: Option<super::M20ObjectiveState>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub epilogue: Option<super::EpilogueObjectiveState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m02: Option<M02ObjectiveState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m03: Option<M03ObjectiveState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m04: Option<super::M04ObjectiveState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m05: Option<super::M05ObjectiveState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m06: Option<super::M06ObjectiveState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m08: Option<super::M08ObjectiveState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m07: Option<super::M07ObjectiveState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m09: Option<super::M09ObjectiveState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m10: Option<super::M10ObjectiveState>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub m11: Option<super::M11ObjectiveState>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub m12: Option<super::M12ObjectiveState>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub m13: Option<super::M13ObjectiveState>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub m14: Option<super::M14ObjectiveState>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub m15: Option<super::M15ObjectiveState>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub m16: Option<super::M16ObjectiveState>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub m17: Option<super::M17ObjectiveState>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub m18: Option<super::M18ObjectiveState>,
    #[serde(
        default,
        deserialize_with = "super::m11::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub m19: Option<super::M19ObjectiveState>,
}

impl MissionState {
    pub fn validate(&self, tick: u64) -> Result<(), &'static str> {
        self.validate_with_clock(None, tick)
    }

    /// Strict validation. Readers that hold the accepted M20 map pass its
    /// clock so the turn and reprieve ticks are checked against it.
    pub fn validate_with_clock(
        &self,
        m20_clock: Option<(u64, u64, u64)>,
        tick: u64,
    ) -> Result<(), &'static str> {
        if (self.id == MissionId::LocalException) != self.m20.is_some() {
            return Err("M20 facts require exactly M20 mission");
        }
        if (self.id == MissionId::StillHere) != self.epilogue.is_some() {
            return Err("Still Here facts require exactly the epilogue");
        }
        if (self.id == MissionId::PlannedWorks) != self.m19.is_some() {
            return Err("M19 facts require exactly M19 mission");
        }
        if (self.id == MissionId::AllSystemsNormal) != self.m18.is_some() {
            return Err("M18 facts require exactly M18 mission");
        }
        if (self.id == MissionId::PeaceWithoutInterruption) != self.m17.is_some() {
            return Err("M17 facts require exactly M17 mission");
        }
        if (self.id == MissionId::FreedomOfMovement) != self.m16.is_some() {
            return Err("M16 facts require exactly M16 mission");
        }
        if (self.id == MissionId::CivicPressureValve) != self.m15.is_some() {
            return Err("M15 facts require exactly M15 mission");
        }
        if (self.id == MissionId::LaunchAuthority) != self.m14.is_some() {
            return Err("M14 facts require exactly M14 mission");
        }
        if (self.id == MissionId::WeightOfPermission) != self.m13.is_some() {
            return Err("M13 facts require exactly M13 mission");
        }
        if (self.id == MissionId::TermsOfCooperation) != self.m12.is_some() {
            return Err("M12 facts require exactly M12 mission");
        }
        if (self.id == MissionId::RightOfSearch) != self.m11.is_some() {
            return Err("M11 facts require exactly M11 mission");
        }
        if self.id != MissionId::CommonCarrier && self.m10.is_some() {
            return Err("M10 facts require M10 mission");
        }
        if self.id != MissionId::PassengerManifest && self.m09.is_some() {
            return Err("M09 facts require M09 mission");
        }
        if self.id != MissionId::PortOfEntry && self.m06.is_some() {
            return Err("M06 facts require M06 mission");
        }
        if self.id != MissionId::CustodianOfRecord && self.m08.is_some() {
            return Err("M08 facts require M08 mission");
        }
        if self.id != MissionId::DeclaredGoods && self.m07.is_some() {
            return Err("M07 facts require M07 mission");
        }
        if self.id != MissionId::NoForwardingAddress && self.m05.is_some() {
            return Err("M05 facts require M05 mission");
        }
        if self.id != MissionId::NoticeToVacate && self.m04.is_some() {
            return Err("M04 facts require M04 mission");
        }
        match self.id {
            MissionId::StillHere => {
                if self.m02.is_some() || self.m03.is_some() || self.run.is_some() {
                    return Err("Still Here carries no run and no earlier mission facts");
                }
                self.epilogue
                    .as_ref()
                    .ok_or("Still Here facts missing")?
                    .validate(self.phase, tick)?;
            }
            MissionId::PlannedWorks => {
                if self.m02.is_some() || self.m03.is_some() {
                    return Err("M19 cannot carry earlier mission facts");
                }
                let facts = self.m19.as_ref().ok_or("M19 facts missing")?;
                facts.validate(self.phase, tick)?;
                if facts.brief_completed != facts.challenges.brief_completed(self.rules.difficulty)
                {
                    return Err("M19 brief completion disagrees with difficulty");
                }
            }
            MissionId::LocalException => {
                if self.m02.is_some()
                    || self.m03.is_some()
                    || self.m04.is_some()
                    || self.m05.is_some()
                    || self.m06.is_some()
                    || self.m07.is_some()
                    || self.m08.is_some()
                    || self.m09.is_some()
                    || self.m10.is_some()
                {
                    return Err("M20 cannot carry earlier mission facts");
                }
                let facts = self.m20.as_ref().ok_or("M20 facts missing")?;
                facts.validate(m20_clock, self.phase, tick)?;
                if facts.brief_completed != facts.challenges.brief_completed(self.rules.difficulty)
                {
                    return Err("M20 brief completion disagrees with difficulty");
                }
            }
            MissionId::AllSystemsNormal => {
                if self.m02.is_some() || self.m03.is_some() {
                    return Err("M18 cannot carry earlier mission facts");
                }
                self.m18
                    .as_ref()
                    .ok_or("M18 facts missing")?
                    .validate(self.phase, tick)?;
                let facts = self.m18.as_ref().unwrap();
                if facts.brief_completed != facts.challenges.brief_completed(self.rules.difficulty)
                {
                    return Err("M18 brief completion disagrees with difficulty");
                }
            }
            MissionId::PeaceWithoutInterruption => {
                if self.m02.is_some() || self.m03.is_some() {
                    return Err("M17 cannot carry earlier mission facts");
                }
                self.m17
                    .as_ref()
                    .ok_or("M17 facts missing")?
                    .validate(self.phase, tick)?;
                let facts = self.m17.as_ref().unwrap();
                if facts.brief_completed != facts.challenges.brief_completed(self.rules.difficulty)
                {
                    return Err("M17 brief completion disagrees with difficulty");
                }
            }
            MissionId::FreedomOfMovement => {
                if self.m02.is_some() || self.m03.is_some() {
                    return Err("M16 cannot carry earlier mission facts");
                }
                self.m16
                    .as_ref()
                    .ok_or("M16 facts missing")?
                    .validate(self.phase, tick)?;
            }
            MissionId::CivicPressureValve => {
                if self.m02.is_some() || self.m03.is_some() {
                    return Err("M15 cannot carry earlier mission facts");
                }
                self.m15
                    .as_ref()
                    .ok_or("M15 facts missing")?
                    .validate(self.phase, tick)?;
            }
            MissionId::LaunchAuthority => {
                if self.m02.is_some() || self.m03.is_some() {
                    return Err("M14 cannot carry earlier mission facts");
                }
                self.m14
                    .as_ref()
                    .ok_or("M14 facts missing")?
                    .validate(self.phase, tick)?;
            }
            MissionId::WeightOfPermission => {
                if self.m02.is_some() || self.m03.is_some() {
                    return Err("M13 cannot carry earlier mission facts");
                }
                self.m13
                    .as_ref()
                    .ok_or("M13 facts missing")?
                    .validate(self.phase, tick)?;
            }
            MissionId::RecallNotice => {
                if self.m02.is_some()
                    || self.m03.is_some()
                    || self.phase == MissionPhase::InProgress
                {
                    return Err("M01 cannot carry M02 objective state");
                }
            }
            MissionId::PersonsUnknown => {
                if self.m03.is_some() {
                    return Err("M02 cannot carry M03 state");
                }
                self.validate_m02()?;
            }
            MissionId::ScheduledService => self.validate_m03()?,
            MissionId::NoticeToVacate => self.validate_m04()?,
            MissionId::NoForwardingAddress => self.validate_m05(tick)?,
            MissionId::PortOfEntry => self.validate_m06()?,
            MissionId::CustodianOfRecord => self.validate_m08()?,
            MissionId::DeclaredGoods => self.validate_m07()?,
            MissionId::PassengerManifest => self.validate_m09()?,
            MissionId::CommonCarrier => self.validate_m10()?,
            MissionId::RightOfSearch => {
                if self.m02.is_some() || self.m03.is_some() {
                    return Err("M11 cannot carry earlier mission objectives");
                }
                self.m11
                    .as_ref()
                    .ok_or("M11 facts missing")?
                    .validate(self.phase, tick)?;
            }
            MissionId::TermsOfCooperation => {
                if self.m02.is_some()
                    || self.m03.is_some()
                    || self.m04.is_some()
                    || self.m05.is_some()
                    || self.m06.is_some()
                    || self.m07.is_some()
                    || self.m08.is_some()
                    || self.m09.is_some()
                    || self.m10.is_some()
                    || self.m11.is_some()
                {
                    return Err("M12 cannot carry other mission facts");
                }
                self.m12
                    .as_ref()
                    .ok_or("M12 facts missing")?
                    .validate(self.phase, tick)?;
            }
        }
        if let Some(run) = self.run {
            run.validate_attempt(self.attempt)?;
            if self.party.len() > 1
                || (run.status == CampaignRunStatus::Complete)
                    != (self.phase == MissionPhase::Departed)
                || (run.status == CampaignRunStatus::Continue
                    && (self.party.len() != 1 || self.party[0].alive))
                || (run.status == CampaignRunStatus::Failed && self.party.iter().any(|p| p.alive))
                || (run.status == CampaignRunStatus::Abandoned && !self.party.is_empty())
                || (run.status != CampaignRunStatus::Playing && !self.prompts.is_empty())
            {
                return Err("invalid campaign run state");
            }
        }
        if self.rules.revision != CAMPAIGN_RULES_REVISION
            || self.attempt == 0
            || self.changed_at > tick
            || self.party.len() > MISSION_PARTY_LIMIT
            || self.prompts.len() > self.party.len()
        {
            return Err("invalid mission revision or party size");
        }
        let mut ids = std::collections::HashSet::new();
        for member in &self.party {
            if !ids.insert(member.id)
                || member.aboard
                    && (!member.alive || !member.ready || self.phase == MissionPhase::Briefing)
                || member.name.is_empty()
                || member.name.chars().count() > 48
                || member.name.chars().any(char::is_control)
            {
                return Err("invalid mission party member");
            }
        }
        ids.clear();
        for prompt in &self.prompts {
            let allowed = match self.phase {
                MissionPhase::FindTransfer => prompt.kind == InteractionKind::TransferRecord,
                MissionPhase::ReachLift => {
                    prompt.kind == InteractionKind::LiftDeparture
                        && self.party.iter().all(|p| p.alive && p.aboard)
                }
                MissionPhase::InProgress => {
                    (self.id == MissionId::StillHere
                        && prompt.kind == InteractionKind::ObjectiveUse
                        && self.epilogue.as_ref().is_some_and(|f| {
                            // Beside Latch in the first light, or on the quay
                            // years later; never while the world turns.
                            f.completed.is_empty() && f.turning_at.is_none()
                                || f.completed.len() == EPILOGUE_IDS_LEN && f.later
                        }))
                        || (self.id == MissionId::LocalException
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m20.as_ref().is_some_and(|f| {
                                f.completed.len() == super::M20_OBJECTIVE_IDS.len()
                                    && f.gate_open
                                    && !self.party.is_empty()
                                    && self.party.iter().all(|p| p.alive && p.ready && p.aboard)
                            }))
                        || (self.id == MissionId::CivicPressureValve
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m15.as_ref().is_some_and(|f| {
                                matches!(f.completed.len(), 0 | 4)
                                    || f.completed.len() == 6
                                        && !self.party.is_empty()
                                        && self.party.iter().all(|p| p.alive && p.ready && p.aboard)
                            }))
                        || (self.id == MissionId::FreedomOfMovement
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m16.as_ref().is_some_and(|f| {
                                (2..=5).contains(&f.completed.len()) && !f.bus_freed
                                    || f.completed.len() == 6
                                        && !self.party.is_empty()
                                        && self.party.iter().all(|p| p.alive && p.ready && p.aboard)
                            }))
                        || (self.id == MissionId::PeaceWithoutInterruption
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m17.as_ref().is_some_and(|f| {
                                !f.completed.is_empty() && !f.kessel_secured
                                    || f.completed.len() >= 3 && !f.core_unsealed
                                    || f.completed.len() == 5 && !f.voss_captured
                                    || f.completed.len() == 6
                                        && !self.party.is_empty()
                                        && self.party.iter().all(|p| p.alive && p.ready && p.aboard)
                            }))
                        || (self.id == MissionId::PlannedWorks
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m19.as_ref().is_some_and(|f| {
                                let count = f.completed.len();
                                (count == 0 && !f.jetpack_taken)
                                    || (count == super::M19_OBJECTIVE_IDS.len()
                                        && !self.party.is_empty()
                                        && self
                                            .party
                                            .iter()
                                            .all(|p| p.alive && p.ready && p.aboard))
                            }))
                        || (self.id == MissionId::AllSystemsNormal
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m18.as_ref().is_some_and(|f| {
                                let count = f.completed.len();
                                (count == 0 && !f.challenges.aid_delivered)
                                    || (count == 4 && !f.challenges.overlook_witnessed)
                                    || (count == super::M18_OBJECTIVE_IDS.len()
                                        && !self.party.is_empty()
                                        && self
                                            .party
                                            .iter()
                                            .all(|p| p.alive && p.ready && p.aboard))
                            }))
                        || (self.id == MissionId::LaunchAuthority
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m14.as_ref().is_some_and(|f| f.completed.len() == 6)
                            && !self.party.is_empty()
                            && self.party.iter().all(|m| m.ready && m.alive && m.aboard))
                        || (self.id == MissionId::WeightOfPermission
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m13.as_ref().is_some_and(|f| {
                                f.overseer_surrendered && f.challenges.workers.is_none()
                                    || f.completed.len() >= 6
                                        && !self.party.is_empty()
                                        && self.party.iter().all(|m| m.ready && m.alive && m.aboard)
                            }))
                        || (self.id == MissionId::TermsOfCooperation
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m12.as_ref().is_some_and(|f| {
                                let n = f.completed.len();
                                n >= 3 && !f.challenges.workers_released
                                    || n >= 4 && !f.challenges.shelter_opened
                                    || n == 5
                                    || n == 6
                                        && !self.party.is_empty()
                                        && self.party.iter().all(|m| m.ready && m.alive && m.aboard)
                            }))
                        || (self.id == MissionId::RightOfSearch
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m11.as_ref().is_some_and(|f| {
                                let count = f.completed.len();
                                (count >= 3 && !f.challenges.transfer_released)
                                    || (count >= 4 && !f.challenges.records_read)
                                    || count == super::M11_OBJECTIVE_IDS.len()
                                        && !self.party.is_empty()
                                        && self.party.iter().all(|p| p.alive && p.ready && p.aboard)
                            }))
                        || (self.id == MissionId::CommonCarrier
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m10.as_ref().is_some_and(|f| {
                                f.completed.len() == super::M10_OBJECTIVE_IDS.len()
                            })
                            && !self.party.is_empty()
                            && self.party.iter().all(|p| p.alive && p.ready && p.aboard))
                        || (self.id == MissionId::PassengerManifest
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m09.as_ref().is_some_and(|f| {
                                f.completed.len() == 2
                                    || f.completed.len() == 8
                                        && !self.party.is_empty()
                                        && self.party.iter().all(|p| p.alive && p.ready && p.aboard)
                            }))
                        || (self.id == MissionId::CustodianOfRecord
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m08.as_ref().is_some_and(|f| {
                                f.completed.len() == super::M08_OBJECTIVE_IDS.len()
                            })
                            && !self.party.is_empty()
                            && self.party.iter().all(|p| p.alive && p.ready && p.aboard))
                        || (self.id == MissionId::DeclaredGoods
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m07.as_ref().is_some_and(|f| {
                                f.completed.len() == super::M07_OBJECTIVE_IDS.len()
                            })
                            && !self.party.is_empty()
                            && self.party.iter().all(|p| p.alive && p.ready && p.aboard))
                        || (self.id == MissionId::PortOfEntry
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m06.as_ref().is_some_and(|f| f.completed.len() == 6)
                            && !self.party.is_empty()
                            && self.party.iter().all(|p| p.alive && p.ready && p.aboard))
                        || (self.id == MissionId::NoForwardingAddress
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self
                                .m05
                                .as_ref()
                                .is_some_and(|f| f.completed.len() == 6 && f.freight_open)
                            && !self.party.is_empty()
                            && self.party.iter().all(|p| p.alive && p.ready && p.aboard))
                        || (self.id == MissionId::NoticeToVacate
                            && self.m04.as_ref().is_some_and(|m04| {
                                (prompt.kind == InteractionKind::ClinicShutter
                                    && m04.clinic_secured
                                    && !m04.clinic_open)
                                    || (prompt.kind == InteractionKind::ObjectiveUse
                                        && m04.completed.len() == 6
                                        && !self.party.is_empty()
                                        && self
                                            .party
                                            .iter()
                                            .all(|p| p.alive && p.ready && p.aboard))
                            }))
                        || (self.id == MissionId::ScheduledService
                            && prompt.kind == InteractionKind::ObjectiveUse
                            && self.m03.as_ref().is_some_and(|m03| {
                                m03.mast_hp == 0
                                    && m03.train_secured
                                    && !m03_pending_siding(self.rules.difficulty, &m03.cars)
                            })
                            && !self.party.is_empty()
                            && self.party.iter().all(|p| p.alive && p.ready && p.aboard))
                        || (prompt.kind == InteractionKind::ObjectiveUse
                            && self.id == MissionId::PersonsUnknown
                            && self
                                .m02
                                .as_ref()
                                .and_then(|m02| m02.current.as_ref())
                                .is_some_and(|current| {
                                    matches!(current.action, MissionObjectiveAction::Use { .. })
                                        && (current.id != "companion_released"
                                            || self
                                                .m02
                                                .as_ref()
                                                .is_some_and(|m02| m02.ward_secured))
                                }))
                }
                MissionPhase::Briefing | MissionPhase::Departed => false,
            };
            if !allowed
                || !ids.insert(prompt.player_id)
                || !self
                    .party
                    .iter()
                    .any(|p| p.id == prompt.player_id && p.alive && p.ready)
            {
                return Err("invalid mission interaction prompt");
            }
        }
        Ok(())
    }

    fn validate_m03(&self) -> Result<(), &'static str> {
        let state = self.m03.as_ref().ok_or("M03 state is missing")?;
        let siding_pending = m03_pending_siding(self.rules.difficulty, &state.cars);
        if self.m02.is_some()
            || !matches!(
                self.phase,
                MissionPhase::Briefing | MissionPhase::InProgress | MissionPhase::Departed
            )
            || !(0..=M03_MAST_MAX_HP).contains(&state.mast_hp)
            || (state.mast_hp < M03_MAST_MAX_HP && !state.mast_secured)
            || state.cars.is_empty()
            || state.cars.len() > M03_MAX_CARS
            || (self.phase == MissionPhase::Briefing
                && (state.mast_hp != M03_MAST_MAX_HP
                    || state.mast_secured
                    || state.train_secured
                    || state.cars.iter().any(|car| car.released)))
            || (self.phase == MissionPhase::Departed
                && (state.mast_hp != 0 || !state.train_secured || siding_pending))
        {
            return Err("invalid M03 progression");
        }
        let mut ids = std::collections::HashSet::new();
        for car in &state.cars {
            if !mission_identifier(&car.id)
                || !ids.insert(&car.id)
                || car.captives.iter().any(|point| point[1] < 0.0)
                || car.captives.iter().flatten().any(|value| {
                    !value.is_finite() || value.abs() > crate::movement::MAX_HALF_EXTENT * 2.0
                })
            {
                return Err("invalid M03 car state");
            }
        }
        if let Some(current) = &state.current {
            match &current.action {
                MissionObjectiveAction::Shoot {
                    solid,
                    approach,
                    aim,
                } if *solid < crate::movement::MAX_SOLIDS
                    && approach.iter().chain(aim).all(|value| {
                        value.is_finite() && value.abs() <= crate::movement::MAX_HALF_EXTENT * 2.0
                    })
                    && approach[1] >= 0.0
                    && aim[1] >= 0.0 => {}
                MissionObjectiveAction::Use { target }
                    if target.decoration < super::MAX_MAP_DECORATIONS
                        && target.approach.iter().all(|value| value.is_finite()) => {}
                MissionObjectiveAction::Arrival { region, feet }
                    if region.valid(crate::movement::MAX_HALF_EXTENT) && region.contains(*feet) => {
                }
                _ => return Err("invalid M03 objective target"),
            }
        }
        match (&state.current, self.phase, state.mast_hp) {
            (None, MissionPhase::Departed, 0) => {}
            (Some(current), _, hp)
                if hp > 0
                    && current.id == "mast_disabled"
                    && matches!(current.action, MissionObjectiveAction::Shoot { .. }) => {}
            (Some(current), MissionPhase::InProgress, 0)
                if siding_pending
                    && current.id == "siding_car"
                    && matches!(current.action, MissionObjectiveAction::Arrival { .. }) => {}
            (Some(current), MissionPhase::InProgress, 0)
                if !siding_pending
                    && current.id == "party_departed"
                    && matches!(current.action, MissionObjectiveAction::Use { .. }) => {}
            _ => return Err("invalid M03 current objective"),
        }
        Ok(())
    }

    fn validate_m02(&self) -> Result<(), &'static str> {
        let m02 = self.m02.as_ref().ok_or("M02 objective state is missing")?;
        let rescue =
            self.rules.difficulty == CampaignDifficulty::Severe && m02.evacuation.is_some();
        let extra = u8::from(rescue);
        if !matches!(
            self.phase,
            MissionPhase::Briefing | MissionPhase::InProgress | MissionPhase::Departed
        ) || !(1 + extra..=8 + extra).contains(&m02.total)
            || m02.completed.len() > usize::from(m02.total)
            || m02.gate_mask > 7
            || (self.phase == MissionPhase::Departed)
                != (m02.completed.len() == usize::from(m02.total))
            || m02.current.is_some() != (m02.completed.len() < usize::from(m02.total))
            || (self.phase == MissionPhase::Briefing
                && (!m02.completed.is_empty()
                    || m02.gate_mask != 0
                    || m02.ward_secured
                    || m02.side_ward_secured))
            || (m02.completed.iter().any(|id| id == "companion_released") && !m02.ward_secured)
            || (m02.side_ward_secured && !m02.ward_secured)
            || (m02.side_ward_secured && m02.evacuation.is_none())
            || m02.evacuation.as_ref().is_some_and(|evacuation| {
                !evacuation.valid(m02.side_ward_secured, self.phase == MissionPhase::Briefing)
            })
        {
            return Err("invalid M02 objective progress");
        }
        for (index, id) in m02
            .completed
            .iter()
            .chain(m02.current.iter().map(|s| &s.id))
            .enumerate()
        {
            if (id == "side_ward_secured") != (rescue && index + 2 == usize::from(m02.total)) {
                return Err("invalid M02 Severe rescue objective order");
            }
        }
        if rescue
            && (m02.completed.iter().any(|id| id == "side_ward_secured") && !m02.side_ward_secured
                || m02.current.as_ref().is_some_and(|s| {
                    s.id == "side_ward_secured"
                        && (m02.side_ward_secured
                            || !matches!(s.action, MissionObjectiveAction::Arrival { .. }))
                }))
        {
            return Err("invalid M02 Severe rescue progress");
        }
        let valid_id = |id: &str| {
            !id.is_empty()
                && id.len() <= 64
                && id
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        };
        let mut seen = std::collections::HashSet::new();
        if m02
            .completed
            .iter()
            .any(|id| !valid_id(id) || !seen.insert(id))
        {
            return Err("invalid M02 completed objective ids");
        }
        if let Some(current) = &m02.current {
            if !valid_id(&current.id) || !seen.insert(&current.id) {
                return Err("invalid M02 current objective id");
            }
            match &current.action {
                MissionObjectiveAction::Arrival { region, feet } => {
                    if !region.valid(crate::movement::MAX_HALF_EXTENT)
                        || !region.contains(*feet)
                        || feet.iter().any(|v| !v.is_finite())
                    {
                        return Err("invalid M02 arrival objective");
                    }
                }
                MissionObjectiveAction::Use { target } => {
                    if target.decoration >= super::MAX_MAP_DECORATIONS
                        || target.approach.iter().any(|v| !v.is_finite())
                    {
                        return Err("invalid M02 use objective");
                    }
                }
                MissionObjectiveAction::Shoot { .. } => {
                    return Err("M02 cannot contain a shoot objective")
                }
            }
        }
        if m02
            .completed
            .iter()
            .filter(|id| id.as_str() == "party_departed")
            .count()
            != usize::from(self.phase == MissionPhase::Departed)
            || m02
                .completed
                .last()
                .is_some_and(|id| id == "party_departed")
                != (self.phase == MissionPhase::Departed)
            || m02.current.as_ref().is_some_and(|current| {
                current.id == "party_departed"
                    && (m02.completed.len() + 1 != usize::from(m02.total)
                        || !matches!(current.action, MissionObjectiveAction::Arrival { .. }))
            })
        {
            return Err("M02 departure must be the final objective");
        }
        Ok(())
    }
}

#[cfg(test)]
mod m02_wire_tests {
    use super::*;

    fn state() -> MissionState {
        MissionState {
            m20: None,
            epilogue: None,
            id: MissionId::PersonsUnknown,
            run: None,
            rules: CampaignRules::default(),
            attempt: 1,
            phase: MissionPhase::InProgress,
            changed_at: 2,
            party: vec![MissionMember {
                id: Uuid::from_u128(1),
                name: "Walker".into(),
                ready: true,
                alive: true,
                aboard: false,
            }],
            prompts: vec![],
            m03: None,
            m04: None,
            m05: None,
            m06: None,
            m08: None,
            m07: None,
            m09: None,
            m10: None,
            m11: None,
            m12: None,
            m13: None,
            m14: None,
            m15: None,
            m16: None,
            m17: None,
            m18: None,
            m19: None,
            m02: Some(M02ObjectiveState {
                completed: vec!["ward_reached".into()],
                total: 3,
                gate_mask: 0,
                ward_secured: true,
                side_ward_secured: false,
                evacuation: Some(M02EvacuationState::held()),
                current: Some(MissionObjective {
                    id: "companion_released".into(),
                    action: MissionObjectiveAction::Use {
                        target: UseTarget {
                            decoration: 0,
                            approach: [0.0, 0.0, 0.0],
                        },
                    },
                }),
            }),
        }
    }

    #[test]
    fn m02_state_roundtrips_and_rejects_wrong_phase_and_departure_order() {
        let valid = state();
        valid.validate(2).unwrap();
        let json = serde_json::to_string(&valid).unwrap();
        let decoded: MissionState = serde_json::from_str(&json).unwrap();
        decoded.validate(2).unwrap();
        let mut missing_fact: serde_json::Value = serde_json::from_str(&json).unwrap();
        missing_fact["m02"]
            .as_object_mut()
            .unwrap()
            .remove("ward_secured");
        assert!(serde_json::from_value::<MissionState>(missing_fact).is_err());
        let mut wrong_fact: serde_json::Value = serde_json::from_str(&json).unwrap();
        wrong_fact["m02"]["ward_secured"] = serde_json::json!(1);
        assert!(serde_json::from_value::<MissionState>(wrong_fact).is_err());
        let mut missing_side: serde_json::Value = serde_json::from_str(&json).unwrap();
        missing_side["m02"]
            .as_object_mut()
            .unwrap()
            .remove("side_ward_secured");
        assert!(serde_json::from_value::<MissionState>(missing_side).is_err());
        let mut wrong_side: serde_json::Value = serde_json::from_str(&json).unwrap();
        wrong_side["m02"]["side_ward_secured"] = serde_json::json!(1);
        assert!(serde_json::from_value::<MissionState>(wrong_side).is_err());
        let mut missing_evacuation: serde_json::Value = serde_json::from_str(&json).unwrap();
        missing_evacuation["m02"]
            .as_object_mut()
            .unwrap()
            .remove("evacuation");
        let fixture_without_side: MissionState =
            serde_json::from_value(missing_evacuation).unwrap();
        fixture_without_side.validate(2).unwrap();
        let mut missing_after_side_clear = fixture_without_side.clone();
        missing_after_side_clear
            .m02
            .as_mut()
            .unwrap()
            .side_ward_secured = true;
        assert!(missing_after_side_clear.validate(2).is_err());
        let mut extra_captive: serde_json::Value = serde_json::from_str(&json).unwrap();
        extra_captive["m02"]["evacuation"]["captives"] =
            serde_json::json!([[22.6, 0, 9], [24.5, 0, 9], [0, 0, 0]]);
        assert!(serde_json::from_value::<MissionState>(extra_captive).is_err());
        let mut wrong_phase: serde_json::Value = serde_json::from_str(&json).unwrap();
        wrong_phase["m02"]["evacuation"]["phase"] = serde_json::json!("teleported");
        assert!(serde_json::from_value::<MissionState>(wrong_phase).is_err());
        let mut dishonest = valid.clone();
        dishonest
            .m02
            .as_mut()
            .unwrap()
            .evacuation
            .as_mut()
            .unwrap()
            .evacuated = true;
        assert!(dishonest.validate(2).is_err());
        let mut displaced = valid.clone();
        displaced
            .m02
            .as_mut()
            .unwrap()
            .evacuation
            .as_mut()
            .unwrap()
            .captives[0][0] = 1.0;
        assert!(displaced.validate(2).is_err());
        let mut false_wait = valid.clone();
        let evacuation = false_wait
            .m02
            .as_mut()
            .unwrap()
            .evacuation
            .as_mut()
            .unwrap();
        evacuation.phase = M02EvacuationPhase::Waiting;
        assert!(false_wait.validate(2).is_err());
        let mut premature_side = valid.clone();
        premature_side.m02.as_mut().unwrap().side_ward_secured = true;
        premature_side.m02.as_mut().unwrap().ward_secured = false;
        assert!(premature_side.validate(2).is_err());
        let mut invalid = valid.clone();
        invalid.phase = MissionPhase::FindTransfer;
        assert!(invalid.validate(2).is_err());
        invalid = valid.clone();
        invalid.m02.as_mut().unwrap().current.as_mut().unwrap().id = "party_departed".into();
        assert!(invalid.validate(2).is_err());
        invalid = valid.clone();
        invalid.m02.as_mut().unwrap().completed[0] = "party_departed".into();
        assert!(invalid.validate(2).is_err());
        invalid = valid.clone();
        invalid.prompts.push(InteractionPrompt {
            player_id: invalid.party[0].id,
            kind: InteractionKind::ObjectiveUse,
        });
        invalid.validate(2).unwrap();
        invalid
            .m02
            .as_mut()
            .unwrap()
            .current
            .as_mut()
            .unwrap()
            .action = MissionObjectiveAction::Arrival {
            region: Region3 {
                min: [0.0, 0.0, 0.0],
                max: [1.0, 1.0, 1.0],
            },
            feet: [0.5, 0.0, 0.5],
        };
        assert!(invalid.validate(2).is_err());
    }

    #[test]
    fn m01_state_omits_optional_m02_field() {
        let mut m01 = state();
        m01.id = MissionId::RecallNotice;
        m01.phase = MissionPhase::FindTransfer;
        m01.m02 = None;
        m01.validate(2).unwrap();
        assert!(!serde_json::to_string(&m01).unwrap().contains("m02"));
    }

    #[test]
    fn ward_victory_is_required_for_release_progress_and_prompt() {
        let mut before = state();
        before.m02.as_mut().unwrap().ward_secured = false;
        before.validate(2).unwrap();
        before.prompts.push(InteractionPrompt {
            player_id: before.party[0].id,
            kind: InteractionKind::ObjectiveUse,
        });
        assert!(before.validate(2).is_err());
        before.prompts.clear();
        let m02 = before.m02.as_mut().unwrap();
        m02.completed.push("companion_released".into());
        m02.current.as_mut().unwrap().id = "party_departed".into();
        m02.current.as_mut().unwrap().action = MissionObjectiveAction::Arrival {
            region: Region3 {
                min: [0.0, 0.0, 0.0],
                max: [1.0, 1.0, 1.0],
            },
            feet: [0.5, 0.0, 0.5],
        };
        assert!(before.validate(2).is_err());
        before.m02.as_mut().unwrap().ward_secured = true;
        before.validate(2).unwrap();
    }
}
