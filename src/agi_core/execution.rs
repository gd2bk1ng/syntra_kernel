//! Adaptive, local-first execution strategy selection.
//!
//! This module is deliberately independent of model-provider implementations. It answers
//! one question before inference is selected: what class of mechanism is sufficient for
//! the objective under the current governance and resource constraints?
//!
//! The initial implementation is deterministic and side-effect free. A later runtime
//! can use the resulting plan to invoke a cache, local model, remote provider, tool,
//! or other execution backend.

/// The broad execution mechanisms understood by the adaptive planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StrategyKind {
    /// Use deterministic computation or an existing rule.
    Deterministic,
    /// Reuse an exact or sufficiently fresh cached result.
    Cache,
    /// Reuse information already available in local memory.
    Memory,
    /// Use a lightweight model available on the local device.
    LocalModel,
    /// Use a larger local model when the objective requires it.
    LargeLocalModel,
    /// Coordinate more than one local mechanism in parallel or in sequence.
    HybridLocal,
    /// Use a remote model or service when policy explicitly permits it.
    RemoteModel,
}

/// Resource and governance constraints supplied to strategy selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutionPolicy {
    /// Whether remote/network execution is permitted.
    pub allow_remote: bool,
    /// Whether the strategy must remain fully local.
    pub local_only: bool,
    /// Whether the device is being treated as fanless or thermally constrained.
    pub fanless: bool,
    /// Maximum relative CPU pressure accepted by the strategy, from 0 to 100.
    pub max_cpu_percent: u8,
    /// Maximum relative memory pressure accepted by the strategy, from 0 to 100.
    pub max_memory_percent: u8,
    /// Whether additional monetary spend is permitted.
    pub allow_paid_services: bool,
}

impl Default for ExecutionPolicy {
    fn default() -> Self {
        Self {
            allow_remote: false,
            local_only: true,
            fanless: true,
            max_cpu_percent: 70,
            max_memory_percent: 70,
            allow_paid_services: false,
        }
    }
}

/// Requirements extracted from a cognitive objective.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectiveRequirements {
    /// Whether exact deterministic processing is sufficient.
    pub deterministic_sufficient: bool,
    /// Whether a previously computed answer may satisfy the objective.
    pub cache_sufficient: bool,
    /// Whether existing local memory may satisfy the objective.
    pub memory_sufficient: bool,
    /// Whether a lightweight local model is sufficient.
    pub local_model_sufficient: bool,
    /// Whether a larger model is required.
    pub large_model_required: bool,
    /// Whether remote model capability is specifically required.
    pub remote_capability_required: bool,
}

impl Default for ObjectiveRequirements {
    fn default() -> Self {
        Self {
            deterministic_sufficient: false,
            cache_sufficient: false,
            memory_sufficient: false,
            local_model_sufficient: false,
            large_model_required: false,
            remote_capability_required: false,
        }
    }
}

/// A candidate execution strategy with coarse resource estimates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrategyCandidate {
    /// Strategy represented by this candidate.
    pub kind: StrategyKind,
    /// Estimated CPU pressure from 0 to 100.
    pub cpu_percent: u8,
    /// Estimated memory pressure from 0 to 100.
    pub memory_percent: u8,
    /// Estimated monetary cost in abstract cost units.
    pub cost_units: u32,
    /// Whether the strategy requires network access.
    pub requires_network: bool,
    /// Whether the candidate is considered sufficient for the objective.
    pub sufficient: bool,
}

impl StrategyCandidate {
    /// Construct a candidate with explicit resource and sufficiency information.
    pub const fn new(
        kind: StrategyKind,
        cpu_percent: u8,
        memory_percent: u8,
        cost_units: u32,
        requires_network: bool,
        sufficient: bool,
    ) -> Self {
        Self {
            kind,
            cpu_percent,
            memory_percent,
            cost_units,
            requires_network,
            sufficient,
        }
    }
}

/// The outcome of adaptive strategy selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutionPlan {
    /// Selected strategy.
    pub strategy: StrategyKind,
    /// Estimated CPU pressure.
    pub estimated_cpu_percent: u8,
    /// Estimated memory pressure.
    pub estimated_memory_percent: u8,
    /// Estimated monetary cost.
    pub estimated_cost_units: u32,
    /// Whether the selected strategy requires network access.
    pub requires_network: bool,
}

/// Why no candidate could be selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionFailure {
    /// No candidate can satisfy the objective.
    NoSufficientStrategy,
    /// A candidate would violate the current execution policy.
    PolicyConflict,
}

/// Select the least powerful sufficient strategy allowed by policy.
///
/// Candidates are considered in increasing capability order. The first candidate that
/// is sufficient and satisfies the resource, network, and payment constraints wins.
/// This makes the selection deterministic and prevents an LLM call from becoming the
/// default solution when a cheaper mechanism is sufficient.
pub fn select_strategy(
    candidates: &[StrategyCandidate],
    policy: ExecutionPolicy,
) -> Result<ExecutionPlan, SelectionFailure> {
    let mut saw_sufficient = false;

    for kind in [
        StrategyKind::Deterministic,
        StrategyKind::Cache,
        StrategyKind::Memory,
        StrategyKind::LocalModel,
        StrategyKind::LargeLocalModel,
        StrategyKind::HybridLocal,
        StrategyKind::RemoteModel,
    ] {
        let Some(candidate) = candidates.iter().find(|candidate| candidate.kind == kind) else {
            continue;
        };

        if !candidate.sufficient {
            continue;
        }

        saw_sufficient = true;

        if candidate.cpu_percent > policy.max_cpu_percent
            || candidate.memory_percent > policy.max_memory_percent
            || (policy.fanless && candidate.cpu_percent > 60)
            || (policy.local_only && candidate.requires_network)
            || (!policy.allow_remote && candidate.requires_network)
            || (!policy.allow_paid_services && candidate.cost_units > 0)
        {
            continue;
        }

        return Ok(ExecutionPlan {
            strategy: candidate.kind,
            estimated_cpu_percent: candidate.cpu_percent,
            estimated_memory_percent: candidate.memory_percent,
            estimated_cost_units: candidate.cost_units,
            requires_network: candidate.requires_network,
        });
    }

    if saw_sufficient {
        Err(SelectionFailure::PolicyConflict)
    } else {
        Err(SelectionFailure::NoSufficientStrategy)
    }
}

/// Build the standard strategy ladder from objective requirements.
///
/// This function only describes candidate mechanisms. It does not execute them and
/// does not select a provider.
pub fn candidates_for(
    requirements: ObjectiveRequirements,
    local_model_cpu_percent: u8,
    local_model_memory_percent: u8,
    large_model_cpu_percent: u8,
    large_model_memory_percent: u8,
) -> Vec<StrategyCandidate> {
    let mut candidates = Vec::new();

    if requirements.deterministic_sufficient {
        candidates.push(StrategyCandidate::new(
            StrategyKind::Deterministic,
            1,
            1,
            0,
            false,
            true,
        ));
    }

    if requirements.cache_sufficient {
        candidates.push(StrategyCandidate::new(
            StrategyKind::Cache,
            2,
            2,
            0,
            false,
            true,
        ));
    }

    if requirements.memory_sufficient {
        candidates.push(StrategyCandidate::new(
            StrategyKind::Memory,
            5,
            5,
            0,
            false,
            true,
        ));
    }

    if requirements.local_model_sufficient {
        candidates.push(StrategyCandidate::new(
            StrategyKind::LocalModel,
            local_model_cpu_percent,
            local_model_memory_percent,
            0,
            false,
            true,
        ));
    }

    if requirements.large_model_required {
        candidates.push(StrategyCandidate::new(
            StrategyKind::LargeLocalModel,
            large_model_cpu_percent,
            large_model_memory_percent,
            0,
            false,
            true,
        ));
    }

    if requirements.remote_capability_required {
        candidates.push(StrategyCandidate::new(
            StrategyKind::RemoteModel,
            10,
            10,
            1,
            true,
            true,
        ));
    }

    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_strategy_wins_over_model() {
        let requirements = ObjectiveRequirements {
            deterministic_sufficient: true,
            local_model_sufficient: true,
            ..Default::default()
        };
        let candidates = candidates_for(requirements, 40, 30, 70, 60);
        let plan = select_strategy(&candidates, ExecutionPolicy::default()).unwrap();
        assert_eq!(plan.strategy, StrategyKind::Deterministic);
    }

    #[test]
    fn cache_wins_when_deterministic_is_unavailable() {
        let requirements = ObjectiveRequirements {
            cache_sufficient: true,
            local_model_sufficient: true,
            ..Default::default()
        };
        let candidates = candidates_for(requirements, 40, 30, 70, 60);
        let plan = select_strategy(&candidates, ExecutionPolicy::default()).unwrap();
        assert_eq!(plan.strategy, StrategyKind::Cache);
    }

    #[test]
    fn fanless_policy_rejects_high_cpu_local_model() {
        let requirements = ObjectiveRequirements {
            local_model_sufficient: true,
            ..Default::default()
        };
        let candidates = candidates_for(requirements, 80, 30, 90, 70);
        let result = select_strategy(&candidates, ExecutionPolicy::default());
        assert_eq!(result, Err(SelectionFailure::PolicyConflict));
    }

    #[test]
    fn remote_is_rejected_by_default() {
        let requirements = ObjectiveRequirements {
            remote_capability_required: true,
            ..Default::default()
        };
        let candidates = candidates_for(requirements, 40, 30, 70, 60);
        let result = select_strategy(&candidates, ExecutionPolicy::default());
        assert_eq!(result, Err(SelectionFailure::PolicyConflict));
    }

    #[test]
    fn remote_can_be_enabled_explicitly() {
        let requirements = ObjectiveRequirements {
            remote_capability_required: true,
            ..Default::default()
        };
        let candidates = candidates_for(requirements, 40, 30, 70, 60);
        let policy = ExecutionPolicy {
            allow_remote: true,
            local_only: false,
            fanless: false,
            max_cpu_percent: 100,
            max_memory_percent: 100,
            allow_paid_services: true,
        };
        let plan = select_strategy(&candidates, policy).unwrap();
        assert_eq!(plan.strategy, StrategyKind::RemoteModel);
    }

    #[test]
    fn no_sufficient_strategy_is_distinct_from_policy_conflict() {
        let candidates = [StrategyCandidate::new(
            StrategyKind::LocalModel,
            40,
            30,
            0,
            false,
            false,
        )];
        assert_eq!(
            select_strategy(&candidates, ExecutionPolicy::default()),
            Err(SelectionFailure::NoSufficientStrategy)
        );
    }

    #[test]
    fn cost_is_rejected_without_paid_services() {
        let candidate =
            StrategyCandidate::new(StrategyKind::LocalModel, 20, 20, 1, false, true);
        assert_eq!(
            select_strategy(&[candidate], ExecutionPolicy::default()),
            Err(SelectionFailure::PolicyConflict)
        );
    }
}
