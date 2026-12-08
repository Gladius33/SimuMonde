# Optional, private Open Systems Pharmacology evaluation

This experiment uses Linux x86-64 native binaries from the official
[OSP R-universe package](https://open-systems-pharmacology.r-universe.dev/ospsuite)
instead of installing R or .NET. It runs one published **synthetic decay
equation**, not a pharmacokinetic model of a patient. The public Rust API
does not route to it, and its state is never coupled to Pulse or BioGears.

Supply the checked `ospsuite_12.4.5.tar.gz` manually and stage it with
`private_osp_runtime.py --operator-archive … --work-dir …`. Supply the
original `S3_reduced.xml` from the official SimModel revision
`a83d48c181038ad303bb63d952e864dc68e03dbc`, under `tests/TestData`. The
program checks its digest, never accepts a user-written model, and modifies
only the two mathematical coefficients and fixed numerical tolerances in a
temporary copy. No upstream binaries or fixtures are part of SimuMonde.

`compare_inert_decay.py --runtime … --upstream-fixture … --reference … --alternative …`
accepts two distinct bounded JSON inputs such as
`{"schema":"simumonde-osp-inert-ode-v1","initial_amount":7,"decay_coefficient":0.25}`.
Both trajectories are from the same native numeric solver, but independent.
They are compared with the analytic solution; no dose, treatment, clinical
effect, patient data, or model portability is inferred. The source projects
state GPLv2; this experiment makes no redistribution decision.

### Optional local Rust entry point

The existing probe exposes `inert-reference-check-stdin` and
`inert-reference-run-stdin` separately from its physiology routes. The
input is the same bounded three-line document for both:

```text
simumonde-inert-reference-v1
reference	7	0.25
alternative	12	1.1
```

Fields are separated by tabs. Preflight requires no files and does not
execute anything. Run mode needs four absolute, trusted operator paths:
the Python executable, this directory's `bridge_inert_stdio.py`, the
private staged native runtime directory, and the original upstream
fixture. The Rust probe starts the worker without a shell or inherited
credentials, bounds the request, reply and process time, and independently
checks both trajectories at all 21 grid points before returning any
result. It does not activate a new medical provider, accept clinical
fields, call any service, or generate treatment estimates.

### Optional offline kit

Build and extract the private P01 kit with `p01-offline-kit.py` and
`--with-osp-reference`. That variant contains the Rust binary and ordinary
Python helper sources only; it does not contain external native libraries,
a Model, Python, or patient data. Supply a trusted kit digest and revision to
`scripts/run-osp-offline-reference.py`. Without optional operator native
paths it runs local preflight only. When the separate pinned runtime and
fixture are configured explicitly, it runs the two mathematical trajectories
twice and records a result only when the bytes match.

`verify_osp_offline_receipt.py` verifies the separately supplied exact
receipt digest, request and synthetic numerical result without executing
a provider. Verification of integrity and arithmetic is not proof of
native execution or permission to distribute the kit.

### Anonymous multi-compartment transport reference

The separate `verify_transport_reference.py` command works only with two
unchanged, version-pinned `PKModelCoreCaseStudy` solver fixtures supplied
by the operator from the OSP SimModel repository. Nothing in this probe
downloads, bundles or accepts arbitrary XML. Each independently run
source contains 18 anonymous quantities and 17 observers. The verifier
checks the entire fixed time grid, total inventory before and after the
authored abstract event, and a known observer relation. It compares all
sample bytes even though vendor entity IDs differ between the inputs.

Use `capture` with a new receipt path and the two matching local roots
(`--runtime`, `--fixtures`); use `verify` with an independently supplied
`--receipt-sha256` to recheck the document without running the solver.
`recompute` additionally runs the same exact fixtures again with both
roots and refuses any byte difference. The files are mathematical
reference data, not a body's drug model, treatment, clinical time or
observation units. No model or native library is included.

For the private standalone installer, there is a separate
`p01-offline-kit.py build --with-osp-transport ...` variant. It includes
only the exact Rust adapter and helper sources; the earlier inert-only
kit remains separately verified. Run `scripts/run-osp-transport-kit.py`
against the trusted ZIP digest and revision. With no native directories
it checks the installed preflight only. Supplying both pinned local
directories runs twice through the installed Rust verification boundary.
The kit does not contain any fixture, package, native solver or
permission to distribute them.

### Independent check of the anonymous transport equations

The optional `verify_independent_transport.py` checks the same two
immutable source files but does not use OSP to interpret the independent
equations. Its restricted arithmetic interpreter accepts just the
operators used in those pinned fixtures; two separately implemented
SciPy methods (Radau and LSODA) then solve the decoded equation system.
The source event is handled at the same time and keeps the original
pre-event sample. The comparison checks the full observation grid and
all 18 anonymous quantities and 17 observers, without assigning clinical
units. The required independently installed SciPy environment is
optional and is not included in the Rust or native comparator runtime.

A match is a numerical cross-check of the same upstream model,
not independent experimental validation of that model, a pharmacology
claim, or an inference about patients. See the [SciPy method reference](https://docs.scipy.org/doc/scipy/reference/generated/scipy.integrate.solve_ivp.html).

### One numerical intersection shared with RoadRunner

`cross_solver_decay.py capture --osp-runtime ... --osp-fixture ... REQUEST`
also requires the separately installed optional libRoadRunner 2.11.0
solver. The fixed, ASCII tab-separated request has three lines:

```text
simumonde-cross-solver-inert-decay-v1
reference	7	0.25
alternative	7	1.1
```

The two inputs vary only a numerical coefficient. In each, both native
solvers are independently invoked and all 21 aligned points of A/A0,
the remaining fraction in the first pool, are checked against the
dimensionless analytic equation. Their other states are *not*
equated: the receiving pool in SBML is checked only as an internal
RoadRunner conservation identity. There is no physical time conversion
for the OSP source and no compound or physiological interpretation.
The local receipt can be rechecked with `verify RECEIPT` without
either native solver. That checks the arithmetic, not authentic origin
of the observations, model coupling, clinical behavior, or release rights.

Rust exposes the same bounded input through `cross-inert-check-stdin`
(with no native environment or arguments) and `cross-inert-run-stdin`.
Run mode receives the existing four OSP operator paths, followed by
the existing four RoadRunner operator paths. Both references are
independently rechecked. Rust returns normalized samples only after
both providers have returned and all samples agree within the fixed
numeric bounds. A provider failure never produces a partial result.
This optional comparison is not a normal physiology route or a way to
transfer state between engines.

For an offline technical package, build the separate private flavor
`p01-offline-kit.py build --with-cross-inert ...`, and run
`scripts/run-cross-inert-kit.py` from the exact trusted source. Supply
the kit digest, revision and request. Without `--execute` there are
no native paths accepted and only the installed preflight runs.
With `--execute`, pass the four explicit local operator paths
(`--osp-runtime`, `--osp-fixture`, `--road-module`, `--python-library`).
The kit has only the Rust adapter and helper source, not a vendor model,
runtime, solver, Python, or its packages. It compares two installed
native repeats, independently recaptures results via both provider
interfaces, and returns a local receipt only for a complete match.
A successful receipt does not authorize distribution or use with
patients. Use a new `--receipt` name to save a private record.

### Exécuter un vrai fichier PKML d'exemple, sans réinterprétation

Le [fixture PKML publié par OSP](https://github.com/Open-Systems-Pharmacology/OSPSuite-R/blob/570728bfba0f48213f439703366f3338996f3339/inst/extdata/Aciclovir.pkml)
est ici un modèle de référence **figé**, pas un format d'entrée utilisateur.
Les versions plus anciennes peuvent contenir des données d'observation qui
demandent un ancien désérialiseur : aucune activation de ce désérialiseur ni
suppression de ces données. Seule l'empreinte du fichier exact, sans bloc
d'observations incorporé, est admise.

Sur Linux x86-64, fournir soi-même l'archive `ospsuite_12.4.5.tar.gz`
épinglée, le PKML d'exemple exact et le SDK .NET 8.0.428 provenant d'une
archive de l'éditeur dont on a vérifié l'empreinte SHA-512 avant extraction.
Les chemins du SDK désignent une installation locale contrôlée par
l'opérateur. Aucun paquet, exécutable ou modèle externe n'est livré :

```sh
python3 tools/osp-evaluation/run_pkml_reference.py \
  --operator-archive /absolute/path/ospsuite_12.4.5.tar.gz \
  --operator-model /absolute/path/Aciclovir.pkml \
  --verified-dotnet-sdk /absolute/path/verified-dotnet-sdk
```

Le chargeur PKML officiel calcule le modèle inchangé. Le même export officiel
du modèle est ensuite calculé par l'API C++ SimModel dans un autre processus.
L'audit compare les bits en précision de sortie binary32 aux 491 instants
pour le temps et deux observateurs. Les deux parcours partagent le même
solveur d'origine : l'accord ne constitue donc pas une validation
scientifique indépendante. Une seconde exécution dans un autre répertoire
doit reproduire les octets du résultat et de l'export, avec les identifiants
du modèle préservés. Seules les empreintes et mesures d'accord, pas les
trajectoires ni le modèle, figurent sur stdout. Aucune modification de
profil, de protocole ou de dose, aucune donnée personnelle, aucune
validation clinique et aucun droit de redistribution présumé. Ce contrôle
hors ligne n'active pas le routeur Rust.

La façade Rust expérimentale expose le même contrôle avec un moteur
distinct, `osp-pkml-reference-12.4.5`. Aucun lien n'est fait avec Pulse
ou BioGears. L'entrée ne peut pas contenir un profil, une dose, un chemin
ou une URL. En préflight, aucun fichier n'est ouvert :

```text
simumonde-fictional-study-router-v1
engine	osp-pkml-reference-12.4.5

simumonde-known-pkml-reference-request-v1
fixture	osp-r-aciclovir-export-570728bf
```

`local-study-run-stdin PYTHON HELPER ARCHIVE PKML SDK_ROOT < request.tsv`
utilise cinq chemins absolus configurés par l'opérateur. Le `HELPER`
est `run_pkml_reference.py`. Le résultat contient uniquement le reçu
numérique attendu, pas les concentrations. La présence d'un reçu produit
par un outil contrôlé localement ne vaut pas attestation authentifiée
d'une provenance tierce. Un résultat incompatible est refusé, sans
automatisme de repli ni approximation. Le service n'est pas ouvert à
des chemins clients et ne simule aucun traitement de patient.

### Entrées de morphologie adulte fictive, sans calcul de traitement

La voie `osp-adult-physiology-12.3.173` appelle le
[générateur officiel d’individu](https://www.open-systems-pharmacology.org/OSPSuite-R/reference/createIndividual.html)
via l’archive OSP et le SDK épinglés, avec l’exacte base SQLite de
physiologie amont. Elle accepte une famille adulte simulée et quatre
paramètres bornés ; elle ne charge ni PKML, ni clinique, ni dossier.
Les valeurs de test ne désignent aucune personne.

```text
simumonde-fictional-study-router-v1
engine	osp-adult-physiology-12.3.173

simumonde-osp-fictional-adult-profile-v1
sex-model	female
age-years	55
height-cm	162
weight-kg	68
seed	11221
```

`local-study-check-stdin` ne démarre aucun exécutable. Pour Linux x86-64,
`local-study-run-stdin PYTHON HELPER ARCHIVE SDK_ROOT` reçoit ce
document sur stdin et quatre chemins absolus configurés par l’opérateur.
Le helper `run_adult_profile.py` peut aussi être appelé séparément avec
`--operator-archive` et `--verified-dotnet-sdk`. Il force deux nouvelles
générations isolées, et refuse un reçu ambigu, modifié ou hors périmètre.

Le reçu distingue **96 paramètres distribués** et **53 grandeurs dérivées**
avec des empreintes séparées. Il expose seulement quatre mesures versionnées,
avec unités et catégorie ; le poids est une grandeur dérivée et la taille
amont est en décimètres. Aucun modèle n’est exécuté avec ces paramètres
et aucune formule, dose ou réponse thérapeutique n’est déduite. La famille
de référence du fournisseur n’établit pas l’aptitude à simuler une autre
population, une maladie, un patient ou un traitement. Il faudrait démontrer
séparément une projection dans un modèle compatible, sans remplacer ses
paramètres dérivés. Aucune base, donnée ou DLL tierce n’est livrée.

### Projection numérique bornée dans l’exemple PKML exact

Le même générateur offre deux modes CLI séparés avec le
[PKML d’exemple exact](https://github.com/Open-Systems-Pharmacology/OSPSuite-R/blob/570728bfba0f48213f439703366f3338996f3339/inst/extdata/Aciclovir.pkml)
fourni par l’opérateur : `--projection check --approved-reference FILE`
et `--projection run --approved-reference FILE`, sur la commande
`run_adult_profile.py` ci-dessus et avec le corps du profil seul sur stdin.
Les noms et unités de 96 paramètres distribués doivent correspondre de
manière unique aux cibles, sans formule explicite ni conversion devinée.
En mode check aucune valeur n’est appliquée et aucun modèle n’est simulé.

En mode run, un contrôle et une variante sont chargés séparément ; les
96 valeurs sont appliquées et relues dans la variante uniquement. Les
53 résultats dérivés ne sont jamais écrits, et leurs indicateurs de formule
sont vérifiés. Les autres paramètres, dont le protocole de l’exemple,
ne sont pas modifiés par le programme. L’empreinte du contrôle doit
encore correspondre au témoin épinglé. Le programme compare les deux
observateurs sur les mêmes 491 instants, deux fois dans des processus
neufs, et ne rend que des effectifs et empreintes. Il ne rend ni dose,
ni trajectoire réutilisable en clinique, ni effet de traitement.
La voie Rust commune `osp-profile-known-pkml-12.3.173` reçoit ce profil
dans une enveloppe additionnelle avec l'identifiant fixé. Elle refuse
tout fichier, modèle, diagnostic, dose ou traitement dans le document :

```text
simumonde-fictional-study-router-v1
engine	osp-profile-known-pkml-12.3.173

simumonde-osp-fictional-profile-to-known-pkml-v1
fixture	osp-r-aciclovir-export-570728bf

simumonde-osp-fictional-adult-profile-v1
sex-model	female
age-years	55
height-cm	162
weight-kg	68
seed	11221
```

`local-study-check-stdin` ne vérifie que le document. Pour lancer la
comparaison locale avec le fournisseur exact, le mode
`local-study-run-stdin PYTHON HELPER ARCHIVE PKML SDK_ROOT` reçoit cinq
chemins absolus de l'opérateur. Le helper est `run_adult_profile.py`.
Le reçu précise le profil fictif appliqué, le contrôle fixe et les
effectifs techniques, jamais une concentration ou un conseil. Aucun
fichier externe n’est fourni ni redistribué.

### Comparing two inputs in the one fixed PKML numerical fixture

For an explicitly fictional adult profile and the same approved reference,
the local operator may use `run_adult_profile.py --projection compare
--fixture-inputs A B`. The two integers are **distinct unitless shares of
the existing fixture input**, from 0 to 1000 permille. They are not doses
in clinical units, do not generalize to a different file and are not therapy
options. Both copies get the same authored anatomy, with 96 checked writes
and no explicit formula writes. The native worker verifies that only the
pinned input changes; the time parameters and independently re-run stock
trace stay exact. Zero requires zero numerical output. The third copy is used
only for the pinned unchanged reference trace. Each pair is run again in a
fresh process, and the receipt binds both shares, profile and identities. It
contains trace digests and comparison counts, **not concentration values**.

This local operator route does not expose a Rust API, arbitrary interventions,
pharmacodynamic effect, disease progression, or clinical predictions. It runs
separately from the experimental animal-data audits, neither of which uses
this fixture.

The optional Rust study router also exposes this exact local operation as
`osp-paired-known-pkml-12.3.173` with request family
`simumonde-osp-fictional-paired-pkml-input-v1`. Its payload names the
existing fixture, then `input-a-permille` and `input-b-permille` in that
order, followed by the versioned fictional adult profile. The native
runtime arguments remain operator-owned and outside any request. Preflight
loads no engine; unsupported fields or file requests are refused and never
routed to another model. A successful native result exposes only the sealed
comparison envelope.

### Optional published incretin model comparison

The independently supplied
[authors' SimModel export archive](https://github.com/Open-Systems-Pharmacology/Incretins-Model/tree/2ab6f0d722a172a859e9904af14155255795c940)
provides the companion model to [Balazki et al.](https://doi.org/10.1002/psp4.12520).
`run_incretins_reference.py` selects one exact export and runs a separate
native C++ SimModel instance per fixed numerical branch, repeated in fresh
processes. It checks the entire common grid for four selected observables:
exposure, target occupancy, active GLP-1 and active GIP. The comparison only
changes the one author-identified parameter. The filename alone does not
identify a true zero-input control, and the figure label is not interpreted
as a clinical dose.

The resulting receipt describes computational behavior of that published model
only. It does not expose raw series, use experimental data records, modify the
clinical API, or qualify efficacy. The model archive and native runtime are
separately supplied and not redistributed. The historical project file and any
unsafe deserialization facility are not used. No clinical scenario or model
selection is inferred from this result.

#### Why the archived export is not a reproduction of Figure 6

`audit_incretins_protocol.py --operator-model-archive …` reads only the
pinned source and verifies the active event conditions, reference-clock
anchor, units and durations. Relative to the oral reference event, the
export activates **both** incretin infusions at model offset 40 minutes.
Figure 6 of the publication describes a **separate** infusion per panel
at offset 20 minutes. The audit refuses a quantitative figure comparison
on these two grounds; it does not adjust parameters or choose a convenient
window after looking at a curve. This is separate from the reproducible
internal numerical contrast above.

The aggregate Andersen study was already used to evaluate the model
publication, and a different later oral-glucose or arginine protocol
cannot validate this frozen fixture. No individual data are needed or used.
A timing match on an unrelated future fixture would not by itself establish
the endpoint, assay, population, or clinical validity.

A distinct `run_incretins_figure_check.py` reference derives a GLP-1-only
scenario with the article's relative clock. It does not repair or relabel the
archived export. Two event literals are changed explicitly; the original
source, original contrast command, concentration observer and remaining
protocol attributes are unchanged. The three numerical input configurations
are fixed research references; arbitrary intervention inputs are unsupported.

The check prespecifies a closed stimulus window, conversion from µmol/L to
pmol/L and a 10% band around three approximate **model-predicted** peaks
reported by the authors. Disagreement is retained if present. It is not a
comparison against independent measurements, a claim of treatment effect
in an individual, or a supported clinical API. The three aggregate model
peaks and the fresh-run receipt are reported, not trajectories.

### Optional GIM whole-body model numerical comparison

The [authors' separately supplied GIM export](https://github.com/Open-Systems-Pharmacology/Glucose-Insulin-Model/tree/17a7f8eaac8d6c3e3f49d0a6e0fe6101e4bc3e18)
implements a published [glucose–insulin–glucagon mechanism](https://doi.org/10.1038/psp.2013.40).
For the approved exact export, `run_gim_meal_reference.py` compares the unchanged
stock state to a fresh run enabling only the model's existing oral-glucose
event. It reports whether the three selected venous-plasma observations
change on their shared clock, with a matching initial observation, and exact
repeatability. The common native worker still runs the original two model
references. It does not expose raw values or choose a drug or regimen.

This is not a reproduction of the authors' clinical comparison: their
example additionally imports a parameter table and computes a steady-state
history before starting the intervention. This smoke comparison deliberately
does neither. The original source and runtime remain operator-provided; the
GLP-1 model and GIM are not coupled just because they share a solver.

`run_gim_warm_start.py` is a separate numerical restart check on the pinned
closed stock model. It captures the literal state at minute 1000, verifies
whether each native quantity requires a full series or is explicitly
constant, and reapplies finite values to a fresh copy without changing any
formula-bound initial value. Signed internal states allowed by the model are
counted and carried exactly rather than silently clamped. Their numerical
propagation says nothing about whether they are physiologically meaningful.

The comparison uses three selected observations for the next 301 modeled
minutes and an unmodified continuous control. The 0.1% comparison band is an
engineering test for these observables only, not a full-solver continuation
claim. The authors' study parameter table, observed data, patient inputs and
interventions are not used; the state bytes remain in transient private work.

`run_gim_meal_rebase_audit.py` compares a continuous stock meal at the warm
frontier with the same model event immediately after reinitialization. It
measures the unchanged controls separately. Passing the controls is necessary
but insufficient: on the checked export, two meal observables exceed the
prespecified 0.1% tolerance, and the audit reports numerical disagreement.
It does not repair the discrepancy by re-timing the event or loosening the
threshold. The strict option `--require-agreement` retains the diagnostic
JSON but exits with status 3 when the comparison is rejected.

This is an audit of numerical reinitialization on the supplied stock model,
not independent observation, not a medical model qualification, and not a
claim that interventions can be resumed exactly.

`run_gim_precision_audit.py` is a distinct sensitivity test. It retains the
published solver settings and their numerical refusal, then compares them to
two predeclared tighter solver profiles (100× and 1000× reduction in the
absolute and relative numerical tolerances). The native solver reports the
exact requested tolerance pair on each execution. No literal physiological
parameter, event, requested sample clock, or numerical acceptance band is
retuned. The two tighter responses are compared with each other as well as
against their own continuous controls.

A passing diagnostic does not authorize applying the tighter profile
automatically, invalidate the recorded stock refusal, or validate the model
against a patient. It only measures convergence of the selected model
observables under the tested restart and fixed event.

`run_gim_author_profiles.py` accepts the separately supplied, exact reference
parameter workbook (`xlrd==2.0.1` for that optional operator path). The stock
export contains a selector value of 2; the workbook explicitly supplies
different reference values on its `Healthy` and `T1DM` sheets. The filename
alone does not classify the stock model. The two fixed virtual configurations
are checked per path, numeric literal and unit, then run with all interventions
off. A zero difference at a chosen comparison floor does not imply the
configurations are identical or their outputs are accurate for an individual.
It is not a diagnosis selector, a portable clinical API, or validation of a
diabetes treatment. No individual records or workbook contents are released.

### Crossed virtual profile / stock event audit

`run_gim_profile_events.py` runs the two published virtual parameter sets with the
one existing source event enabled or disabled, four arms in all. It verifies
that reversing the event flag restores the exact trusted control XML for that
profile, that each pair starts at the same observed values, and that fresh
processes reproduce all traces. The report counts changes within each paired
profile and in the difference of those paired differences. Baseline differences
between profiles are not counted as effects of the event. The report carries
hashes rather than the underlying curves. This is a fixed model diagnostic,
not a protocol selector, individual prediction, treatment simulation or
comparison with observed data.

The optional local Rust study route accepts the exact reference selection
below. Its preflight does not start Python. The execution path takes five
operator-side absolute paths: Python 3 with xlrd 2.0.1, the audited helper,
the pinned runtime archive, the pinned reference XML, and the pinned workbook.
The request supplies none of those paths, and no model or asset is bundled.

```text
simumonde-fictional-study-router-v1
engine	osp-gim-profile-event-reference-12.4.5

simumonde-gim-profile-event-request-v1
profiles	Healthy	T1DM
arms	control	source-event
```

`local-study-check-stdin` is available without the native model.
`local-study-run-stdin PYTHON HELPER RUNTIME MODEL WORKBOOK` is an explicit
Linux x86-64 operator route. A different receipt, unsupported profile or
intervention fails with no result and never tries another engine.
The receipt checks four exact numerical traces; it is not a signature
or validation against observations.

### Protocol identity before an external comparison

`run_gim_protocol_audit.py` requires the exact source XML, author workbook
and [author execution script](https://github.com/Open-Systems-Pharmacology/Glucose-Insulin-Model/blob/17a7f8eaac8d6c3e3f49d0a6e0fe6101e4bc3e18/GIM_simulations.m).
The earlier numerical fixture toggles one stock event. It does **not**
reproduce the script's OGTT preparation, absolute-load override or separate
gastric meal-effect settings. The check is against effective metadata of
both derived virtual profiles, not the filename or event label.
The [Borghi et al. study abstract](https://pubmed.ncbi.nlm.nih.gov/6390086/)
reports blood glucose rather than this model's plasma glucose, and does
not establish comparable simulated gastric-effect settings. No study
measurements are ingested and no matrix conversion is inferred.
`--require-comparable` returns code 3 with a structured refusal.
Even matching metadata would not validate a quantitative comparison.


The GIM protocol audit v2 reports readout matrix and sampling site
separately. The author-script OGTT output block actually reads only
glucose and insulin in the peripheral venous plasma compartment, not
glucagon just because a stock output path exists. An unknown sampling
site does not become peripheral venous by inference. This receipt
records coverage and refusals; it neither reads observations nor
authorizes a scientific comparison.

### Private author-virtual OGTT numerical replay

`run_gim_author_ogtt.py` accepts four operator-owned, hash-pinned OSP inputs
(the source XML, parameter workbook, author script and Linux native archive).
It prepares only the pinned author's virtual case 4: a closed settling run, a
fresh clock seeded with the literal species frontier, then the authored oral
input and gastric event. Formula-initialized species are not rewritten. It
runs twice in fresh processes and compares numerical receipts, not patient
data. The receipt contains no raw states or curves. This is not a continuous
solver restore, a reproduction with the original MATLAB runtime, a treatment
simulation, or clinical validation. No external files are redistributed.

The optional `--paired-reference` uses that same captured literal frontier
for a matched no-input control, disabling only the oral and gastric
activation switches in the comparison arm. The two derived model files
must become byte-identical when those switches are restored. The receipt
counts sampled differences after a matching origin; it keeps only control
and scenario hashes, not the numerical curves. This is a joint contrast
of two switches in one fixed virtual model, not an estimate of an effect
of either switch in isolation, efficacy, or a clinical comparator.

For the local GIM paired-profile reference, the operator-selected Python
must be able to import exactly xlrd 2.0.1 without using user-site packages.
The helper's `--workbook-reader-check` only checks this interpreter dependency.
It opens no workbook and executes no model. The Rust execution route refuses
an unavailable reader with `gim-operator-workbook-reader-unavailable` and no
result. Its normal request-only preflight stays inert and takes no operator
paths. The dependency is not bundled or installed by this check.

The separate neutral Rust route `osp-gim-author-paired-12.4.5` accepts only
the sealed `simumonde-gim-author-paired-request-v1` case-4 with the
`matched-no-input` contrast. It uses six operator bindings (Python,
helper, runtime archive, model reference, workbook and author script),
which are not request data. The helper pins the complete private
numerical receipt before emitting only its digest, grids, and scope.
This route does not accept a personal profile or compare medications,
and does not establish a clinical effect, provenance equivalence with
MATLAB, or a supported use outside the fixed virtual reference.

### Local numerical summary of the authored virtual pair

With the same pinned runtime, model, workbook and author script, replace
`--paired-reference` with `--paired-numerical-summary` in
`run_gim_author_ogtt.py`. This is a separate opt-in JSON schema. The sealed
proof wire and its existing callers are unchanged.

Each simulated venous-plasma output has explicit units and signed event-minus-
control minima, maxima and final samples on the verified 0–350 minute grid.
The first minute wins a sampled tie. Separate positive and negative areas
use linear interpolation *between the sampled differences*, splitting
intervals at zero. The result is not a continuous extremum, a patient curve,
a treatment comparison, observed data, or clinical validation. No raw
trajectory is included. This path does not install or publish a model.

### Select a common window for a two-profile virtual comparison

In `run_gim_profile_events.py`, use `--numerical-summary-window 30 180`
with the same three pinned operator assets. It executes the same four
profile-by-event branches twice, then summarizes only the selected inclusive
interval within minutes 0–300. The full matched origin remains checked even
when it lies outside the summary window. It does not rerun or rebase a model
at the requested start. Each output includes the within-profile differences
and their difference across profiles, not a comparison of absolute baseline
levels. Values are synthetic model differences, not clinical effects or
observed trajectories. The default report and explicit proof wire are unchanged.
