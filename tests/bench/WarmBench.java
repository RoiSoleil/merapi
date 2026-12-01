import java.io.IOException;
import java.io.UncheckedIOException;
import java.lang.management.ManagementFactory;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.stream.Stream;
import javax.tools.DiagnosticCollector;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;
import javax.tools.ToolProvider;

public final class WarmBench {
    private WarmBench() {
    }

    private static JavaCompiler compiler(String kind) throws ReflectiveOperationException {
        if (kind.equals("javac")) {
            return ToolProvider.getSystemJavaCompiler();
        }
        return (JavaCompiler) Class.forName("org.merapi.api.MerapiCompiler").getConstructor().newInstance();
    }

    private static void delete(Path dir) throws IOException {
        if (!Files.exists(dir)) {
            return;
        }
        try (Stream<Path> walk = Files.walk(dir)) {
            walk.sorted(Comparator.reverseOrder()).forEach(p -> {
                try {
                    Files.delete(p);
                } catch (IOException e) {
                    throw new UncheckedIOException(e);
                }
            });
        }
    }

    private static List<String> expand(List<String> args) throws IOException {
        List<String> out = new ArrayList<>();
        for (String arg : args) {
            if (arg.startsWith("@")) {
                for (String line : Files.readAllLines(Path.of(arg.substring(1)), StandardCharsets.UTF_8)) {
                    String value = line.strip();
                    if (value.length() >= 2 && value.startsWith("\"") && value.endsWith("\"")) {
                        value = value.substring(1, value.length() - 1);
                    }
                    if (!value.isEmpty()) {
                        out.add(value);
                    }
                }
            } else {
                out.add(arg);
            }
        }
        return out;
    }

    private static long processCpuNanos() {
        return ((com.sun.management.OperatingSystemMXBean) ManagementFactory.getOperatingSystemMXBean())
                .getProcessCpuTime();
    }

    public static void main(String[] argv) throws Exception {
        String kind = argv[0];
        int iterations = Integer.parseInt(argv[1]);
        int warmup = Integer.parseInt(argv[2]);
        Path output = Path.of(argv[3]);
        List<String> rest = expand(Arrays.asList(argv).subList(4, argv.length));
        List<String> options = new ArrayList<>();
        List<String> files = new ArrayList<>();
        for (String arg : rest) {
            if (arg.endsWith(".java") && !arg.startsWith("-")) {
                files.add(arg);
            } else {
                options.add(arg);
            }
        }
        JavaCompiler compiler = compiler(kind);
        long[] wall = new long[iterations];
        long[] cpu = new long[iterations];
        for (int i = 0; i < iterations; i++) {
            delete(output);
            Files.createDirectories(output);
            List<String> taskOptions = new ArrayList<>(options);
            taskOptions.add("-d");
            taskOptions.add(output.toString());
            DiagnosticCollector<JavaFileObject> diagnostics = new DiagnosticCollector<>();
            long cpu0 = processCpuNanos();
            long t0 = System.nanoTime();
            boolean ok;
            try (StandardJavaFileManager fm = compiler.getStandardFileManager(diagnostics, Locale.ROOT,
                    StandardCharsets.UTF_8)) {
                Iterable<? extends JavaFileObject> units = fm.getJavaFileObjectsFromStrings(files);
                ok = compiler.getTask(null, fm, diagnostics, taskOptions, null, units).call();
            }
            wall[i] = System.nanoTime() - t0;
            cpu[i] = processCpuNanos() - cpu0;
            if (!ok) {
                diagnostics.getDiagnostics().stream()
                        .filter(d -> d.getKind() == javax.tools.Diagnostic.Kind.ERROR)
                        .limit(10)
                        .forEach(d -> System.err.println(d));
                System.err.println(kind + ": compilation failed");
                System.exit(1);
            }
            System.err.printf(Locale.ROOT, "%s iteration %d: %.0f ms wall, %.0f ms cpu%n", kind, i,
                    wall[i] / 1e6, cpu[i] / 1e6);
        }
        int best = warmup;
        for (int i = warmup; i < iterations; i++) {
            if (wall[i] < wall[best]) {
                best = i;
            }
        }
        long[] kept = Arrays.copyOfRange(wall, warmup, iterations);
        Arrays.sort(kept);
        System.out.printf(Locale.ROOT, "first=%.0f best=%.0f median=%.0f cpu=%.0f%n", wall[0] / 1e6,
                wall[best] / 1e6, kept[kept.length / 2] / 1e6, cpu[best] / 1e6);
    }
}
