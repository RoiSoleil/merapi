import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.ServiceLoader;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.jar.JarEntry;
import java.util.jar.JarOutputStream;
import javax.tools.DiagnosticCollector;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;

public class LombokLoaderCheck {
    private static final AtomicInteger RUNS = new AtomicInteger();
    private static JavaCompiler compiler;
    private static Path root;
    private static Path classes;

    static Path jar(Path jar, String service, String... names) throws Exception {
        try (JarOutputStream out = new JarOutputStream(Files.newOutputStream(jar))) {
            out.putNextEntry(new JarEntry("META-INF/services/javax.annotation.processing.Processor"));
            out.write(service.getBytes());
            for (String name : names) {
                out.putNextEntry(new JarEntry(name));
                out.write(Files.readAllBytes(classes.resolve(name)));
            }
        }
        return jar;
    }

    static String run(boolean discovered, Path... elements) throws Exception {
        Path out = Files.createDirectories(root.resolve("out" + RUNS.incrementAndGet()));
        Path source = Files.writeString(out.resolve("A.java"), "class A {}\n");
        String path = String.join(java.io.File.pathSeparator, List.of(elements).stream().map(Path::toString).toList());
        List<String> options = new ArrayList<>(List.of("-proc:full", "-d", out.toString(), "-cp",
                discovered ? path : out.toString()));
        if (!discovered) {
            options.addAll(List.of("-processorpath", path));
        }
        DiagnosticCollector<JavaFileObject> diagnostics = new DiagnosticCollector<>();
        try (StandardJavaFileManager files = compiler.getStandardFileManager(diagnostics, null, null)) {
            if (!compiler.getTask(null, files, diagnostics, options, null, files.getJavaFileObjects(source)).call()) {
                throw new AssertionError("failed: " + diagnostics.getDiagnostics());
            }
        }
        StringBuilder text = new StringBuilder();
        for (var diagnostic : diagnostics.getDiagnostics()) {
            String message = diagnostic.getMessage(Locale.ROOT);
            if (message.startsWith("spy ") || message.startsWith("lombok ")) {
                text.append(message).append('\n');
            }
        }
        return text.append(Files.exists(out.resolve("g/Generated.class"))).toString();
    }

    static String count(String text) {
        return text.replaceAll("(?s).*lombok (\\d+)\n.*", "$1");
    }

    static void expect(String label, Object expected, Object actual) {
        if (!expected.equals(actual)) {
            throw new AssertionError(label + ": expected " + expected + " but got " + actual);
        }
    }

    public static void main(String[] args) throws Exception {
        root = Path.of(args[0]);
        classes = Path.of(args[1]);
        for (JavaCompiler candidate : ServiceLoader.load(JavaCompiler.class)) {
            if (candidate.name().equals("merapi")) {
                compiler = candidate;
            }
        }
        String name = "lombok/launch/AnnotationProcessorHider";
        Path directory = Files.createDirectories(root.resolve("jars with space"));
        Path lombok = jar(directory.resolve("lombok.jar"), "lombok.launch.AnnotationProcessorHider$AnnotationProcessor",
                name + ".class", name + "$AnnotationProcessor.class");
        Path spies = Files.createDirectories(directory.resolve("spies"));
        Path services = Files.createDirectories(spies.resolve("META-INF/services"));
        Files.writeString(services.resolve("javax.annotation.processing.Processor"), "spy.Spy");
        Files.createDirectories(spies.resolve("spy"));
        Files.copy(classes.resolve("spy/Spy.class"), spies.resolve("spy/Spy.class"));
        for (boolean discovered : new boolean[] {true, false}) {
            for (Path[] path : new Path[][] {{lombok, spies}, {spies, lombok}}) {
                System.setProperty("merapi.processor-loaders", "off");
                String expected = run(discovered, path);
                expect("off", expected, run(discovered, path));
                expect("generated", true, expected.contains("spy ") && expected.endsWith("true"));
                System.setProperty("merapi.processor-loaders", "all");
                int before = Integer.parseInt(count(run(discovered, path)));
                String actual = run(discovered, path);
                expect("reused", before + 1, Integer.parseInt(count(actual)));
                expect("same", expected, actual.replaceAll("lombok \\d+\n", "lombok 1\n"));
                ExecutorService executor = Executors.newFixedThreadPool(4);
                try {
                    List<Future<String>> results = new ArrayList<>();
                    for (int i = 0; i < 12; i++) {
                        results.add(executor.submit(() -> run(discovered, path)));
                    }
                    for (Future<String> result : results) {
                        expect("parallel", expected, result.get().replaceAll("lombok \\d+\n", "lombok 1\n"));
                    }
                } finally {
                    executor.shutdown();
                }
            }
        }
        Path next = jar(directory.resolve("next.jar"), "lombok.launch.AnnotationProcessorHider$AnnotationProcessor",
                name + "$AnnotationProcessor.class", name + ".class");
        Files.delete(lombok);
        Files.move(next, lombok);
        expect("replaced", "1", count(run(true, lombok, spies)));
        expect("replaced again", "2", count(run(true, lombok, spies)));
        Files.delete(lombok);
        System.out.println("done");
    }
}
