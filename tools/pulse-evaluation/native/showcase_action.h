#pragma once

// A build may opt in to a hash-pinned vendor teaching scenario. The incoming
// request never contains native actions or equipment, dosing, or care settings.
#ifdef SIMUMONDE_HAS_PULSE_SHOWCASE
#include "showcase_fixture.h"
#include "cdm/patient/actions/SEConsciousRespiration.h"
#include "cdm/scenario/SEScenario.h"
#include "cdm/system/equipment/inhaler/actions/SEInhalerConfiguration.h"
#include "cdm/system/equipment/inhaler/SEInhaler.h"
#endif

namespace simumonde_showcase {
constexpr std::string_view Preset = "pulse-showcase-inhaled-training-v1";
#ifdef SIMUMONDE_HAS_PULSE_SHOWCASE
inline bool act(PhysiologyEngine& engine, const std::string& root) {
  SEScenario vendor(engine.GetLogger(), root);
  if (!vendor.SerializeFromString(simumonde_showcase_wire, eSerializationFormat::JSON)) return false;
  const SEInhalerConfiguration* delivery = nullptr;
  const SEConsciousRespiration* maneuver = nullptr;
  for (const auto* action : vendor.GetActions()) {
    if (const auto* candidate = dynamic_cast<const SEInhalerConfiguration*>(action)) {
      if (delivery || maneuver || !candidate->HasConfiguration() ||
          candidate->HasConfigurationFile() || !candidate->IsValid()) return false;
      delivery = candidate;
    }
    if (const auto* candidate = dynamic_cast<const SEConsciousRespiration*>(action)) {
      if (!delivery || maneuver || !candidate->IsValid() || !candidate->HasCommands()) return false;
      maneuver = candidate;
    }
  }
  // Never run the vendor scenario itself. Only these native actions are taken
  // from it, in order, against the independently initialized fictional state.
  return delivery && maneuver && engine.ProcessAction(*delivery) && engine.ProcessAction(*maneuver);
}

inline bool active(const PhysiologyEngine& engine) {
  const auto* actor = engine.GetInhaler();
  return actor && actor->HasSubstance() && actor->GetState() == eSwitch::On;
}
constexpr bool Available = true;
#else
inline bool act(PhysiologyEngine&, const std::string&) { return false; }
inline bool active(const PhysiologyEngine&) { return false; }
constexpr bool Available = false;
#endif
}  // namespace simumonde_showcase
