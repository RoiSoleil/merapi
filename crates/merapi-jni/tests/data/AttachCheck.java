import java.io.ByteArrayOutputStream;
import java.io.PrintStream;
import java.io.StringWriter;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.ServiceLoader;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import javax.tools.DiagnosticCollector;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;

public class AttachCheck {
    static JavaCompiler merapi(ClassLoader loader) {
        for (JavaCompiler c : ServiceLoader.load(JavaCompiler.class, loader)) {
            if (c.name().equals("merapi")) {
                return c;
            }
        }
        throw new AssertionError("no merapi JavaCompiler");
    }

    static String run(JavaCompiler compiler, Path root, Path processors, String label) throws Exception {
        Path out = root.resolve("out-" + label);
        Files.createDirectories(out);
        ByteArrayOutputStream err = new ByteArrayOutputStream();
        int code = compiler.run(null, null, err, "-processorpath", processors.toString(), "-cp",
                processors.toString(), "-Agen.note=" + label, "-Agen.thread", "-d", out.toString(),
                root.resolve("src/p/A.java").toString(), root.resolve("src/p/B.java").toString());
        String text = err.toString(StandardCharsets.UTF_8).strip().replace(System.lineSeparator(), " | ");
        return label + " " + code + " " + Files.isRegularFile(out.resolve("p/AGen.class")) + " "
                + Files.isRegularFile(out.resolve("p/B.class")) + " " + text;
    }

    public static void main(String[] args) throws Exception {
        Path root = Path.of(args[0]);
        Path processors = Path.of(args[1]);
        Path apiJar = Path.of(args[2]);
        Path src = root.resolve("src/p");
        Files.createDirectories(src);
        Files.writeString(src.resolve("A.java"), "package p;\n\n@org.merapi.testproc.Gen\npublic class A {\n}\n");
        Files.writeString(src.resolve("B.java"), "package p;\n\nclass B {\n    AGen generated;\n}\n");
        Files.writeString(src.resolve("C.java"), "package p;\n\nclass C {\n}\n");
        PrintStream original = System.out;
        JavaCompiler compiler = merapi(AttachCheck.class.getClassLoader());
        System.out.println(run(compiler, root, processors, "first"));
        System.out.println("out kept " + (System.out == original));
        ExecutorService pool = Executors.newFixedThreadPool(4);
        List<Future<String>> results = new ArrayList<>();
        for (int i = 0; i < 4; i++) {
            String label = "parallel" + i;
            Callable<String> job = () -> run(compiler, root, processors, label);
            results.add(pool.submit(job));
        }
        for (Future<String> result : results) {
            System.out.println(result.get());
        }
        pool.shutdown();
        try (URLClassLoader other = new URLClassLoader(new URL[] {apiJar.toUri().toURL()},
                ClassLoader.getPlatformClassLoader())) {
            JavaCompiler second = merapi(other);
            System.out.println("loader " + (second.getClass().getClassLoader() == other));
            System.out.println(run(second, root, processors, "realm"));
        }
        DiagnosticCollector<JavaFileObject> diagnostics = new DiagnosticCollector<>();
        Path out = root.resolve("out-task");
        Files.createDirectories(out);
        try (StandardJavaFileManager fm = compiler.getStandardFileManager(null, null, StandardCharsets.UTF_8)) {
            boolean ok = compiler.getTask(null, fm, diagnostics,
                    List.of("-processorpath", processors.toString(), "-cp", processors.toString(),
                            "-Agen.warn=A", "-d", out.toString()),
                    null, fm.getJavaFileObjects(src.resolve("A.java"), src.resolve("B.java"))).call();
            System.out.println("task " + ok + " " + Files.isRegularFile(out.resolve("p/AGen.class")));
        }
        Path pluginOut = root.resolve("out-plugin");
        Files.createDirectories(pluginOut);
        StringWriter pluginErr = new StringWriter();
        try (StandardJavaFileManager fm = compiler.getStandardFileManager(null, null, StandardCharsets.UTF_8)) {
            boolean ok = compiler.getTask(pluginErr, fm, null,
                    List.of("-processorpath", processors.toString(), "-proc:none", "-Xplugin:Internal", "-d",
                            pluginOut.toString()),
                    null, fm.getJavaFileObjects(root.resolve("src/p/C.java"))).call();
            String pluginText = pluginErr.toString();
            System.out.println("plugin " + ok + " " + Files.isRegularFile(pluginOut.resolve("p/C.class")) + " "
                    + pluginText.contains("An exception has occurred in the compiler") + " "
                    + (pluginText.contains("java.lang.IllegalAccessError") ? "IllegalAccessError" : pluginText));
        }
        if (!"false".equals(System.getProperty("merapi.attach"))) {
            Path probeOut = root.resolve("out-probe");
            Files.createDirectories(probeOut);
            StringWriter probeText = new StringWriter();
            try (StandardJavaFileManager fm = compiler.getStandardFileManager(null, null, StandardCharsets.UTF_8)) {
                boolean ok = compiler.getTask(probeText, fm, null,
                        List.of("-cp", processors.toString(), "-proc:full", "-XDuseUnsharedTable=true", "--times",
                                "-d", probeOut.toString()),
                        null, fm.getJavaFileObjects(root.resolve("src/p/C.java"))).call();
                String text = probeText.toString();
                System.out.println("probe " + ok + " " + text.contains(" probe ") + " "
                        + text.contains(" processing ") + " " + Files.isRegularFile(probeOut.resolve("p/C.class")));
            }
        }
        diagnostics.getDiagnostics().forEach(d -> System.out.println("diagnostic " + d.getKind() + " "
                + (d.getSource() == null ? "-" : Path.of(d.getSource().toUri()).getFileName()) + " "
                + d.getLineNumber() + " " + d.getMessage(null)));
    }
}
