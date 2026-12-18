import java.io.BufferedReader;
import java.io.IOException;
import java.io.StringReader;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.ServiceLoader;
import java.util.concurrent.CyclicBarrier;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Stream;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;

public final class ProbeBench {
    private static final Pattern TIMES = Pattern.compile("\\[merapi times\\](.*)");
    private static final Pattern PHASE = Pattern.compile(" (probe|total) ([0-9]+(?:\\.[0-9]+)?) ms");

    private ProbeBench() {
    }

    private static JavaCompiler merapi() {
        for (JavaCompiler compiler : ServiceLoader.load(JavaCompiler.class)) {
            if (compiler.name().equals("merapi")) {
                return compiler;
            }
        }
        throw new IllegalStateException("no merapi JavaCompiler");
    }

    private static Map<String, String> options(String[] args) {
        Map<String, String> values = new HashMap<>();
        for (int i = 0; i < args.length; i++) {
            String arg = args[i];
            if (!arg.startsWith("--")) {
                throw new IllegalArgumentException("unexpected argument: " + arg);
            }
            String key = arg.substring(2);
            String value = "true";
            int equals = key.indexOf('=');
            if (equals >= 0) {
                value = key.substring(equals + 1);
                key = key.substring(0, equals);
            } else if (i + 1 < args.length && !args[i + 1].startsWith("--")) {
                value = args[++i];
            }
            values.put(key, value);
        }
        return values;
    }

    private static String required(Map<String, String> options, String name) {
        String value = options.get(name);
        if (value == null || value.isEmpty()) {
            throw new IllegalArgumentException("missing --" + name);
        }
        return value;
    }

    private static boolean flag(Map<String, String> options, String name) {
        return Boolean.parseBoolean(options.getOrDefault(name, "false"));
    }

    private static void delete(Path dir) throws IOException {
        if (!Files.exists(dir)) {
            return;
        }
        try (Stream<Path> walk = Files.walk(dir)) {
            walk.sorted(Comparator.reverseOrder()).forEach(path -> {
                try {
                    Files.delete(path);
                } catch (IOException e) {
                    throw new java.io.UncheckedIOException(e);
                }
            });
        }
    }

    private record Sample(double probe, double total, double wall) {}

    private static String failure(String text) {
        return text.isEmpty() ? "compilation failed" : "compilation failed:\n" + text;
    }

    private static Sample compile(JavaCompiler compiler, Map<String, String> options, Path work,
            int round, int index, CyclicBarrier barrier) throws Exception {
        Path out = work.resolve("out-" + round + "-" + index);
        Path gen = work.resolve("gen-" + round + "-" + index);
        delete(out);
        delete(gen);
        Files.createDirectories(out);
        if (!flag(options, "gen-missing")) {
            Files.createDirectories(gen);
        }
        List<String> arguments = new ArrayList<>(List.of(
                "-d", out.toString(),
                "-classpath", required(options, "cp"),
                "-g",
                "-parameters",
                "-source", options.getOrDefault("source-version", "25"),
                "-target", options.getOrDefault("target-version", "25"),
                "-encoding", "UTF-8",
                "-s", gen.toString(),
                "-proc:full",
                "-XDuseUnsharedTable=true",
                "--times"));
        if (flag(options, "sourcepath")) {
            String sep = java.io.File.pathSeparator;
            arguments.add("-sourcepath");
            arguments.add(required(options, "src") + sep + gen);
        }
        Path source = Path.of(required(options, "file"));
        StringWriter writer = new StringWriter();
        long start = System.nanoTime();
        boolean ok;
        try (StandardJavaFileManager files = compiler.getStandardFileManager(null, Locale.ROOT,
                StandardCharsets.UTF_8)) {
            Iterable<? extends JavaFileObject> units = files.getJavaFileObjectsFromPaths(List.of(source));
            barrier.await();
            try {
                ok = compiler.getTask(writer, files, null, arguments, null, units).call();
            } catch (RuntimeException e) {
                throw new IllegalStateException(failure(writer.toString()), e);
            }
        }
        double wall = (System.nanoTime() - start) / 1e6;
        if (!ok) {
            throw new IllegalStateException(failure(writer.toString()));
        }
        String text = writer.toString();
        Double probe = null;
        Double total = null;
        try (BufferedReader lines = new BufferedReader(new StringReader(text))) {
            for (String line; (line = lines.readLine()) != null;) {
                Matcher times = TIMES.matcher(line);
                if (!times.find()) {
                    continue;
                }
                Matcher phase = PHASE.matcher(times.group(1));
                while (phase.find()) {
                    double value = Double.parseDouble(phase.group(2));
                    if (phase.group(1).equals("probe")) {
                        probe = value;
                    } else {
                        total = value;
                    }
                }
            }
        }
        if (probe == null || total == null) {
            throw new IllegalStateException("missing times line: " + text);
        }
        return new Sample(probe, total, wall);
    }

    private static double percentile(List<Double> values, double percentile) {
        List<Double> sorted = new ArrayList<>(values);
        sorted.sort(Double::compare);
        int index = (int) Math.ceil(percentile * sorted.size()) - 1;
        return sorted.get(Math.max(0, Math.min(sorted.size() - 1, index)));
    }

    private static double median(List<Double> values) {
        List<Double> sorted = new ArrayList<>(values);
        sorted.sort(Double::compare);
        int middle = sorted.size() / 2;
        if (sorted.size() % 2 == 0) {
            return (sorted.get(middle - 1) + sorted.get(middle)) / 2.0;
        }
        return sorted.get(middle);
    }

    private static String format(double value) {
        return String.format(Locale.ROOT, "%.1f", value);
    }

    public static void main(String[] argv) throws Exception {
        Map<String, String> options = options(argv);
        int rounds = Integer.parseInt(options.getOrDefault("rounds", "5"));
        int warmup = Integer.parseInt(options.getOrDefault("warmup", "1"));
        int threads = Integer.parseInt(options.getOrDefault("threads", "1"));
        Path work = Path.of(required(options, "work"));
        Files.createDirectories(work);
        JavaCompiler compiler = merapi();
        ExecutorService pool = Executors.newFixedThreadPool(threads);
        List<Sample> samples = new ArrayList<>();
        try {
            for (int round = 0; round < rounds; round++) {
                CyclicBarrier barrier = new CyclicBarrier(threads);
                List<Future<Sample>> futures = new ArrayList<>();
                for (int index = 0; index < threads; index++) {
                    int job = index;
                    int current = round;
                    futures.add(pool.submit(() -> compile(compiler, options, work, current, job, barrier)));
                }
                List<Sample> wave = new ArrayList<>();
                for (Future<Sample> future : futures) {
                    wave.add(future.get());
                }
                if (round >= warmup) {
                    samples.addAll(wave);
                }
            }
        } finally {
            pool.shutdownNow();
        }
        List<Double> probes = samples.stream().map(Sample::probe).toList();
        List<Double> totals = samples.stream().map(Sample::total).toList();
        List<Double> walls = samples.stream().map(Sample::wall).toList();
        double probeMedian = median(probes);
        double probeP90 = percentile(probes, 0.9);
        double totalMedian = median(totals);
        double totalP90 = percentile(totals, 0.9);
        double wallMedian = median(walls);
        System.out.printf(Locale.ROOT,
                "sourcepath=%s threads=%d samples=%d probe_median=%s probe_p90=%s total_median=%s total_p90=%s wall_median=%s%n",
                flag(options, "sourcepath"), threads, samples.size(), format(probeMedian), format(probeP90),
                format(totalMedian), format(totalP90), format(wallMedian));
    }
}
