// An unchanged, exact upstream numerical reference. Never load client PKML.
using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using OSPSuite.R;
using OSPSuite.R.Domain;
using OSPSuite.R.Services;
using OSPSuite.Core.Serialization.SimModel.Services;

static class Program
{
    const string ExpectedSha = "9c2d589dfd85b0f7b07282926d2a594456f0323163c5aee50229778c54378567";
    const int ExpectedSize = 9098514;
    const int SampleCount = 491;
    static readonly string[] OutputPaths = {
        "Organism|PeripheralVenousBlood|Aciclovir|Plasma (Peripheral Venous Blood)",
        "Organism|VenousBlood|Plasma|Aciclovir|Plasma Unbound",
    };

    static int Main(string[] args)
    {
        if (args.Length != 3 || Environment.Version.Major != 8)
            return 2;
        try
        {
            string lib = Path.GetFullPath(args[0]);
            string model = Path.GetFullPath(args[1]);
            string work = Path.GetFullPath(args[2]);
            using(var file = File.OpenRead(model))
            {
                if (file.Length != ExpectedSize ||
                    Convert.ToHexString(SHA256.HashData(file)).ToLowerInvariant() != ExpectedSha)
                    return 2;
            }
            AssemblyLoadContext.Default.Resolving += (ctx, name) =>
            {
                var location = Path.Combine(lib, name.Name + ".dll");
                return File.Exists(location) ? ctx.LoadFromAssemblyPath(location) : null;
            };
            Execute(lib, model, work);
            return 0;
        }
        catch (Exception)
        {
            // Fixed error surface. No model contents, local paths or diagnostics.
            Console.Error.WriteLine("managed-pkml-reference-refused");
            return 2;
        }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void Execute(string lib, string model, string work)
    {
        Api.InitializeOnce(new ApiConfig {
            DimensionFilePath = Path.Combine(lib, "OSPSuite.Dimensions.xml"),
            PKParametersFilePath = Path.Combine(lib, "OSPSuite.PKParameters.xml"),
        });
        // A fresh process owns only the pinned model: preserve exported identifiers.
        var simulation = Api.GetSimulationPersister().LoadSimulation(model, false);
        var results = Api.GetSimulationRunner().Run(new SimulationRunArgs {
            Simulation = simulation,
            SimulationRunOptions = new SimulationRunOptions {
                NumberOfCoresToUse = 1, ShowProgress = false, AutoReduceTolerances = false,
            },
        });
        var time = results.Time.Values;
        var ids = results.AllIndividualIds().ToArray();
        var paths = results.AllQuantityPaths();
        if (ids.Length != 1 || paths.Count != OutputPaths.Length
            || !paths.OrderBy(x => x, StringComparer.Ordinal).SequenceEqual(OutputPaths)
            || time.Length != SampleCount || time[0] != 0 || time[^1] != 1440)
            throw new InvalidDataException();
        for (int i = 0; i < time.Length; i++)
            if (!float.IsFinite(time[i]) || (i > 0 && time[i] <= time[i - 1]))
                throw new InvalidDataException();
        var values = OutputPaths.Select(path => results.AllValuesFor(path, ids)).ToArray();
        if (values.Any(series => series.Length != SampleCount ||
            series.Any(value => !float.IsFinite(value) || value < 0)))
            throw new InvalidDataException();
        var exporter = Api.Container.Resolve<ISimModelExporter>();
        var xml = exporter.ExportSimModelXml(simulation, SimModelExportMode.Optimized, OutputPaths);
        if (xml.Length is <= 0 or > 5_000_000)
            throw new InvalidDataException();
        var payload = JsonSerializer.SerializeToUtf8Bytes(new { minutes = time, values });
        if (payload.Length > 65_536)
            throw new InvalidDataException();
        using (var translated = new FileStream(Path.Combine(work, "translated.xml"), FileMode.CreateNew))
        using (var text = new StreamWriter(translated, new UTF8Encoding(false)))
            text.Write(xml);
        using var output = new FileStream(Path.Combine(work, "managed.json"), FileMode.CreateNew);
        output.Write(payload);
    }
}
