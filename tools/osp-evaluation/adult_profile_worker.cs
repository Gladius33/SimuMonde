// An input-authored fictional adult physiology generator. No patient
// records, disease, treatment, clinical model file, or study predictions.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using PKSim.Core.Snapshots;
using PKSim.R.Domain;

static class Program
{
    const string DatabasePin = "aec61433ddddf39ec5c832bda90a6977a25ea5427e77edc08f2d97a751fe1469";
    const string ReferencePin = "9c2d589dfd85b0f7b07282926d2a594456f0323163c5aee50229778c54378567";
    const string Schema = "simumonde-osp-fictional-adult-profile-v1";

    record Profile(string Sex, int Age, int HeightCm, int WeightKg, int Seed);
    static int ReadInt(string row, string label, int min, int max)
    {
        if (!row.StartsWith(label + "\t", StringComparison.Ordinal))
            throw new InvalidDataException();
        var input = row.AsSpan(label.Length + 1);
        if (input.Length is < 1 or > 9 || input[0] == '0' ||
            !int.TryParse(input, NumberStyles.None, CultureInfo.InvariantCulture, out int x) ||
            x < min || x > max || !input.SequenceEqual(x.ToString(CultureInfo.InvariantCulture)))
            throw new InvalidDataException();
        return x;
    }

    static Profile Input()
    {
        using var stdin = Console.OpenStandardInput();
        var bytes = new byte[257];
        int n = 0;
        while (n < bytes.Length)
        {
            int read = stdin.Read(bytes, n, bytes.Length - n);
            if (read == 0) break;
            n += read;
        }
        if (n is 0 or > 256 || bytes.Take(n).Any(b => b > 127 || (b < 32 && b != 9 && b != 10)))
            throw new InvalidDataException();
        string[] rows = Encoding.ASCII.GetString(bytes, 0, n).Split('\n');
        if (rows.Length != 7 || rows[0] != Schema || rows[^1] != "")
            throw new InvalidDataException();
        var sex = rows[1] switch { "sex-model\tmale" => "MALE", "sex-model\tfemale" => "FEMALE", _ => "" };
        if (sex.Length == 0) throw new InvalidDataException();
        return new Profile(sex, ReadInt(rows[2],"age-years",18,65), ReadInt(rows[3],"height-cm",145,205),
            ReadInt(rows[4],"weight-kg",45,125), ReadInt(rows[5],"seed",1,999999999));
    }

    static int Scale(string word)
    {
        if (word.Length is < 1 or > 4 ||
            !int.TryParse(word, NumberStyles.None, CultureInfo.InvariantCulture, out int x) ||
            x is < 0 or > 1000 || word != x.ToString(CultureInfo.InvariantCulture))
            throw new InvalidDataException();
        return x;
    }

    static int Main(string[] args)
    {
        bool project = args.Length == 2 && args[0] is "--check-known-pkml-projection" or "--run-known-pkml-projection";
        bool compare = args.Length == 4 && args[0] == "--compare-known-pkml-input";
        if ((args.Length != 0 && !project && !compare) || Environment.Version.Major != 8) return 2;
        try
        {
            var profile = Input();
            int first = compare ? Scale(args[2]) : -1;
            int second = compare ? Scale(args[3]) : -1;
            if (compare && first == second) return 2;
            string reference = "";
            if (project || compare) {
                reference = Path.GetFullPath(args[1]);
                using var file = File.OpenRead(reference);
                if (file.Length != 9098514 ||
                    Convert.ToHexString(SHA256.HashData(file)).ToLowerInvariant() != ReferencePin)
                    return 2;
            }
            var lib = AppContext.BaseDirectory;
            using (var file = File.OpenRead(Path.Combine(lib,"PKSimDB.sqlite")))
                if (file.Length != 30658560 ||
                    Convert.ToHexString(SHA256.HashData(file)).ToLowerInvariant() != DatabasePin)
                    return 2;
            AssemblyLoadContext.Default.Resolving += (ctx, name) =>
            {
                var location = Path.Combine(lib,name.Name+".dll");
                return File.Exists(location) ? ctx.LoadFromAssemblyPath(location) : null;
            };
            var standard = Console.Out;
            using var diagnostics = new StringWriter(CultureInfo.InvariantCulture);
            Console.SetOut(diagnostics);
            string result;
            try { result = Generate(lib, profile, reference, project && args[0] == "--run-known-pkml-projection", first, second); }
            finally { Console.SetOut(standard); }
            if (!diagnostics.ToString().Contains("Initializing PK-Sim 12.3.173", StringComparison.Ordinal)
                || result.Length > 8192) return 2;
            Console.WriteLine(result);
            return 0;
        }
        catch (Exception)
        {
            Console.Error.WriteLine("fictional-adult-physiology-refused");
            return 2;
        }
    }

    sealed record Row(string path, double value, string unit);

    static Row[] Inventory(IEnumerable<ParameterValueWithUnit> rows, int count)
    {
        var result = rows.Select(x => new Row(x.ParameterPath, x.Value, x.Unit ?? ""))
            .OrderBy(x => x.path, StringComparer.Ordinal).ToArray();
        if (result.Length != count || result.Select(x=>x.path).Distinct(StringComparer.Ordinal).Count() != count
            || result.Any(x => !double.IsFinite(x.value) || string.IsNullOrEmpty(x.path)))
            throw new InvalidDataException();
        return result;
    }

    static string Hash<T>(T manifest) => Convert.ToHexString(
        SHA256.HashData(JsonSerializer.SerializeToUtf8Bytes(manifest))).ToLowerInvariant();

    [MethodImpl(MethodImplOptions.NoInlining)]
    static string Generate(string lib, Profile profile, string reference, bool execute, int first, int second)
    {
        OSPSuite.R.Api.InitializeOnce(new OSPSuite.R.ApiConfig {
            DimensionFilePath = Path.Combine(lib, "OSPSuite.Dimensions.xml"),
            PKParametersFilePath = Path.Combine(lib, "OSPSuite.PKParameters.xml"),
        });
        PKSim.R.Api.InitializeOnce();
        var values = PKSim.R.Api.GetIndividualFactory().CreateIndividual(new IndividualCharacteristics {
            Species = "Human", Population = "European_ICRP_2002", Gender = profile.Sex, Seed = profile.Seed,
            Age = new Parameter { Value = profile.Age, Unit = "year(s)" },
            Height = new Parameter { Value = profile.HeightCm, Unit = "cm" },
            Weight = new Parameter { Value = profile.WeightKg, Unit = "kg" },
            GestationalAge = new Parameter { Value = 40, Unit = "week(s)" },
        });
        if (values.Seed != profile.Seed) throw new InvalidDataException();
        var distributed = Inventory(values.DistributedParameters, 96);
        var derived = Inventory(values.DerivedParameters, 53);
        if (distributed.Select(x => x.path).Intersect(derived.Select(x => x.path), StringComparer.Ordinal).Any())
            throw new InvalidDataException();
        if (first >= 0)
            return CompareReferenceInput(reference,distributed,derived,profile,first,second);
        if (reference.Length != 0)
            return execute ? RunProjection(reference, distributed, derived, profile) : CheckProjection(reference, distributed, derived);
        object observe(string path, string unit)
        {
            var fromDistributed = distributed.SingleOrDefault(x => x.path == path);
            Row record = fromDistributed ?? derived.Single(x => x.path == path);
            if (record.unit != unit || record.value <= 0.0) throw new InvalidDataException();
            return new { value = record.value, unit, category = fromDistributed != null ? "distributed" : "derived" };
        }
        return JsonSerializer.Serialize(new {
            schema = Schema,
            database_sha256 = DatabasePin, vendor = "PK-Sim-12.3.173",
            distributed_count = distributed.Length, derived_count = derived.Length,
            distributed_topology = Hash(distributed.Select(x => new{x.path,x.unit})),
            derived_topology = Hash(derived.Select(x => new{x.path,x.unit})),
            distributed_values = Hash(distributed),
            derived_values = Hash(derived),
            seed = values.Seed,
            age = observe("Organism|Age", "year(s)"),
            height = observe("Organism|Height", "dm"),
            weight = observe("Organism|Weight", "kg"),
            liver_volume = observe("Organism|Liver|Volume", "l"),
            models_run = 0, treatment = false, disease = false,
        });
    }
    static OSPSuite.R.Domain.Simulation ResolveProjection(string fixture, Row[] distributed)
    {
        if (distributed.Any(x => !x.path.StartsWith("Organism|", StringComparison.Ordinal)
                || x.path.Contains('*')))
            throw new InvalidDataException();
        var model = OSPSuite.R.Api.GetSimulationPersister().LoadSimulation(fixture, false);
        var task = OSPSuite.R.Api.GetContainerTask();
        foreach (var row in distributed)
        {
            if (task.AllParametersMatching(model,row.path).Length != 1
                || task.IsExplicitFormulaByPath(model,row.path,true)
                || (task.BaseUnitNameByPath(model,row.path,true) ?? "") != row.unit
                || !double.IsFinite(task.GetValueByPath(model,row.path,true)))
                throw new InvalidDataException();
        }
        return model;
    }

    static string CheckProjection(string reference, Row[] distributed, Row[] derived)
    {
        _ = ResolveProjection(reference, distributed);
        return JsonSerializer.Serialize(new {
            schema = "simumonde-known-pkml-adult-projection-preflight-v1",
            reference_sha256 = ReferencePin, database_sha256 = DatabasePin,
            matched_source_parameters = distributed.Length, ignored_derived_parameters = derived.Length,
            unit_conversions = 0, explicit_formulas_written = 0, parameters_written = 0, models_run = 0,
            source_values_sha256 = Hash(distributed),
            disease = false, treatment_inferred = false,
        });
    }

    static readonly string[] OutputPaths = {
        "Organism|PeripheralVenousBlood|Aciclovir|Plasma (Peripheral Venous Blood)",
        "Organism|VenousBlood|Plasma|Aciclovir|Plasma Unbound",
    };
    const string StockNumericalTrace = "1febe33263c7b4948bf136599d205d14d1b7b2c83ed8d484e7889d919ae2dd17";

    static (float[] minutes, float[][] values) Solve(OSPSuite.R.Domain.Simulation model)
    {
        var result = OSPSuite.R.Api.GetSimulationRunner().Run(new OSPSuite.R.Services.SimulationRunArgs {
            Simulation = model,
            SimulationRunOptions = new OSPSuite.R.Domain.SimulationRunOptions {
                NumberOfCoresToUse = 1, ShowProgress = false, AutoReduceTolerances = false,
            },
        });
        var ids = result.AllIndividualIds().ToArray();
        if (ids.Length != 1 || !result.AllQuantityPaths().OrderBy(x=>x,StringComparer.Ordinal).SequenceEqual(OutputPaths))
            throw new InvalidDataException();
        var minutes = result.Time.Values;
        var values = OutputPaths.Select(path => result.AllValuesFor(path,ids)).ToArray();
        if (minutes.Length != 491 || minutes[0] != 0 || minutes[^1] != 1440 ||
            minutes.Any(x => !float.IsFinite(x)) ||
            minutes.Zip(minutes.Skip(1)).Any(x => x.First >= x.Second) ||
            values.Any(a => a.Length != minutes.Length || a.Any(x => !float.IsFinite(x) || x < 0)))
            throw new InvalidDataException();
        return (minutes, values);
    }

    static int ApplyAnatomy(OSPSuite.R.Domain.Simulation adjusted, Row[] distributed, Row[] derived)
    {
        var task = OSPSuite.R.Api.GetContainerTask();
        foreach (var row in derived)
            if (task.AllParametersMatching(adjusted,row.path).Length != 1)
                throw new InvalidDataException();
        var formulaStatus = derived.Select(x=>task.IsExplicitFormulaByPath(adjusted,x.path,true)).ToArray();
        int updated = 0;
        foreach (var row in distributed)
        {
            task.SetValueByPath(adjusted,row.path,row.value,true);
            if (BitConverter.DoubleToInt64Bits(task.GetValueByPath(adjusted,row.path,true)) !=
                BitConverter.DoubleToInt64Bits(row.value) ||
                task.IsExplicitFormulaByPath(adjusted,row.path,true))
                throw new InvalidDataException();
            updated++;
        }
        if (!formulaStatus.SequenceEqual(derived.Select(x=>task.IsExplicitFormulaByPath(adjusted,x.path,true))))
            throw new InvalidDataException();
        return updated;
    }

    static string RunProjection(string reference, Row[] distributed, Row[] derived, Profile profile)
    {
        var stock = ResolveProjection(reference, distributed);
        var adjusted = ResolveProjection(reference, distributed);
        int updated = ApplyAnatomy(adjusted,distributed,derived);
        var baseline = Solve(stock);
        var candidate = Solve(adjusted);
        if (!baseline.minutes.SequenceEqual(candidate.minutes))
            throw new InvalidDataException();
        var baseHash = Hash(new {baseline.minutes, baseline.values});
        if (baseHash != StockNumericalTrace)
            throw new InvalidDataException();
        var comparison = baseline.values.Zip(candidate.values)
            .Select(x=>x.First.Zip(x.Second).Count(pair=>pair.First != pair.Second))
            .ToArray();
        return JsonSerializer.Serialize(new {
            schema = "simumonde-known-pkml-adult-projection-run-v1",
            reference_sha256 = ReferencePin, database_sha256 = DatabasePin,
            profile = new {sex = profile.Sex.ToLowerInvariant(), age = profile.Age,
                height_cm = profile.HeightCm, weight_kg = profile.WeightKg, seed = profile.Seed},
            source_values_sha256 = Hash(distributed), parameters_written = updated,
            derived_formula_statuses_retained = derived.Length, explicit_formulas_written = 0,
            unit_conversions = 0, models_run = 2,
            time_points = baseline.minutes.Length, observers = baseline.values.Length,
            baseline_trace_sha256 = baseHash,
            projected_trace_sha256 = Hash(new {candidate.minutes,candidate.values}),
            changed_sample_counts = comparison,
            disease = false, treatment_inferred = false,
        });
    }

    // Frozen source route/timetable, changed only by a unitless fixture input scale.
    const string ProtocolBase = "Events|IV 250mg 10min|No formulation|Application_1|ProtocolSchemaItem|";

    static double VerifiedProtocolNumber(OSPSuite.R.Domain.Simulation model, string name, string unit)
    {
        var task = OSPSuite.R.Api.GetContainerTask();
        string path = ProtocolBase + name;
        if (task.AllParametersMatching(model,path).Length != 1
            || task.IsExplicitFormulaByPath(model,path,true)
            || task.BaseUnitNameByPath(model,path,true) != unit)
            throw new InvalidDataException();
        var value = task.GetValueByPath(model,path,true);
        return double.IsFinite(value) && value >= 0 ? value : throw new InvalidDataException();
    }

    static (double original, double start, double span) Protocol(OSPSuite.R.Domain.Simulation model)
        => (VerifiedProtocolNumber(model,"Dose","kg"),
            VerifiedProtocolNumber(model,"Start time","min"),
            VerifiedProtocolNumber(model,"Infusion time","min"));

    static (float[] minutes, float[][] values) ScaleAndSolve(OSPSuite.R.Domain.Simulation model,
        (double original, double start, double span) expected, int scale)
    {
        if (Protocol(model) != expected || expected.original <= 0 || expected.span <= 0)
            throw new InvalidDataException();
        var task = OSPSuite.R.Api.GetContainerTask();
        double replacement = expected.original * (scale/1000.0);
        task.SetValueByPath(model,ProtocolBase+"Dose",replacement,true);
        if (Protocol(model) != (replacement,expected.start,expected.span))
            throw new InvalidDataException();
        var result = Solve(model);
        if (Protocol(model) != (replacement,expected.start,expected.span)
            || (scale == 0) != result.values.All(series=>series.All(x=>x==0)))
            throw new InvalidDataException();
        return result;
    }

    static string CompareReferenceInput(string reference, Row[] distributed, Row[] derived,
        Profile profile, int first, int second)
    {
        var stock = ResolveProjection(reference, distributed);
        var left = ResolveProjection(reference, distributed);
        var right = ResolveProjection(reference, distributed);
        int appliedA = ApplyAnatomy(left,distributed,derived);
        int appliedB = ApplyAnatomy(right,distributed,derived);
        var protocol = Protocol(stock);
        var baseline = Solve(stock);
        var a = ScaleAndSolve(left,protocol,first);
        var b = ScaleAndSolve(right,protocol,second);
        var stockHash = Hash(new {baseline.minutes, baseline.values});
        if (stockHash != StockNumericalTrace || Protocol(stock) != protocol ||
            !baseline.minutes.SequenceEqual(a.minutes) || !a.minutes.SequenceEqual(b.minutes))
            throw new InvalidDataException();
        var comparisons = a.values.Zip(b.values).Select(x=>new {
            a_less = x.First.Zip(x.Second).Count(pair=>pair.First < pair.Second),
            a_more = x.First.Zip(x.Second).Count(pair=>pair.First > pair.Second),
        }).ToArray();
        if (comparisons.Any(x=>x.a_less+x.a_more==0))
            throw new InvalidDataException();
        return JsonSerializer.Serialize(new {
            schema = "simumonde-known-pkml-paired-input-run-v1",
            reference_sha256 = ReferencePin, database_sha256 = DatabasePin,
            profile = new {sex = profile.Sex.ToLowerInvariant(), age = profile.Age,
                height_cm = profile.HeightCm, weight_kg = profile.WeightKg, seed = profile.Seed},
            source_values_sha256 = Hash(distributed),
            fraction_a_permille = first, fraction_b_permille = second,
            parameters_written_a = appliedA, parameters_written_b = appliedB,
            derived_formula_statuses_retained_each = derived.Length,
            explicit_formulas_written = 0, unit_conversions = 0, fixed_protocol_time = true,
            models_run = 3, time_points = baseline.minutes.Length, observers = baseline.values.Length,
            baseline_trace_sha256 = stockHash,
            trace_a_sha256 = Hash(new {a.minutes,a.values}),
            trace_b_sha256 = Hash(new {b.minutes,b.values}),
            zero_a = first == 0, zero_b = second == 0, comparisons,
            disease = false, treatment_inferred = false,
        });
    }

}
