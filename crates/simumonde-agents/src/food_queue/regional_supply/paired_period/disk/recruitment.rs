//! Automatic open-East recruitment within one paired due posting.
use super::{InvalidFrame, PairedMarketFile, RegionalSupplyFileError};
use crate::{
    decision::Activity,
    mobility::{MobilityWorld, geography::HistoricalLayout},
    wage::{Firm, payroll_checkpoint::PayrollWorkCheckpoint},
};

#[derive(Debug)]
pub struct PairedOpenEastRecruitmentStep {
    pub market: Option<super::PairedMarketStep>,
    pub recruited: Option<u32>,
}

impl PairedMarketFile {
    /// At the existing paired cadence, recruit at most one previously
    /// employed Centre worker whose native observed home is nearer East.
    /// The caller must borrow a quiescent Centre work capture at this same
    /// frontier: only the matching payroll identity and zero credit of
    /// eligible workers are read, never imported as a second work owner.
    /// Does not simulate autonomous suspension, layoffs or unemployment.
    pub fn advance_open_east_recruitment(
        &mut self,
        world: &MobilityWorld,
        expected_tick: u64,
        centre_work: &PayrollWorkCheckpoint,
    ) -> Result<PairedOpenEastRecruitmentStep, RegionalSupplyFileError> {
        let state = self.snapshot();
        if self.travel.is_some()
            || self.east_work.is_some()
            || world.paused()
            || world.tick() != expected_tick
            || !state.policy.east_open
            || !state.policy.central_open
            || state.payroll.accounts.iter().any(|a| a.liquidating)
            || centre_work.firm != Firm::Market
            || centre_work.payroll != state.payroll
        {
            return Err(InvalidFrame);
        }
        let now = world.time() as u64;
        if world.time() != now as f64
            || now
                > state
                    .phase
                    .last_period
                    .checked_add(super::super::PERIOD_SECONDS)
                    .ok_or(InvalidFrame)?
            || world.road_closure_checkpoint() != state.closures
        {
            return Err(InvalidFrame);
        }
        let layout = HistoricalLayout::EastMarket;
        let mobility = world.mobility();
        let occupancy = mobility.occupancy();
        let keys = |r: crate::occupancy::Rectangle| [r.x, r.y, r.width, r.height];
        if !occupancy
            .configured_places()
            .map(|(r, cap)| (keys(r), cap))
            .eq(layout
                .places()
                .iter()
                .filter_map(|p| Some((keys(p.rectangle), p.default_capacity?))))
            || ["market", "market-east"].iter().any(|id| {
                layout
                    .admission_index(id)
                    .and_then(|i| occupancy.building_load(i))
                    .is_none_or(|load| load.capacity == 0)
            })
        {
            return Err(InvalidFrame);
        }
        let population = mobility.population();
        if population.count() != state.assignments.len()
            || population
                .agent_ids()
                .iter()
                .enumerate()
                .any(|(i, &id)| id as usize != i + 1)
        {
            return Err(InvalidFrame);
        }
        let centres = ["market", "market-east"].map(|id| {
            let rectangle = layout
                .places()
                .iter()
                .find(|p| p.id == id)
                .expect("canonical EastMarket includes both outlets")
                .rectangle;
            [
                rectangle.x + rectangle.width / 2.0,
                rectangle.y + rectangle.height / 2.0,
            ]
        });
        let (credits, remainders) = centre_work.work_seconds();
        let candidate = state
            .assignments
            .iter()
            .enumerate()
            .find_map(|(slot, &job)| {
                if job != Some(Firm::Market)
                    || population.activity()[slot] == Activity::Work as u8
                    || credits[slot] != 0.0
                    || remainders[slot] != 0.0
                {
                    return None;
                }
                let at = [
                    f64::from(population.home_x()[slot]),
                    f64::from(population.home_y()[slot]),
                ];
                let distance = centres.map(|p| (p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2));
                (distance[1] < distance[0]).then_some(slot)
            });
        let step = self.advance_market(now, None, candidate)?;
        Ok(PairedOpenEastRecruitmentStep {
            market: step.market,
            recruited: step.reassigned,
        })
    }
}
