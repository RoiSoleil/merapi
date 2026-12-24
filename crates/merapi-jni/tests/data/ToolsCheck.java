import java.io.ByteArrayOutputStream;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.ServiceLoader;
import javax.tools.Diagnostic;
import javax.tools.DiagnosticCollector;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileObject;
import javax.tools.SimpleJavaFileObject;
import javax.tools.StandardJavaFileManager;
import javax.tools.StandardLocation;
import javax.tools.Tool;
import javax.tools.ToolProvider;

public class ToolsCheck {
    static JavaCompiler merapi() {
        for (JavaCompiler c : ServiceLoader.load(JavaCompiler.class)) {
            if (c.name().equals("merapi")) {
                return c;
            }
        }
        throw new AssertionError("no merapi JavaCompiler");
    }

    static String report(JavaCompiler compiler, List<String> sources, boolean objects, Path out, boolean processors)
            throws Exception {
        DiagnosticCollector<JavaFileObject> diagnostics = new DiagnosticCollector<>();
        StringBuilder text = new StringBuilder();
        try (StandardJavaFileManager fm = compiler.getStandardFileManager(null, null, StandardCharsets.UTF_8)) {
            fm.setLocationFromPaths(StandardLocation.CLASS_OUTPUT, List.of(out));
            JavaCompiler.CompilationTask task = compiler.getTask(null, fm, diagnostics, List.of("-Xlint:all"), null,
                    objects ? fm.getJavaFileObjectsFromStrings(sources) : List.of());
            if (processors) {
                task.setProcessors(List.of());
            }
            text.append(task.call());
        } catch (IllegalArgumentException e) {
            text.append("rejected ").append(e.getMessage());
        }
        for (Diagnostic<? extends JavaFileObject> d : diagnostics.getDiagnostics()) {
            text.append("\n").append(d);
            if (d.getSource() != null) {
                text.append(" ").append(d.getSource().getName()).append(" ").append(d.getSource().toUri());
            }
        }
        return text.toString();
    }

    static void named(List<String> sources, Path out, boolean processors) throws Exception {
        String objects = report(merapi(), sources, true, out, processors);
        JavaCompiler named = merapi().getClass().getConstructor(List.class).newInstance(sources);
        String names = report(named, sources, false, out, processors);
        System.out.println("named " + names.equals(objects) + " " + objects.lines().findFirst().orElse("").split(" ")[0]);
        if (!names.equals(objects)) {
            System.out.println(objects + "\n-- names\n" + names);
        }
    }

    static void check(String label, JavaCompiler compiler, Path root) throws Exception {
        System.out.println("== " + label);
        Path src = root.resolve("src");
        Path out = root.resolve("out-" + label);
        Files.createDirectories(out);
        DiagnosticCollector<JavaFileObject> diagnostics = new DiagnosticCollector<>();
        try (StandardJavaFileManager fm = compiler.getStandardFileManager(null, null, StandardCharsets.UTF_8)) {
            fm.setLocationFromPaths(StandardLocation.CLASS_OUTPUT, List.of(out));
            Iterable<? extends JavaFileObject> ok = fm.getJavaFileObjects(src.resolve("p/Hello.java"));
            boolean success = compiler.getTask(null, fm, diagnostics, List.of("-Xlint:all"), null, ok).call();
            System.out.println("hello " + success + " " + Files.isRegularFile(out.resolve("p/Hello.class")));
            Iterable<? extends JavaFileObject> bad = fm.getJavaFileObjects(src.resolve("p/Bad.java"));
            success = compiler.getTask(null, fm, diagnostics, List.of(), null, bad).call();
            System.out.println("bad " + success);
        }
        for (Diagnostic<? extends JavaFileObject> d : diagnostics.getDiagnostics()) {
            String message = d.getMessage(null).lines().findFirst().orElse("");
            String source = d.getSource() == null ? "-" : Path.of(d.getSource().toUri()).getFileName().toString();
            System.out.println(d.getKind() + " " + source + " " + d.getLineNumber() + ":" + d.getColumnNumber()
                    + " @" + d.getPosition() + " " + message);
        }
        DiagnosticCollector<JavaFileObject> texts = new DiagnosticCollector<>();
        try (StandardJavaFileManager fm = compiler.getStandardFileManager(null, null, StandardCharsets.UTF_8)) {
            fm.setLocationFromPaths(StandardLocation.CLASS_OUTPUT, List.of(out));
            boolean typed = compiler.getTask(null, fm, texts, List.of(), null,
                    fm.getJavaFileObjects(src.resolve("p/Gen.java"), src.resolve("p/Clash.java"))).call();
            System.out.println("texts " + typed);
        }
        for (Diagnostic<? extends JavaFileObject> d : texts.getDiagnostics()) {
            System.out.println("message [" + d.getMessage(null) + "]");
            System.out.println("string [" + d.toString().replace(src.toString(), "SRC") + "]");
        }
        ByteArrayOutputStream err = new ByteArrayOutputStream();
        int code = compiler.run(null, null, err, "-d", out.toString(), src.resolve("p/Bad.java").toString());
        System.out.println("run " + code);
        System.out.print(err.toString().replace(src.toString(), "SRC"));
        JavaFileObject memory = new SimpleJavaFileObject(URI.create("string:///p/Mem.java"),
                JavaFileObject.Kind.SOURCE) {
            @Override
            public CharSequence getCharContent(boolean ignore) {
                return "package p; class Mem {}";
            }
        };
        boolean memoryOk = compiler.getTask(null, null, null, List.of("-d", out.toString()), null, List.of(memory))
                .call();
        System.out.println("memory " + memoryOk + " " + Files.isRegularFile(out.resolve("p/Mem.class")));
        try {
            JavaCompiler.CompilationTask task = compiler.getTask(null, null, null, List.of("-bogus"), null,
                    List.of(new SimpleJavaFileObject(src.resolve("p/Hello.java").toUri(), JavaFileObject.Kind.SOURCE) {
                    }));
            System.out.println("bogus accepted by getTask");
            task.call();
        } catch (IllegalArgumentException e) {
            System.out.println("bogus rejected: " + e.getMessage());
        }
        Path lib = root.resolve("lib");
        Path empty = root.resolve("empty-" + label);
        Files.createDirectories(empty);
        DiagnosticCollector<JavaFileObject> more = new DiagnosticCollector<>();
        try (StandardJavaFileManager fm = compiler.getStandardFileManager(null, null, StandardCharsets.ISO_8859_1)) {
            fm.setLocationFromPaths(StandardLocation.CLASS_OUTPUT, List.of(out));
            fm.setLocationFromPaths(StandardLocation.CLASS_PATH, List.of(empty));
            boolean use = compiler.getTask(null, fm, more, List.of("--class-path=" + lib), null,
                    fm.getJavaFileObjects(src.resolve("p/Use.java"))).call();
            System.out.println("use " + use);
            boolean enc = compiler.getTask(null, fm, more, List.of(), null,
                    fm.getJavaFileObjects(src.resolve("p/Enc.java"))).call();
            System.out.println("enc " + enc);
            boolean rem = compiler.getTask(null, fm, more, List.of(), null,
                    fm.getJavaFileObjects(src.resolve("p/Rem.java"))).call();
            System.out.println("rem " + rem);
            boolean lint = compiler.getTask(null, fm, more, List.of("-Xlint:deprecation"), null,
                    fm.getJavaFileObjects(src.resolve("p/Rem.java"))).call();
            System.out.println("lint " + lint);
            java.io.StringWriter text = new java.io.StringWriter();
            boolean written = compiler.getTask(text, fm, null, List.of(), null,
                    fm.getJavaFileObjects(src.resolve("p/Bad.java"))).call();
            System.out.println("writer " + written);
            System.out.print(text.toString().replace(src.toString(), "SRC"));
        }
        for (Diagnostic<? extends JavaFileObject> d : more.getDiagnostics()) {
            String source = d.getSource() == null ? "-" : Path.of(d.getSource().toUri()).getFileName().toString();
            System.out.println(d.getKind() + " " + source + " " + d.getLineNumber() + ":" + d.getColumnNumber());
        }
        Path argfile = root.resolve("args-" + label);
        Files.writeString(argfile, "-proc:full\n-d\n" + out + "\n");
        ByteArrayOutputStream perr = new ByteArrayOutputStream();
        int pcode = compiler.run(null, null, perr, "@" + argfile, src.resolve("p/Hello.java").toString());
        System.out.println("argfile proc " + pcode + " " + perr.size());
        String missing = root.resolve("missing-" + label).toString();
        DiagnosticCollector<JavaFileObject> paths = new DiagnosticCollector<>();
        try (StandardJavaFileManager fm = compiler.getStandardFileManager(null, null, StandardCharsets.UTF_8)) {
            fm.setLocationFromPaths(StandardLocation.CLASS_OUTPUT, List.of(out));
            boolean quiet = compiler.getTask(null, fm, paths,
                    List.of("-Xlint:all", "-Werror", "-classpath", missing, "-sourcepath", missing), null,
                    fm.getJavaFileObjects(src.resolve("p/Hello.java"))).call();
            System.out.println("path task " + quiet + " " + paths.getDiagnostics().size());
        }
        ByteArrayOutputStream patherr = new ByteArrayOutputStream();
        int pathcode = compiler.run(null, null, patherr, "-Xlint:path", "-Werror", "-cp", missing, "-d",
                out.toString(), src.resolve("p/Hello.java").toString());
        System.out.println("path run " + pathcode);
        System.out.print(patherr.toString().replace(missing, "MISSING"));
        try (StandardJavaFileManager fm = compiler.getStandardFileManager(null, null, StandardCharsets.UTF_8)) {
            fm.setLocationFromPaths(StandardLocation.CLASS_OUTPUT, List.of(out));
            boolean extdirs = compiler.getTask(null, fm, null, List.of("--release", "21", "-extdirs", lib.toString()),
                    null, fm.getJavaFileObjects(src.resolve("p/Hello.java"))).call();
            System.out.println("release extdirs " + extdirs);
            boolean append = compiler.getTask(null, fm, null,
                    List.of("--release", "8", "-Xbootclasspath/a:" + lib), null,
                    fm.getJavaFileObjects(src.resolve("p/Hello.java"))).call();
            System.out.println("release bootclasspath " + append);
            try {
                compiler.getTask(null, fm, null, List.of("--release", "21", "-extdirs", lib.toString(), "-source", "21"),
                        null, fm.getJavaFileObjects(src.resolve("p/Hello.java"))).call();
                System.out.println("release source accepted");
            } catch (RuntimeException e) {
                System.out.println("release source rejected: " + e.getMessage());
            }
        }
        System.out.println("versions " +compiler.getSourceVersions().equals(ToolProvider.getSystemJavaCompiler().getSourceVersions()));
    }

    public static void main(String[] args) throws Exception {
        Path root = Path.of(args[0]);
        boolean tool = false;
        for (Tool t : ServiceLoader.load(Tool.class)) {
            tool |= t.name().equals("merapi");
        }
        System.out.println("tool " + tool);
        check("merapi", merapi(), root);
        check("javac", ToolProvider.getSystemJavaCompiler(), root);
        System.out.println("== named");
        Path out = root.resolve("out-merapi");
        String src = root.resolve("src").resolve("p").toString();
        named(List.of(src + "/../p/Bad.java", src + "/Rem.java"), out, false);
        named(List.of(src + "/Rem.java", src + "/Hello.java"), out, false);
        named(List.of(src + "/Bad.java"), out, true);
        named(List.of(src + "/Absent.java"), out, false);
        named(List.of(src), out, false);
    }
}
