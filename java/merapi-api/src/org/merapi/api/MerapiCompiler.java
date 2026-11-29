package org.merapi.api;

import java.io.File;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.io.PrintWriter;
import java.io.Writer;
import java.nio.charset.Charset;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import javax.annotation.processing.Processor;
import javax.lang.model.SourceVersion;
import javax.tools.Diagnostic;
import javax.tools.DiagnosticListener;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileManager;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;
import javax.tools.StandardLocation;
import javax.tools.ToolProvider;

public final class MerapiCompiler implements JavaCompiler {
    private static final String NL = System.lineSeparator();

    private final JavaCompiler javac = ToolProvider.getSystemJavaCompiler();

    @Override
    public String name() {
        return "merapi";
    }

    @Override
    public Set<SourceVersion> getSourceVersions() {
        return javac.getSourceVersions();
    }

    @Override
    public int isSupportedOption(String option) {
        return javac.isSupportedOption(option);
    }

    @Override
    public StandardJavaFileManager getStandardFileManager(DiagnosticListener<? super JavaFileObject> listener,
            Locale locale, Charset charset) {
        return javac.getStandardFileManager(listener, locale, charset);
    }

    static boolean needsJavac(List<String> options) {
        boolean processing = false;
        boolean none = false;
        for (String o : options) {
            if (o.startsWith("-Xplugin:")) {
                return true;
            }
            if (o.equals("-processor") || o.equals("-processorpath") || o.equals("--processor-path")
                    || o.equals("--processor-module-path") || o.equals("-proc:only") || o.equals("-proc:full")
                    || o.startsWith("-A") || o.equals("-Xprint")) {
                processing = true;
            }
            if (o.startsWith("-proc:")) {
                none = o.equals("-proc:none");
            }
        }
        return processing && !none;
    }

    static final class Result {
        int exit;
        String stdout;
        String stderr;
        String[] fields;
    }

    static Result compile(List<String> args) {
        MerapiNative.load();
        Object[] raw = MerapiNative.compile(args.toArray(new String[0]), System.getProperty("java.home"));
        Result result = new Result();
        result.exit = Integer.parseInt((String) raw[0]);
        result.stdout = ((String) raw[1]).replace("\n", NL);
        result.stderr = ((String) raw[2]).replace("\n", NL);
        result.fields = (String[]) raw[3];
        return result;
    }

    private static void write(OutputStream stream, PrintStream fallback, String text) {
        if (text.isEmpty()) {
            return;
        }
        PrintStream target = stream == null ? fallback : new PrintStream(stream, true);
        target.print(text);
        target.flush();
    }

    @Override
    public int run(InputStream in, OutputStream out, OutputStream err, String... arguments) {
        List<String> args = Arrays.asList(arguments);
        if (needsJavac(args)) {
            return javac.run(in, out, err, arguments);
        }
        Result result = compile(args);
        write(out, System.out, result.stdout);
        write(err, System.err, result.stderr);
        return result.exit;
    }

    @Override
    public CompilationTask getTask(Writer out, JavaFileManager fileManager,
            DiagnosticListener<? super JavaFileObject> listener, Iterable<String> options, Iterable<String> classes,
            Iterable<? extends JavaFileObject> units) {
        return new Task(out, fileManager, listener, options, classes, units);
    }

    private static final Object[][] LOCATIONS = {
        {StandardLocation.CLASS_OUTPUT, new String[] {"-d"}},
        {StandardLocation.SOURCE_OUTPUT, new String[] {"-s"}},
        {StandardLocation.NATIVE_HEADER_OUTPUT, new String[] {"-h"}},
        {StandardLocation.CLASS_PATH, new String[] {"-classpath", "-cp", "--class-path"}},
        {StandardLocation.SOURCE_PATH, new String[] {"-sourcepath", "--source-path"}},
        {StandardLocation.MODULE_PATH, new String[] {"--module-path", "-p"}},
    };

    final class Task implements CompilationTask {
        private final Writer out;
        private final JavaFileManager fileManager;
        private final DiagnosticListener<? super JavaFileObject> listener;
        private final List<String> options = new ArrayList<>();
        private final List<String> classes = new ArrayList<>();
        private final List<JavaFileObject> units = new ArrayList<>();
        private final List<String> modules = new ArrayList<>();
        private Iterable<? extends Processor> processors;
        private Locale locale;
        private boolean used;

        Task(Writer out, JavaFileManager fileManager, DiagnosticListener<? super JavaFileObject> listener,
                Iterable<String> options, Iterable<String> classes, Iterable<? extends JavaFileObject> units) {
            this.out = out;
            this.fileManager = fileManager;
            this.listener = listener;
            if (options != null) {
                options.forEach(this.options::add);
            }
            if (classes != null) {
                classes.forEach(this.classes::add);
            }
            if (units != null) {
                for (JavaFileObject unit : units) {
                    if (unit.getKind() != JavaFileObject.Kind.SOURCE) {
                        throw new IllegalArgumentException("All compilation units must be of SOURCE kind");
                    }
                    this.units.add(unit);
                }
            }
        }

        @Override
        public void addModules(Iterable<String> moduleNames) {
            moduleNames.forEach(modules::add);
        }

        @Override
        public void setProcessors(Iterable<? extends Processor> processors) {
            this.processors = processors;
        }

        @Override
        public void setLocale(Locale locale) {
            this.locale = locale;
        }

        private boolean standard() {
            return fileManager == null
                    || fileManager.getClass().getName().equals("com.sun.tools.javac.file.JavacFileManager");
        }

        private boolean native_() {
            if (processors != null || !classes.isEmpty() || !modules.isEmpty() || needsJavac(options)
                    || !standard()) {
                return false;
            }
            if (fileManager != null && (fileManager.hasLocation(StandardLocation.ANNOTATION_PROCESSOR_PATH)
                    || fileManager.hasLocation(StandardLocation.ANNOTATION_PROCESSOR_MODULE_PATH)
                    || fileManager.hasLocation(StandardLocation.MODULE_SOURCE_PATH))) {
                return false;
            }
            for (JavaFileObject unit : units) {
                if (!"file".equals(unit.toUri().getScheme())) {
                    return false;
                }
            }
            return true;
        }

        private Boolean delegate() {
            CompilationTask task = javac.getTask(out, fileManager, listener, options,
                    classes.isEmpty() ? null : classes, units);
            if (processors != null) {
                task.setProcessors(processors);
            }
            if (locale != null) {
                task.setLocale(locale);
            }
            if (!modules.isEmpty()) {
                task.addModules(modules);
            }
            return task.call();
        }

        private List<String> arguments(Map<String, JavaFileObject> byPath) {
            List<String> args = new ArrayList<>(options);
            for (Object[] entry : LOCATIONS) {
                String[] flags = (String[]) entry[1];
                if (Arrays.stream(flags).anyMatch(options::contains)) {
                    continue;
                }
                Iterable<? extends Path> paths = null;
                if (fileManager instanceof StandardJavaFileManager standard) {
                    paths = standard.getLocationAsPaths((JavaFileManager.Location) entry[0]);
                } else if (entry[0] == StandardLocation.CLASS_PATH) {
                    paths = Arrays.stream(System.getProperty("java.class.path", ".").split(File.pathSeparator))
                            .map(Path::of).toList();
                }
                if (paths == null) {
                    continue;
                }
                List<String> parts = new ArrayList<>();
                paths.forEach(p -> parts.add(p.toString()));
                if (parts.isEmpty() && entry[0] != StandardLocation.CLASS_PATH) {
                    continue;
                }
                args.add(flags[0]);
                args.add(String.join(File.pathSeparator, parts));
            }
            for (JavaFileObject unit : units) {
                String path = Path.of(unit.toUri()).toString();
                byPath.put(path, unit);
                args.add(path);
            }
            return args;
        }

        private JavaFileObject source(String path, Map<String, JavaFileObject> byPath) {
            if (path.isEmpty()) {
                return null;
            }
            JavaFileObject known = byPath.get(path);
            if (known == null) {
                known = byPath.get(Path.of(path).toAbsolutePath().normalize().toString());
            }
            if (known == null && fileManager instanceof StandardJavaFileManager standard) {
                for (JavaFileObject file : standard.getJavaFileObjects(path)) {
                    known = file;
                }
            }
            return known;
        }

        @Override
        public Boolean call() {
            if (used) {
                throw new IllegalStateException("multiple calls to method 'call'");
            }
            used = true;
            if (!native_()) {
                return delegate();
            }
            Map<String, JavaFileObject> byPath = new HashMap<>();
            Result result = compile(arguments(byPath));
            if (result.exit == 2) {
                throw new IllegalArgumentException(result.stderr.strip());
            }
            if (listener != null) {
                String[] f = result.fields;
                for (int i = 0; i + 7 < f.length; i += 8) {
                    Diagnostic.Kind kind = switch (f[i]) {
                        case "error" -> Diagnostic.Kind.ERROR;
                        case "warning" -> Diagnostic.Kind.WARNING;
                        default -> Diagnostic.Kind.NOTE;
                    };
                    listener.report(new MerapiDiagnostic(kind, f[i + 1], f[i + 2], source(f[i + 3], byPath),
                            Long.parseLong(f[i + 4]), Long.parseLong(f[i + 5]), Long.parseLong(f[i + 6]),
                            Long.parseLong(f[i + 7])));
                }
            } else {
                PrintWriter writer = out == null ? new PrintWriter(System.err, true) : new PrintWriter(out, true);
                writer.print(result.stderr);
                writer.flush();
            }
            if (!result.stdout.isEmpty()) {
                System.out.print(result.stdout);
                System.out.flush();
            }
            if (result.exit > 2) {
                throw new IllegalStateException(result.stderr.strip());
            }
            return result.exit == 0;
        }
    }
}
