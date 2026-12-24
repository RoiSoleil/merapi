import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.FileTime;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.ServiceLoader;
import java.util.TreeMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.atomic.AtomicInteger;
import javax.tools.DiagnosticCollector;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileObject;
import javax.tools.ToolProvider;

public class AnnotatedCheck {
    private static final FileTime OLD = FileTime.fromMillis(1_000_000_000_000L);
    private static final AtomicInteger RUNS = new AtomicInteger();
    private static final String PROCESSOR = """
            package pr;
            import java.io.*;
            import java.util.*;
            import javax.annotation.processing.*;
            import javax.lang.model.SourceVersion;
            import javax.lang.model.element.*;
            import javax.tools.*;
            @SupportedAnnotationTypes("t.%1$s")
            public class %1$sProcessor extends AbstractProcessor {
                private final StringBuilder all = new StringBuilder();
                private static final List<String> COUNTED = new ArrayList<>();
                public SourceVersion getSupportedSourceVersion() { return SourceVersion.latestSupported(); }
                public boolean process(Set<? extends TypeElement> types, RoundEnvironment round) {
                    if (round.getClass().getName().contains("AnnotatedRoots")) {
                        System.setProperty("annotated.rounds", "seen");
                    }
                    Filer filer = processingEnv.getFiler();
                    try {
                        for (TypeElement type : types) {
                            for (Element e : round.getElementsAnnotatedWith(type)) {
                                all.append(e).append(((TypeElement) e).getSuperclass()).append('\\n');
                                processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE, "%1$s " + e, e);
                                try (Writer w = filer.createSourceFile(e + "%1$s", e).openWriter()) {
                                    w.write("package m; class " + e.getSimpleName() + "%1$s { }");
                                }
                            }
                        }
                        if (round.processingOver()) {
                            String name = "META-INF/services/x.Svc%1$s", old = "";
                            filer.getResource(StandardLocation.CLASS_OUTPUT, "", "read.txt").getCharContent(true);
                            try {
                                old = filer.getResource(StandardLocation.CLASS_OUTPUT, "", name)
                                        .getCharContent(true).toString();
                            } catch (IOException e) {
                            }
                            try (Writer w = filer.createResource(StandardLocation.CLASS_OUTPUT, "", name).openWriter()) {
                                w.write(old + all);
                            }
                        }
                    } catch (IOException e) {
                        throw new UncheckedIOException(e);
                    }
                    return false;
                }
            }
            """;

    private static JavaCompiler compiler;
    private static Path root;
    private static Path annotations;
    private static Path processors;

    static Path write(Path path, String text) throws Exception {
        Files.createDirectories(path.getParent());
        return Files.writeString(path, text);
    }

    static Path system(String to, Path... sources) throws Exception {
        List<String> arguments = new ArrayList<>(List.of("-proc:none", "-d", root.resolve(to).toString()));
        for (Path source : sources) {
            arguments.add(source.toString());
        }
        if (ToolProvider.getSystemJavaCompiler().run(null, null, null, arguments.toArray(new String[0])) != 0) {
            throw new AssertionError(to);
        }
        return root.resolve(to);
    }

    static String run(Path module, boolean annotated) throws Exception {
        Path out = root.resolve("out" + RUNS.incrementAndGet());
        Files.createDirectories(out.resolve("kept"));
        for (String name : new String[] {"read.txt", "META-INF/services/x.SvcReg", "META-INF/services/x.SvcInh"}) {
            Files.setLastModifiedTime(write(out.resolve(name), "user.Manual\n"), OLD);
        }
        List<String> options = new ArrayList<>(List.of("-d", out.toString(), "-proc:full", "-Xlint:all",
                "-cp", annotations.toString(), "-processorpath", processors.toString()));
        if (annotated) {
            options.add("-XDmerapi.processing=annotated");
        }
        DiagnosticCollector<JavaFileObject> diagnostics = new DiagnosticCollector<>();
        StringBuilder text = new StringBuilder();
        try (var files = compiler.getStandardFileManager(diagnostics, null, null); var walk = Files.walk(module)) {
            List<Path> sources = walk.filter(Files::isRegularFile).sorted().toList();
            text.append(compiler.getTask(null, files, diagnostics, options, null,
                    files.getJavaFileObjectsFromPaths(sources)).call()).append('\n');
        }
        for (var d : diagnostics.getDiagnostics()) {
            text.append(d.getKind()).append(' ').append(d.getCode()).append(' ').append(d.getPosition()).append(' ')
                    .append(d.getSource() == null ? "" : d.getSource().getName()).append(' ')
                    .append(d.getMessage(Locale.ROOT)).append('\n');
        }
        try (var walk = Files.walk(out)) {
            for (Path path : walk.sorted().toList()) {
                boolean file = Files.isRegularFile(path);
                text.append(out.relativize(path)).append(' ')
                        .append(file ? HexFormat.of().formatHex(Files.readAllBytes(path)) : "directory")
                        .append(file && Files.getLastModifiedTime(path).equals(OLD) ? " old\n" : "\n");
            }
        }
        return text.toString().replace(out.toString(), "OUT");
    }

    static void same(String label, String expected, String actual) {
        if (!expected.equals(actual)) {
            throw new AssertionError(label + "\nexpected\n" + expected + "\nactual\n" + actual);
        }
    }

    public static void main(String[] args) throws Exception {
        root = Path.of(args[0]);
        for (JavaCompiler c : ServiceLoader.load(JavaCompiler.class)) {
            if (c.name().equals("merapi")) {
                compiler = c;
            }
        }
        annotations = system("annotations",
                write(root.resolve("ann/t/Reg.java"), "package t; public @interface Reg { }"),
                write(root.resolve("ann/t/Inh.java"),
                        "package t; @java.lang.annotation.Inherited public @interface Inh { }"),
                write(root.resolve("ann/t/Base.java"), "package t; @Inh public class Base { }"));
        processors = system("processors",
                write(root.resolve("proc/pr/RegProcessor.java"), PROCESSOR.formatted("Reg")),
                write(root.resolve("proc/pr/InhProcessor.java"), PROCESSOR.formatted("Inh")));
        write(processors.resolve("META-INF/services/javax.annotation.processing.Processor"),
                "pr.RegProcessor\npr.InhProcessor\n");
        Map<Path, String> expected = new TreeMap<>();
        Map<String, String> modules = Map.of(
                "plain", "class Extra { }",
                "binary", "class Extra extends t.Base { }",
                "body", "class Extra { int f() { return \"s\"; } }",
                "warned", "class Extra { String s = \"\"\"\n  a \n\t b\n  \"\"\"; Aux a; } class Aux2 { }",
                "auxiliary", "class Extra { Aux a; }");
        for (var module : modules.entrySet()) {
            Path directory = root.resolve("modules").resolve(module.getKey());
            write(directory.resolve("m/One.java"), "package m; @t.Reg class One extends Two { }");
            write(directory.resolve("m/Two.java"), "package m; @t.Inh class Two { F3 f; }");
            write(directory.resolve("m/Three.java"), "package m; class Three { } class Aux { }");
            for (int i = 0; i < 20; i++) {
                write(directory.resolve("m/F" + i + ".java"),
                        "package m; class F" + i + " { F" + (i + 1) % 20 + " f; }");
            }
            write(directory.resolve("m/Extra.java"), "package m; " + module.getValue());
            expected.put(directory, run(directory, false));
        }
        if (System.getProperty("annotated.rounds") != null) {
            throw new AssertionError("the full round is the default");
        }
        for (int pass = 0; pass < 2; pass++) {
            for (var module : expected.entrySet()) {
                same(module.getKey() + " annotated", module.getValue(), run(module.getKey(), true));
                same(module.getKey() + " full", module.getValue(), run(module.getKey(), false));
            }
        }
        if (System.getProperty("annotated.rounds") == null) {
            throw new AssertionError("no annotated round");
        }
        ExecutorService threads = Executors.newFixedThreadPool(4);
        List<Future<?>> runs = new ArrayList<>();
        for (int i = 0; i < 6; i++) {
            for (var module : expected.entrySet()) {
                boolean annotated = (runs.size() & 3) != 3;
                runs.add(threads.submit(() -> {
                    same(module.getKey() + " concurrent", module.getValue(), run(module.getKey(), annotated));
                    return null;
                }));
            }
        }
        for (Future<?> run : runs) {
            run.get();
        }
        threads.shutdown();
        System.out.println(expected.values().stream().map(text -> text.substring(0, text.indexOf('\n'))).toList());
        System.out.println("done");
    }
}
