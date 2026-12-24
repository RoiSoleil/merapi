package org.merapi.api;

import java.io.File;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.io.PrintWriter;
import java.io.Writer;
import java.net.URI;
import java.nio.charset.Charset;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.WeakHashMap;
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
    private static final int DELEGATE = 99;

    private final JavaCompiler javac = ToolProvider.getSystemJavaCompiler();
    private final Map<JavaFileManager, Charset> charsets = Collections.synchronizedMap(new WeakHashMap<>());
    private final List<String> sources;

    public MerapiCompiler() {
        this(null);
    }

    public MerapiCompiler(List<String> sources) {
        this.sources = sources;
    }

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
        StandardJavaFileManager fileManager = javac.getStandardFileManager(listener, locale, charset);
        if (charset != null) {
            charsets.put(fileManager, charset);
        }
        return fileManager;
    }

    static final class Result {
        int exit;
        String stdout;
        String stderr;
        String[] fields;
    }

    private static boolean warned;

    private static synchronized boolean nativeReady() {
        try {
            MerapiNative.load();
            return true;
        } catch (LinkageError | RuntimeException e) {
            if (MerapiNative.explicit()) {
                throw new IllegalStateException("cannot load the Merapi native library set by -Dmerapi.library or "
                        + "MERAPI_LIBRARY", e);
            }
            if (!warned) {
                warned = true;
                StringBuilder text = new StringBuilder("warning: Merapi's native library cannot be loaded, javac "
                        + "compiles instead: " + e);
                for (Throwable cause = e; cause != null; cause = cause.getCause()) {
                    if (cause != e) {
                        text.append(NL).append("  caused by: ").append(cause);
                    }
                    for (Throwable suppressed : cause.getSuppressed()) {
                        text.append(NL).append("  ").append(suppressed);
                    }
                }
                System.err.println(text);
            }
            return false;
        }
    }

    static Result compile(List<String> args, boolean listener, boolean task) {
        MerapiNative.load();
        String processing = System.getProperty("merapi.processing");
        if (processing != null) {
            args = new ArrayList<>(args);
            args.add(0, "-XDmerapi.processing=" + processing);
        }
        Object[] raw = MerapiNative.compile(args.toArray(new String[0]), System.getProperty("java.home"),
                listener, !"false".equals(System.getProperty("merapi.attach")), task);
        Result result = new Result();
        result.exit = Integer.parseInt((String) raw[0]);
        result.stdout = "\n".equals(NL) ? (String) raw[1] : ((String) raw[1]).replace("\n", NL);
        result.stderr = "\n".equals(NL) ? (String) raw[2] : ((String) raw[2]).replace("\n", NL);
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
        if (!nativeReady()) {
            return javac.run(in, out, err, arguments);
        }
        Result result = compile(Arrays.asList(arguments), false, false);
        if (result.exit == DELEGATE) {
            return javac.run(in, out, err, arguments);
        }
        write(out, System.out, result.stdout);
        write(err, System.err, result.stderr);
        return result.exit;
    }

    private static boolean standard(JavaFileManager fileManager) {
        return fileManager == null
                || fileManager.getClass().getName().equals("com.sun.tools.javac.file.JavacFileManager");
    }

    private static boolean same(Iterable<? extends Path> paths, Path expected) {
        if (paths == null) {
            return true;
        }
        Iterator<? extends Path> iterator = paths.iterator();
        if (!iterator.hasNext()) {
            return false;
        }
        Path path = iterator.next();
        return !iterator.hasNext() && path.toAbsolutePath().normalize().equals(expected);
    }

    private static boolean nativeLocations(JavaFileManager fileManager) {
        if (fileManager == null) {
            return true;
        }
        for (StandardLocation location : new StandardLocation[] {StandardLocation.ANNOTATION_PROCESSOR_PATH,
            StandardLocation.ANNOTATION_PROCESSOR_MODULE_PATH, StandardLocation.MODULE_SOURCE_PATH,
            StandardLocation.UPGRADE_MODULE_PATH, StandardLocation.PATCH_MODULE_PATH}) {
            if (fileManager.hasLocation(location)) {
                return false;
            }
        }
        if (fileManager instanceof StandardJavaFileManager standard) {
            Path home = Path.of(System.getProperty("java.home")).toAbsolutePath().normalize();
            return same(standard.getLocationAsPaths(StandardLocation.PLATFORM_CLASS_PATH),
                    home.resolve("lib").resolve("modules"))
                    && same(standard.getLocationAsPaths(StandardLocation.SYSTEM_MODULES), home);
        }
        return true;
    }

    private static List<String> paths(Iterable<? extends JavaFileObject> units) {
        List<String> paths = new ArrayList<>();
        if (units != null) {
            for (JavaFileObject unit : units) {
                URI uri = unit.toUri();
                if (!"file".equals(uri.getScheme())) {
                    return null;
                }
                paths.add(Path.of(uri).toString());
            }
        }
        return paths;
    }

    private Iterable<? extends JavaFileObject> objects(JavaFileManager fileManager,
            Iterable<? extends JavaFileObject> units) {
        return sources == null ? units
                : ((StandardJavaFileManager) fileManager).getJavaFileObjectsFromStrings(sources);
    }

    private static List<String> named(List<String> sources) {
        List<String> paths = new ArrayList<>(sources.size());
        for (String source : sources) {
            if (!source.endsWith(JavaFileObject.Kind.SOURCE.extension)) {
                return null;
            }
            paths.add(Path.of(source).toAbsolutePath().normalize().toString());
        }
        return paths;
    }

    @Override
    public CompilationTask getTask(Writer out, JavaFileManager fileManager,
            DiagnosticListener<? super JavaFileObject> listener, Iterable<String> options, Iterable<String> classes,
            Iterable<? extends JavaFileObject> units) {
        List<String> optionList = new ArrayList<>();
        if (options != null) {
            options.forEach(optionList::add);
        }
        List<String> classList = new ArrayList<>();
        if (classes != null) {
            classes.forEach(classList::add);
        }
        boolean supported = classList.isEmpty() && standard(fileManager) && nativeLocations(fileManager);
        List<String> paths = supported && sources != null ? named(sources) : null;
        Iterable<? extends JavaFileObject> files = paths == null ? objects(fileManager, units) : null;
        if (paths == null && supported) {
            paths = paths(files);
        }
        if (paths == null || !nativeReady()) {
            return javac.getTask(out, fileManager, listener, options, classes,
                    files == null ? objects(fileManager, units) : files);
        }
        String error = MerapiNative.checkOptions(optionList.toArray(new String[0]));
        if (error != null) {
            throw new IllegalArgumentException(error.strip());
        }
        return new Task(out, fileManager, listener, optionList, files, paths);
    }

    private static final Object[][] LOCATIONS = {
        {StandardLocation.CLASS_OUTPUT, new String[] {"-d"}},
        {StandardLocation.SOURCE_OUTPUT, new String[] {"-s"}},
        {StandardLocation.NATIVE_HEADER_OUTPUT, new String[] {"-h"}},
        {StandardLocation.CLASS_PATH, new String[] {"-classpath", "-cp", "--class-path"}},
        {StandardLocation.SOURCE_PATH, new String[] {"-sourcepath", "--source-path"}},
        {StandardLocation.MODULE_PATH, new String[] {"--module-path", "-p"}},
    };

    private static boolean hasOption(List<String> options, String... flags) {
        for (String option : options) {
            for (String flag : flags) {
                if (option.equals(flag) || option.startsWith(flag + "=")) {
                    return true;
                }
            }
        }
        return false;
    }

    final class Task implements CompilationTask {
        private final Writer out;
        private final JavaFileManager fileManager;
        private final DiagnosticListener<? super JavaFileObject> listener;
        private final List<String> options;
        private final List<JavaFileObject> units = new ArrayList<>();
        private final List<String> paths;
        private final List<String> modules = new ArrayList<>();
        private Iterable<? extends Processor> processors;
        private Locale locale;
        private boolean used;

        Task(Writer out, JavaFileManager fileManager, DiagnosticListener<? super JavaFileObject> listener,
                List<String> options, Iterable<? extends JavaFileObject> units, List<String> paths) {
            this.out = out;
            this.fileManager = fileManager;
            this.listener = listener;
            this.options = options;
            this.paths = paths;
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

        private boolean named() {
            return units.size() != paths.size();
        }

        private Boolean delegate() {
            CompilationTask task = javac.getTask(out, fileManager, listener, options, null,
                    named() ? objects(fileManager, units) : units);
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

        private List<String> arguments(StandardJavaFileManager locations) {
            List<String> args = new ArrayList<>(options);
            Charset charset = fileManager == null ? null : charsets.get(fileManager);
            if (charset != null && !hasOption(options, "-encoding")) {
                args.add("-encoding");
                args.add(charset.name());
            }
            for (Object[] entry : LOCATIONS) {
                String[] flags = (String[]) entry[1];
                if (hasOption(options, flags)) {
                    continue;
                }
                Iterable<? extends Path> paths = locations.getLocationAsPaths((JavaFileManager.Location) entry[0]);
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
            args.addAll(paths);
            return args;
        }

        private JavaFileObject source(String path, Map<String, JavaFileObject> byPath, Map<String, String> names,
                StandardJavaFileManager locations) {
            if (path.isEmpty()) {
                return null;
            }
            JavaFileObject known = byPath.get(path);
            if (known == null) {
                known = byPath.get(Path.of(path).toAbsolutePath().normalize().toString());
            }
            if (known == null) {
                for (JavaFileObject file : locations.getJavaFileObjects(names.getOrDefault(path, path))) {
                    known = file;
                }
                byPath.put(path, known);
            }
            return known;
        }

        private static Diagnostic.Kind kind(String name) {
            return switch (name) {
                case "error" -> Diagnostic.Kind.ERROR;
                case "mandatory_warning" -> Diagnostic.Kind.MANDATORY_WARNING;
                case "warning" -> Diagnostic.Kind.WARNING;
                default -> Diagnostic.Kind.NOTE;
            };
        }

        @Override
        public Boolean call() {
            if (used) {
                throw new IllegalStateException("multiple calls to method 'call'");
            }
            used = true;
            if (processors != null || !modules.isEmpty()) {
                return delegate();
            }
            StandardJavaFileManager owned = fileManager == null ? javac.getStandardFileManager(null, null, null)
                    : null;
            StandardJavaFileManager locations = owned != null ? owned : (StandardJavaFileManager) fileManager;
            try {
                Result result = compile(arguments(locations), listener != null, true);
                if (result.exit == DELEGATE) {
                    return delegate();
                }
                if (result.exit == 2) {
                    throw new IllegalArgumentException(result.stderr.strip());
                }
                if (listener != null) {
                    String[] f = result.fields;
                    if (f.length > 0) {
                        Map<String, JavaFileObject> byPath = new HashMap<>();
                        for (int i = 0; i < units.size(); i++) {
                            byPath.put(paths.get(i), units.get(i));
                        }
                        Map<String, String> names = new HashMap<>();
                        for (int i = 0; named() && i < paths.size(); i++) {
                            names.put(paths.get(i), sources.get(i));
                        }
                        for (int i = 0; i + 7 < f.length; i += 8) {
                            listener.report(new MerapiDiagnostic(kind(f[i]), f[i + 1], f[i + 2],
                                    source(f[i + 3], byPath, names, locations), Long.parseLong(f[i + 4]),
                                    Long.parseLong(f[i + 5]), Long.parseLong(f[i + 6]), Long.parseLong(f[i + 7])));
                        }
                    }
                }
                if (out != null || !result.stdout.isEmpty() || !result.stderr.isEmpty()) {
                    PrintWriter writer = out == null ? new PrintWriter(System.err, true) : new PrintWriter(out, true);
                    writer.print(result.stdout);
                    writer.print(result.stderr);
                    writer.flush();
                }
                if (result.exit == 3) {
                    throw new IllegalStateException(result.stderr.strip());
                }
                return result.exit == 0;
            } finally {
                if (owned != null) {
                    try {
                        owned.close();
                    } catch (java.io.IOException e) {
                        throw new java.io.UncheckedIOException(e);
                    }
                }
            }
        }
    }
}
