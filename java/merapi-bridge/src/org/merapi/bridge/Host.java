package org.merapi.bridge;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.io.PrintWriter;
import java.io.Reader;
import java.io.StringWriter;
import java.io.Writer;
import java.net.URI;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import com.sun.source.util.JavacTask;
import com.sun.source.util.TaskEvent;
import com.sun.source.util.TaskListener;
import com.sun.tools.javac.api.JavacTaskImpl;
import com.sun.tools.javac.code.Source;
import com.sun.tools.javac.code.Symbol;
import com.sun.tools.javac.jvm.Target;
import com.sun.tools.javac.main.Main;
import com.sun.tools.javac.model.JavacElements;
import com.sun.tools.javac.util.Context;
import java.util.Set;
import javax.lang.model.element.Modifier;
import javax.lang.model.element.NestingKind;
import javax.tools.Diagnostic;
import javax.tools.DiagnosticListener;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileManager;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;
import javax.tools.StandardLocation;
import javax.tools.ToolProvider;

public final class Host {
    private Host() {
    }

    static String keysError;

    private static volatile Set<String> cachedJavacKeys;
    private static final Object JAVAC_KEYS_LOCK = new Object();

    static final class Collector implements DiagnosticListener<JavaFileObject>, TaskListener {
        final List<String> fields = new ArrayList<>();
        final Set<String> javacKeys = javacKeys();
        boolean analysis;
        int frontErrors;
        boolean werror;
        boolean processing;
        Runnable onAnalysis;
        boolean begun;
        String scanError;
        RecordingFileManager outputs;
        CachingJavacFileManager files;
        int listeners = 1;
        private boolean entered;
        AnnotatedRoots roots;
        boolean discovered;
        int units;
        StringWriter out;
        boolean synthesizeGenerate;
        final List<TaskEvent> analyzed = new ArrayList<>();
        final java.util.Map<String, Integer> enters = new java.util.LinkedHashMap<>();

        String[] enters() {
            List<String> out = new ArrayList<>();
            enters.forEach((path, count) -> {
                out.add(path);
                out.add(count.toString());
            });
            return out.toArray(new String[0]);
        }

        private boolean alone() {
            return com.sun.tools.javac.api.MultiTaskListener.instance(context).getTaskListeners().size() == listeners;
        }

        @Override
        public void finished(TaskEvent e) {
            if (e.getKind() == TaskEvent.Kind.ANALYZE && e.getTypeElement() != null
                    && e.getCompilationUnit() != null) {
                analyzed.add(e);
            }
            if (e.getKind() == TaskEvent.Kind.COMPILATION && synthesizeGenerate
                    && context != null && !analyzed.isEmpty() && !errors(this) && !werror) {
                com.sun.tools.javac.api.MultiTaskListener listeners =
                        com.sun.tools.javac.api.MultiTaskListener.instance(context);
                for (TaskEvent a : analyzed) {
                    TaskEvent ge = new TaskEvent(TaskEvent.Kind.GENERATE,
                            a.getCompilationUnit(), a.getTypeElement());
                    listeners.started(ge);
                    listeners.finished(ge);
                }
                analyzed.clear();
            }
            if (e.getKind() == TaskEvent.Kind.ANNOTATION_PROCESSING) {
                processing = false;
            }
            if (outputs != null && (e.getKind() == TaskEvent.Kind.ANNOTATION_PROCESSING_ROUND
                    || e.getKind() == TaskEvent.Kind.ANNOTATION_PROCESSING)) {
                outputs.scan(context);
            }
            if (files != null && e.getKind() == TaskEvent.Kind.ANNOTATION_PROCESSING_ROUND) {
                files.settle(alone());
            }
        }
        com.sun.tools.javac.util.Context context;

        String message(Diagnostic<? extends JavaFileObject> d) {
            com.sun.tools.javac.util.JCDiagnostic jc = null;
            if (d instanceof com.sun.tools.javac.api.ClientCodeWrapper.DiagnosticSourceUnwrapper u) {
                jc = u.d;
            } else if (d instanceof com.sun.tools.javac.util.JCDiagnostic j) {
                jc = j;
            }
            if (jc != null && context != null) {
                java.util.Locale locale = java.util.Locale.getDefault();
                com.sun.tools.javac.api.DiagnosticFormatter<com.sun.tools.javac.util.JCDiagnostic> formatter =
                        com.sun.tools.javac.util.Log.instance(context).getDiagnosticFormatter();
                String text = formatter.formatMessage(jc, locale);
                Object basic = formatter instanceof com.sun.tools.javac.util.ForwardingDiagnosticFormatter<?, ?> f
                        ? f.getDelegatedFormatter() : formatter;
                com.sun.tools.javac.code.Lint.LintCategory lint = jc.getLintCategory();
                if (lint == null || !(basic instanceof com.sun.tools.javac.util.BasicDiagnosticFormatter)) {
                    return text;
                }
                return com.sun.tools.javac.util.JavacMessages.instance(context)
                        .getLocalizedString(locale, "compiler.warn.lintOption", lint.option) + text;
            }
            return d.getMessage(null);
        }

        private static Set<String> javacKeys() {
            Set<String> keys = cachedJavacKeys;
            if (keys != null) {
                return keys;
            }
            synchronized (JAVAC_KEYS_LOCK) {
                keys = cachedJavacKeys;
                if (keys == null) {
                    try {
                        Object bundle = Class.forName("com.sun.tools.javac.resources.compiler")
                                .getConstructor().newInstance();
                        keys = ((java.util.ResourceBundle) bundle).keySet();
                    } catch (ReflectiveOperationException | RuntimeException e) {
                        keysError = e.toString();
                        keys = Set.of();
                    }
                    cachedJavacKeys = keys;
                }
            }
            return keys;
        }

        @Override
        public void started(TaskEvent e) {
            if (e.getKind() == TaskEvent.Kind.ANNOTATION_PROCESSING) {
                processing = true;
            }
            if (e.getKind() == TaskEvent.Kind.PARSE) {
                units++;
            }
            if (e.getKind() == TaskEvent.Kind.ENTER && e.getSourceFile() != null
                    && "file".equals(e.getSourceFile().toUri().getScheme())) {
                enters.merge(RecordingFileManager.path(e.getSourceFile()), 1, Integer::sum);
            }
            if (discovered && e.getKind() == TaskEvent.Kind.ENTER) {
                discovered = false;
                OptionalLombok.install(context, fields);
            }
            if (roots != null && e.getKind() == TaskEvent.Kind.ENTER) {
                AnnotatedRoots pending = roots;
                roots = null;
                pending.enter(context, ((com.sun.tools.javac.tree.JCTree.JCCompilationUnit) e.getCompilationUnit()).modle);
            }
            if (files != null) {
                if (e.getKind() == TaskEvent.Kind.ENTER && !entered) {
                    entered = true;
                    files.settle(alone());
                } else if (e.getKind() == TaskEvent.Kind.ANNOTATION_PROCESSING_ROUND
                        || e.getKind() == TaskEvent.Kind.ANALYZE && !analysis) {
                    files.settle(false);
                }
            }
            begun = true;
            if (e.getKind() == TaskEvent.Kind.ANALYZE && !analysis) {
                analysis = true;
                if (onAnalysis != null) {
                    onAnalysis.run();
                }
            }
        }

        @Override
        public void report(Diagnostic<? extends JavaFileObject> d) {
            if (!processing && "compiler.err.warnings.and.werror".equals(d.getCode())) {
                werror = true;
                return;
            }
            JavaFileObject source = d.getSource();
            String path = "";
            if (source != null) {
                java.net.URI uri = source.toUri();
                path = "file".equals(uri.getScheme()) ? RecordingFileManager.path(source) : source.getName();
            }
            fields.add(d.getKind().name());
            fields.add(d.getCode() == null ? "" : d.getCode());
            fields.add(path);
            fields.add(Long.toString(d.getPosition()));
            fields.add(Long.toString(d.getLineNumber()));
            fields.add(Long.toString(d.getColumnNumber()));
            fields.add(message(d));
            fields.add(analysis ? "analysis" : begun ? "front" : "options");
            String code = d.getCode();
            fields.add(code != null && javacKeys.contains(code) ? "javac" : "other");
            fields.add(out == null ? "0" : Long.toString(out.getBuffer().length()));
            if (!analysis && d.getKind() == Diagnostic.Kind.ERROR) {
                frontErrors++;
            }
        }
    }

    private static final String NL = System.lineSeparator();

    static final class Trace {
        static final int PRELUDE = 0;
        static final int DISCOVER = 1;
        static final int WAIT = 2;
        static final int EMULATE = 3;
        static final int CLOSE = 4;
        private static final String[] PHASES = {"prelude", "discover", "wait", "emulate", "close"};
        private final long[] nanos = new long[PHASES.length];
        private final java.util.TreeMap<String, Long> counts = new java.util.TreeMap<>();
        private long last = System.nanoTime();
        AnnotatedRoots roots;
        String[] annotated;

        synchronized void mark(int phase) {
            long now = System.nanoTime();
            nanos[phase] += now - last;
            last = now;
        }

        synchronized void count(String name) {
            count(name, 1);
        }

        synchronized void count(String name, int more) {
            Long known = counts.get(name);
            counts.put(name, known == null ? more : known + more);
        }

        synchronized String[] phases() {
            List<String> out = new ArrayList<>();
            for (int i = 0; i < PHASES.length; i++) {
                if (nanos[i] > 0) {
                    out.add(PHASES[i]);
                    out.add(Long.toString(nanos[i]));
                }
            }
            return out.toArray(new String[0]);
        }

        synchronized String[] counts() {
            List<String> out = new ArrayList<>();
            for (Map.Entry<String, Long> e : counts.entrySet()) {
                out.add(e.getKey());
                out.add(Long.toString(e.getValue()));
            }
            return out.toArray(new String[0]);
        }
    }

    private static void trace(StringWriter out, String header, Throwable t) {
        PrintWriter writer = new PrintWriter(out);
        writer.print(header);
        t.printStackTrace(writer);
        writer.flush();
    }

    private static native void early(Object[] partial);

    private static native String[] present();

    private static native void err(byte[] bytes);

    static final class ErrForwarder extends java.io.OutputStream {
        @Override
        public void write(int b) {
            err(new byte[] {(byte) b});
        }

        @Override
        public void write(byte[] b, int off, int len) {
            err(Arrays.copyOfRange(b, off, off + len));
        }
    }



    private static boolean fromProcessor(Throwable t) {
        for (StackTraceElement frame : t.getStackTrace()) {
            String type = frame.getClassName();
            if (type.startsWith("com.sun.tools.javac.processing.JavacProcessingEnvironment")
                    && (frame.getMethodName().equals("callProcessor") || type.endsWith("$ProcessorState")
                    || frame.getMethodName().equals("discoverAndRunProcs"))) {
                return true;
            }
        }
        return false;
    }

    private static Object[] outputs(JavaFileManager initial, Context context, Collector collector) {
        JavaFileManager current = context == null ? null : context.get(JavaFileManager.class);
        if (current == null || initial == null || current == initial) {
            return null;
        }
        boolean lombok = current.getClass().getName().equals("lombok.javac.apt.InterceptingJavaFileManager");
        return new Object[] {current, lombok ? "lombok/Lombok" : "", collector};
    }

    static Object[] intercept(Object[] outputs, String[] names, byte[][] classes) {
        List<String> fields = ((Collector) outputs[2]).fields;
        Object[] out = new Object[names.length];
        for (int i = 0; i < names.length; i++) {
            int before = fields.size();
            byte[] written = null;
            String error = "";
            try {
                written = CachingJavacFileManager.intercept((JavaFileManager) outputs[0], names[i], classes[i]);
            } catch (java.io.IOException | RuntimeException e) {
                error = e.toString();
            }
            classes[i] = null;
            out[i] = new Object[] {written, error,
                fields.subList(before, fields.size()).toArray(new String[0])};
        }
        return out;
    }

    private static void pairs(Map<String, String> map, List<String> out) {
        for (Map.Entry<String, String> e : map.entrySet()) {
            out.add(e.getKey());
            out.add(e.getValue());
        }
    }

    private static Object[] result(String status, List<String> fields, RecordingFileManager fileManager,
            List<String> rewritten, List<int[]> origins, Object[] outputs, List<String> failures, String out,
            String stdout, Trace trace, String[] enters) {
        List<String> sources = fileManager == null ? List.of() : fileManager.sources;
        List<String> classes = fileManager == null ? List.of() : fileManager.classes;
        List<String> resources = fileManager == null ? List.of() : fileManager.resources;
        return new Object[] {
            status,
            fields.toArray(new String[0]),
            sources.toArray(new String[0]),
            classes.toArray(new String[0]),
            resources.toArray(new String[0]),
            out,
            stdout,
            rewritten.toArray(new String[0]),
            failures.toArray(new String[0]),
            trace == null ? new String[0] : trace.phases(),
            trace == null ? new String[0] : trace.counts(),
            origins.toArray(new int[0][]),
            outputs,
            trace == null || trace.annotated == null ? new String[0] : trace.annotated,
            enters
        };
    }

    private static java.lang.reflect.Method method(Class<?> type, String name, Class<?>... parameters)
            throws NoSuchMethodException {
        for (Class<?> c = type; c != null; c = c.getSuperclass()) {
            try {
                java.lang.reflect.Method m = c.getDeclaredMethod(name, parameters);
                m.setAccessible(true);
                return m;
            } catch (NoSuchMethodException e) {
                continue;
            }
        }
        throw new NoSuchMethodException(type.getName() + "." + name);
    }

    private static Object invoke(Object target, String name, Class<?>[] parameters, Object... args)
            throws ReflectiveOperationException {
        try {
            return method(target.getClass(), name, parameters).invoke(target, args);
        } catch (java.lang.reflect.InvocationTargetException e) {
            if (e.getCause() instanceof RuntimeException r) {
                throw r;
            }
            if (e.getCause() instanceof Error r) {
                throw r;
            }
            throw e;
        }
    }

    private static Object member(Object target, Class<?> owner, String name) throws ReflectiveOperationException {
        java.lang.reflect.Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        return field.get(target);
    }

    private static boolean errors(Collector collector) {
        for (int i = 0; i < collector.fields.size(); i += 10) {
            if (collector.fields.get(i).equals(Diagnostic.Kind.ERROR.name())) {
                return true;
            }
        }
        return false;
    }

    private static native void verdict(boolean host);

    private static native long backup();

    private static native boolean keep(long backup, String path);

    private static native void restore(long backup);

    static native String stamp(String path);

    private static volatile boolean stamps = true;

    static String stamp(Path path) {
        if (!stamps) {
            return null;
        }
        try {
            return stamp(path.toString());
        } catch (UnsatisfiedLinkError e) {
            stamps = false;
            return null;
        }
    }

    static native String exactPath(String path);

    private static volatile boolean exactPaths = java.io.File.separatorChar == '\\';

    static Path realPath(Path path, java.nio.file.LinkOption... options) throws java.io.IOException {
        if (exactPaths && path.getFileSystem() == java.nio.file.FileSystems.getDefault()) {
            try {
                String exact = exactPath(path.toAbsolutePath().toString());
                if (exact != null) {
                    return Path.of(exact);
                }
            } catch (UnsatisfiedLinkError e) {
                exactPaths = false;
            }
        }
        return path.toRealPath(options);
    }

    private static final String[] DROPPED = new String[0];

    private static boolean modules(com.sun.tools.javac.util.Options options) {
        String level = options.get(com.sun.tools.javac.main.Option.SOURCE);
        com.sun.tools.javac.code.Source source = level == null ? null : com.sun.tools.javac.code.Source.lookup(level);
        return com.sun.tools.javac.code.Source.Feature.MODULES.allowedInSource(
                source == null ? com.sun.tools.javac.code.Source.DEFAULT : source);
    }

    private static List<String> supportedTypes(com.sun.tools.javac.util.Context context,
            com.sun.tools.javac.util.Options options, StandardJavaFileManager fm, boolean modules) throws Exception {
        Object platform = context.get(Class.forName("com.sun.tools.javac.platform.PlatformDescription"));
        if (options.isSet(com.sun.tools.javac.main.Option.XPRINT)
                || fm.hasLocation(javax.tools.StandardLocation.ANNOTATION_PROCESSOR_MODULE_PATH)
                || platform != null && !platform.getClass().getName()
                        .startsWith("com.sun.tools.javac.platform.JDKPlatformProvider")) {
            return null;
        }
        javax.tools.StandardLocation location = fm.hasLocation(
                javax.tools.StandardLocation.ANNOTATION_PROCESSOR_PATH)
                        ? javax.tools.StandardLocation.ANNOTATION_PROCESSOR_PATH
                        : javax.tools.StandardLocation.CLASS_PATH;
        ClassLoader loader = fm instanceof CachingJavacFileManager cached
                ? cached.probeClassLoader(location)
                : fm.getClassLoader(location);
        if (loader == null) {
            return null;
        }
        try {
            List<Class<?>> types = new ArrayList<>();
            String names = options.get(com.sun.tools.javac.main.Option.PROCESSOR);
            if (names != null) {
                for (String name : names.split(",")) {
                    types.add(Class.forName(name, false, loader));
                }
            } else {
                java.util.ServiceLoader.load(javax.annotation.processing.Processor.class, loader).stream()
                        .forEach(provider -> types.add(provider.type()));
            }
            List<String> supported = new ArrayList<>();
            for (Class<?> type : types) {
                if (type.getModule().isNamed()
                        || !javax.annotation.processing.AbstractProcessor.class.isAssignableFrom(type)
                        || type.getMethod("getSupportedAnnotationTypes").getDeclaringClass()
                                != javax.annotation.processing.AbstractProcessor.class) {
                    return null;
                }
                javax.annotation.processing.SupportedAnnotationTypes declared =
                        type.getAnnotation(javax.annotation.processing.SupportedAnnotationTypes.class);
                if (declared == null) {
                    continue;
                }
                for (String value : declared.value()) {
                    if (value.equals("*") || !modules && value.indexOf('/') >= 0) {
                        return null;
                    }
                    supported.add(value);
                }
            }
            return types.isEmpty() ? null : supported;
        } finally {
            if (!(fm instanceof CachingJavacFileManager) && loader instanceof java.io.Closeable closeable) {
                closeable.close();
            }
        }
    }

    private static java.util.regex.Pattern pattern(boolean modules, String type) {
        String module;
        String name;
        int slash = type.indexOf('/');
        if (slash == -1) {
            module = modules ? ".*/" : "";
            name = type;
        } else {
            String moduleName = type.substring(0, slash);
            if (!javax.lang.model.SourceVersion.isName(moduleName)) {
                return null;
            }
            module = java.util.regex.Pattern.quote(moduleName + "/");
            name = type.substring(slash + 1);
        }
        if (!com.sun.tools.javac.util.MatchingUtils.isValidImportString(name)) {
            return null;
        }
        return java.util.regex.Pattern.compile(
                module + com.sun.tools.javac.util.MatchingUtils.validImportStringToPatternString(name));
    }

    private static boolean typeUseOnly(ClassLoader loader, String name) {
        try {
            Class<?> type = Class.forName(name, false, loader);
            java.lang.annotation.Target target = type.getAnnotation(java.lang.annotation.Target.class);
            return type.isAnnotation() && target != null && target.value().length > 0
                    && Arrays.stream(target.value()).allMatch(t -> t == java.lang.annotation.ElementType.TYPE_USE);
        } catch (Throwable e) {
            return false;
        }
    }

    private static boolean mentioned(List<String> types, String[] mentions, StandardJavaFileManager fm)
            throws java.io.IOException {
        ClassLoader loader = null;
        try {
            for (String type : types) {
                String name = type.substring(type.indexOf('/') + 1);
                if (!com.sun.tools.javac.util.MatchingUtils.isValidImportString(name)) {
                    continue;
                }
                java.util.regex.Pattern pattern =
                        com.sun.tools.javac.util.MatchingUtils.validImportStringToPattern(name);
                for (String mention : mentions) {
                    boolean certain = mention.startsWith("+");
                    String candidate = certain ? mention.substring(1) : mention;
                    if (!pattern.matcher(candidate).matches()) {
                        continue;
                    }
                    if (certain) {
                        return true;
                    }
                    if (loader == null) {
                        loader = fm instanceof CachingJavacFileManager cached
                                ? cached.probeClassLoader(javax.tools.StandardLocation.CLASS_PATH)
                                : fm.getClassLoader(javax.tools.StandardLocation.CLASS_PATH);
                    }
                    if (loader == null || !typeUseOnly(loader, candidate)) {
                        return true;
                    }
                }
            }
            return false;
        } finally {
            if (!(fm instanceof CachingJavacFileManager) && loader instanceof java.io.Closeable closeable) {
                closeable.close();
            }
        }
    }

    private static boolean matches(List<String> types, boolean modules, String[] present) {
        List<java.util.regex.Pattern> patterns = new ArrayList<>();
        for (String type : types) {
            java.util.regex.Pattern pattern = pattern(modules, type);
            if (pattern != null) {
                patterns.add(pattern);
            }
        }
        int count = Integer.parseInt(present[0]);
        List<String> keys = new ArrayList<>();
        for (int i = 0; i < count; i++) {
            keys.add((modules ? present[1 + 2 * i] + "/" : "") + present[2 + 2 * i]);
        }
        if (keys.isEmpty()) {
            keys.add("");
        }
        for (String key : keys) {
            for (java.util.regex.Pattern pattern : patterns) {
                if (pattern.matcher(key).matches()) {
                    return true;
                }
            }
        }
        return false;
    }

    private static String[] decision(com.sun.tools.javac.util.Context context, StandardJavaFileManager fm,
            Trace trace) {
        List<String> types;
        boolean modules;
        try {
            com.sun.tools.javac.util.Options options = com.sun.tools.javac.util.Options.instance(context);
            modules = modules(options);
            types = supportedTypes(context, options, fm, modules);
        } catch (Throwable e) {
            trace.mark(Trace.DISCOVER);
            trace.count(failure("host.discover", e));
            return null;
        }
        trace.mark(Trace.DISCOVER);
        if (types == null) {
            trace.count("host.unsupported-processors");
            return null;
        }
        String[] mentions = present();
        trace.mark(Trace.WAIT);
        if (mentions == null) {
            return DROPPED;
        }
        AnnotatedRoots roots = null;
        if (mentions.length > 0 && mentions[0].equals(AnnotatedRoots.MARK)) {
            roots = new AnnotatedRoots(mentions);
            mentions = roots.mentions();
        }
        try {
            if (mentioned(types, mentions, fm)) {
                if (roots != null) {
                    int count = roots.select(types, fm instanceof CachingJavacFileManager cached
                            ? cached.probeClassLoader(javax.tools.StandardLocation.CLASS_PATH) : null);
                    if (count * 10L <= roots.size() * 7L) {
                        trace.roots = roots;
                    } else {
                        trace.count("full.most-units");
                    }
                }
                trace.mark(Trace.DISCOVER);
                trace.count("host.mentioned");
                return null;
            }
        } catch (Throwable e) {
            trace.mark(Trace.DISCOVER);
            trace.count(failure("host.mention", e));
            return null;
        }
        trace.mark(Trace.DISCOVER);
        verdict(false);
        String[] present = present();
        trace.mark(Trace.WAIT);
        if (present == null) {
            return DROPPED;
        }
        if (present.length == 0) {
            trace.count("host.not-quiet");
            return null;
        }
        if (matches(types, modules, present)) {
            trace.mark(Trace.DISCOVER);
            trace.count("host.present");
            return null;
        }
        trace.mark(Trace.DISCOVER);
        return present;
    }

    private static boolean deferredErrors(Object handler) throws ReflectiveOperationException {
        for (Object d : (Iterable<?>) invoke(handler, "getDiagnostics", new Class<?>[0])) {
            if (((Diagnostic<?>) d).getKind() == Diagnostic.Kind.ERROR) {
                return true;
            }
        }
        return false;
    }

    static final class ProbeAbort extends RuntimeException {
        ProbeAbort() {
            super(null, null, false, false);
        }
    }

    static final class Tripwire implements TaskListener {
        volatile boolean tripped;

        void trip() {
            tripped = true;
            throw new ProbeAbort();
        }

        @Override
        public void started(TaskEvent e) {
            if (e.getKind() == TaskEvent.Kind.PARSE || e.getKind() == TaskEvent.Kind.ENTER) {
                trip();
            }
        }
    }

    static final class GuardedFiles extends javax.tools.ForwardingJavaFileManager<javax.tools.JavaFileManager> {
        final Tripwire trip;

        GuardedFiles(javax.tools.JavaFileManager files, Tripwire trip) {
            super(files);
            this.trip = trip;
        }

        @Override
        public JavaFileObject getJavaFileForOutput(javax.tools.JavaFileManager.Location location, String className, JavaFileObject.Kind kind,
                javax.tools.FileObject sibling) {
            trip.trip();
            return null;
        }

        @Override
        public javax.tools.FileObject getFileForOutput(javax.tools.JavaFileManager.Location location, String packageName, String relativeName,
                javax.tools.FileObject sibling) throws java.io.IOException {
            return readOnly(super.getFileForOutput(location, packageName, relativeName, sibling));
        }

        @Override
        public JavaFileObject getJavaFileForOutputForOriginatingFiles(javax.tools.JavaFileManager.Location location, String className,
                JavaFileObject.Kind kind, javax.tools.FileObject... originatingFiles) {
            trip.trip();
            return null;
        }

        @Override
        public javax.tools.FileObject getFileForOutputForOriginatingFiles(javax.tools.JavaFileManager.Location location, String packageName,
                String relativeName, javax.tools.FileObject... originatingFiles) throws java.io.IOException {
            return readOnly(super.getFileForOutputForOriginatingFiles(location, packageName, relativeName, originatingFiles));
        }

        @Override
        public boolean isSameFile(javax.tools.FileObject a, javax.tools.FileObject b) {
            return super.isSameFile(unwrap(a), unwrap(b));
        }

        private static javax.tools.FileObject unwrap(javax.tools.FileObject file) {
            return file instanceof ReadOnly wrapper ? wrapper.inner() : file;
        }

        static class ReadOnly extends javax.tools.ForwardingFileObject<javax.tools.FileObject> {
            final Tripwire trip;

            ReadOnly(javax.tools.FileObject file, Tripwire trip) {
                super(file);
                this.trip = trip;
            }

            javax.tools.FileObject inner() {
                return fileObject;
            }

            @Override
            public java.io.OutputStream openOutputStream() {
                trip.trip();
                return null;
            }

            @Override
            public java.io.Writer openWriter() {
                trip.trip();
                return null;
            }

            @Override
            public boolean delete() {
                trip.trip();
                return false;
            }
        }

        private javax.tools.FileObject readOnly(javax.tools.FileObject file) {
            return file == null ? null : new ReadOnly(file, trip);
        }
    }

    private static volatile PrintStream capturing;

    static final class Routed extends java.io.OutputStream {
        final PrintStream original;
        final Thread owner = Thread.currentThread();
        final ByteArrayOutputStream buffer = new ByteArrayOutputStream();
        final boolean out;
        final PrintStream stream;
        volatile boolean restored;
        final PrintStream root;

        Routed(boolean out, PrintStream root) {
            this.out = out;
            this.original = out ? System.out : System.err;
            this.root = root == null ? original : root;
            this.stream = new PrintStream(this, true, original.charset());
            if (out) {
                System.setOut(stream);
            } else {
                System.setErr(stream);
            }
        }

        @Override
        public void write(int b) {
            if (!restored && Thread.currentThread() == owner) {
                buffer.write(b);
            } else {
                target().write(b);
            }
        }

        @Override
        public void write(byte[] b, int off, int len) {
            if (!restored && Thread.currentThread() == owner) {
                buffer.write(b, off, len);
            } else {
                target().write(b, off, len);
            }
        }

        @Override
        public void flush() {
            target().flush();
        }

        private PrintStream target() {
            if (!restored || !out) {
                return original;
            }
            PrintStream live = capturing;
            return live != null ? live : root;
        }

        void restore() {
            stream.flush();
            restored = true;
            if ((out ? System.out : System.err) == stream) {
                if (out) {
                    System.setOut(original);
                } else {
                    System.setErr(original);
                }
            }
        }

        void replay() {
            original.write(buffer.toByteArray(), 0, buffer.size());
            original.flush();
        }
    }

    private static boolean skip(JavacTaskImpl impl, StandardJavaFileManager standard, String[] present,
            Trace trace) {
        com.sun.tools.javac.util.Context context = impl.getContext();
        Tripwire trip = new Tripwire();
        try {
            if (context.get(JavacElements.class) == null) {
                context.put(JavacElements.class, (com.sun.tools.javac.util.Context.Factory<JavacElements>) c ->
                        new FastElements(c, standard, present, trace));
            } else {
                trace.count("elements.preexisting");
            }
            method(JavacTaskImpl.class, "prepareCompiler", boolean.class).invoke(impl, true);
            java.lang.reflect.Field pending = JavacTaskImpl.class.getDeclaredField("notYetEntered");
            pending.setAccessible(true);
            com.sun.tools.javac.main.JavaCompiler compiler = com.sun.tools.javac.main.JavaCompiler.instance(context);
            boolean[] modulesReady = {false};
            pending.set(impl, new java.util.HashMap<Object, Object>() {
                @Override
                public boolean isEmpty() {
                    if (!modulesReady[0]) {
                        modulesReady[0] = true;
                        compiler.initModules(com.sun.tools.javac.util.List.nil());
                        guard(context, present, trip);
                    }
                    return true;
                }
            });
            impl.addTaskListener(trip);
        } catch (Throwable e) {
            trace.mark(Trace.EMULATE);
            trace.count(failure("skip.prepare", e));
            return false;
        }
        com.sun.tools.javac.main.JavaCompiler javac = com.sun.tools.javac.main.JavaCompiler.instance(context);
        boolean skipped;
        try {
            skipped = emulate(context, javac, present, trip, trace);
            if (trip.tripped) {
                trace.count("skip.tripped");
                skipped = false;
            }
        } catch (Throwable e) {
            trace.count(trip.tripped ? "skip.tripped" : failure("skip.emulate", e));
            skipped = false;
        }
        trace.mark(Trace.EMULATE);
        try {
            javac.close();
        } catch (Throwable e) {
            trace.count(failure("skip.close", e));
            skipped = false;
        }
        trace.mark(Trace.CLOSE);
        return skipped;
    }

    private static String failure(String step, Throwable e) {
        Throwable cause = e instanceof java.lang.reflect.InvocationTargetException invocation
                && invocation.getCause() != null ? invocation.getCause() : e;
        return step + "." + cause.getClass().getSimpleName();
    }

    private static void guard(com.sun.tools.javac.util.Context context, String[] present, Tripwire trip) {
        com.sun.tools.javac.code.Symtab syms = com.sun.tools.javac.code.Symtab.instance(context);
        com.sun.tools.javac.util.Names names = com.sun.tools.javac.util.Names.instance(context);
        com.sun.tools.javac.code.Symbol.ModuleSymbol module = com.sun.tools.javac.code.Source.Feature.MODULES
                .allowedInSource(com.sun.tools.javac.code.Source.instance(context)) ? syms.unnamedModule : syms.noModule;
        for (int i = 1 + 2 * Integer.parseInt(present[0]); i < present.length; i++) {
            String entry = present[i];
            com.sun.tools.javac.util.Name name = names.fromString(entry.substring(2));
            com.sun.tools.javac.code.Symbol guard = entry.startsWith("C:") ? syms.enterClass(module, name)
                    : syms.enterPackage(module, name);
            guard.completer = sym -> trip.trip();
            if (entry.startsWith("C:")
                    && guard.owner instanceof com.sun.tools.javac.code.Symbol.PackageSymbol) {
                guard.owner.completer = sym -> trip.trip();
            }
        }
    }

    static final class ClassFileObject implements JavaFileObject {
        private final ClasspathIndex.Entry entry;

        ClassFileObject(ClasspathIndex.Entry entry) {
            this.entry = entry;
        }

        @Override
        public URI toUri() {
            return entry.uri();
        }

        @Override
        public String getName() {
            return entry.qualifiedName;
        }

        @Override
        public InputStream openInputStream() throws java.io.IOException {
            return entry.openStream();
        }

        @Override
        public OutputStream openOutputStream() {
            throw new UnsupportedOperationException();
        }

        @Override
        public Reader openReader(boolean ignoreEncodingErrors) {
            throw new UnsupportedOperationException();
        }

        @Override
        public CharSequence getCharContent(boolean ignoreEncodingErrors) {
            throw new UnsupportedOperationException();
        }

        @Override
        public Writer openWriter() {
            throw new UnsupportedOperationException();
        }

        @Override
        public long getLastModified() {
            return entry.modified;
        }

        @Override
        public boolean delete() {
            return false;
        }

        @Override
        public Kind getKind() {
            return Kind.CLASS;
        }

        @Override
        public boolean isNameCompatible(String simpleName, Kind kind) {
            if (kind != Kind.CLASS) {
                return false;
            }
            return entry.qualifiedName.equals(simpleName)
                    || entry.qualifiedName.endsWith("." + simpleName);
        }

        @Override
        public NestingKind getNestingKind() {
            return null;
        }

        @Override
        public Modifier getAccessLevel() {
            return null;
        }
    }

    private static final StandardLocation[] MODULE_LOCATIONS = {
        StandardLocation.MODULE_PATH,
        StandardLocation.UPGRADE_MODULE_PATH,
        StandardLocation.PATCH_MODULE_PATH,
        StandardLocation.MODULE_SOURCE_PATH,
        StandardLocation.ANNOTATION_PROCESSOR_MODULE_PATH,
    };

    static final class FastElements extends JavacElements {
        private final com.sun.tools.javac.util.Context context;
        private final com.sun.tools.javac.code.Symtab syms;
        private final com.sun.tools.javac.util.Names names;
        private final StandardJavaFileManager standard;
        private final java.util.Set<String> guardedClasses = new java.util.HashSet<>();
        private final java.util.Set<String> guardedPackages = new java.util.HashSet<>();
        private final boolean fast;
        private final boolean release;
        private final int version;
        private final Path ctSym;
        private final java.util.Map<String, Boolean> bootClasses = new java.util.HashMap<>();
        private final java.util.Map<String, Boolean> platformPackages = new java.util.HashMap<>();
        private final java.util.Map<String, Symbol.ClassSymbol> platformSymbols = new java.util.HashMap<>();
        private final ClasspathIndex.Session session = new ClasspathIndex.Session();
        private final boolean explicitSourcePath;
        private final Trace trace;
        private List<Path> classpath;
        private List<Path> sourcepath;
        private boolean sourceLoaded;
        private ClasspathIndex.Classpath snapshot;
        private boolean loaded;
        private boolean entered;

        FastElements(com.sun.tools.javac.util.Context context, StandardJavaFileManager standard, String[] present,
                Trace trace) {
            super(context);
            this.trace = trace;
            this.context = context;
            this.syms = com.sun.tools.javac.code.Symtab.instance(context);
            this.names = com.sun.tools.javac.util.Names.instance(context);
            this.standard = standard;
            boolean ok = standard != null && present != null;
            boolean explicitSourcePath = false;
            if (ok) {
                try {
                    int count = Integer.parseInt(present[0]);
                    for (int i = 1 + 2 * count; i < present.length; i++) {
                        String entry = present[i];
                        if (entry.startsWith("C:")) {
                            guardedClasses.add(entry.substring(2));
                        } else if (entry.startsWith("P:")) {
                            String pkg = entry.substring(2);
                            if (pkg.isEmpty()) {
                                ok = false;
                            } else {
                                guardedPackages.add(pkg);
                            }
                        } else {
                            ok = false;
                        }
                    }
                } catch (RuntimeException e) {
                    ok = false;
                }
            }
            ok = ok && Source.Feature.MODULES.allowedInSource(Source.instance(context));
            ok = ok && moduleFree();
            if (ok) {
                try {
                    explicitSourcePath = standard.hasLocation(StandardLocation.SOURCE_PATH);
                } catch (Throwable e) {
                    ok = false;
                }
            }
            int target = 0;
            boolean hasRelease = true;
            Path ctSymPath = null;
            try {
                com.sun.tools.javac.util.Options options =
                        com.sun.tools.javac.util.Options.instance(context);
                if (options.isSet(com.sun.tools.javac.main.Option.SYSTEM)
                        || options.isSet(com.sun.tools.javac.main.Option.MODULE)
                        || options.isSet(com.sun.tools.javac.main.Option.ADD_MODULES)
                        || options.isSet(com.sun.tools.javac.main.Option.LIMIT_MODULES)
                        || options.isSet(com.sun.tools.javac.main.Option.BOOT_CLASS_PATH)
                        || options.isSet(com.sun.tools.javac.main.Option.XBOOTCLASSPATH)
                        || options.isSet(com.sun.tools.javac.main.Option.XBOOTCLASSPATH_PREPEND)
                        || options.isSet(com.sun.tools.javac.main.Option.XBOOTCLASSPATH_APPEND)
                        || options.isSet(com.sun.tools.javac.main.Option.EXTDIRS)
                        || options.isSet(com.sun.tools.javac.main.Option.ENDORSEDDIRS)
                        || options.isSet(com.sun.tools.javac.main.Option.PROFILE)) {
                    ok = false;
                }
                target = Integer.parseInt(Target.instance(context).multiReleaseValue());
                hasRelease = options.isSet(com.sun.tools.javac.main.Option.RELEASE);
                if (hasRelease) {
                    String system = options.get(com.sun.tools.javac.main.Option.SYSTEM);
                    String home = system != null ? system : System.getProperty("java.home");
                    if (home != null && !home.equals("none")) {
                        ctSymPath = Path.of(home).resolve("lib").resolve("ct.sym");
                    }
                    if (ctSymPath == null || !Files.isRegularFile(ctSymPath)) {
                        ok = false;
                    }
                }
            } catch (RuntimeException e) {
                ok = false;
            }
            this.version = target;
            this.release = hasRelease;
            this.ctSym = ctSymPath;
            this.explicitSourcePath = explicitSourcePath;
            this.fast = ok;
            if (!ok) {
                trace.count("elements.disabled");
            }
        }

        private boolean moduleFree() {
            try {
                for (StandardLocation location : MODULE_LOCATIONS) {
                    if (standard.hasLocation(location)) {
                        return false;
                    }
                }
                return true;
            } catch (Throwable e) {
                return false;
            }
        }

        private List<Path> classpath() {
            if (!loaded) {
                loaded = true;
                try {
                    Iterable<? extends Path> paths = standard.getLocationAsPaths(StandardLocation.CLASS_PATH);
                    if (paths != null) {
                        List<Path> list = new ArrayList<>();
                        for (Path path : paths) {
                            list.add(path);
                        }
                        classpath = list;
                    }
                } catch (Throwable e) {
                    classpath = null;
                }
            }
            return classpath;
        }

        private List<Path> sourcepath() {
            if (!sourceLoaded) {
                sourceLoaded = true;
                if (!explicitSourcePath) {
                    sourcepath = List.of();
                } else {
                    try {
                        Iterable<? extends Path> paths =
                                standard.getLocationAsPaths(StandardLocation.SOURCE_PATH);
                        if (paths != null) {
                            List<Path> list = new ArrayList<>();
                            for (Path path : paths) {
                                list.add(path);
                            }
                            sourcepath = list;
                        }
                    } catch (Throwable e) {
                        sourcepath = null;
                    }
                }
            }
            return sourcepath;
        }

        private ClasspathIndex.Classpath snapshot() {
            List<Path> paths = classpath();
            List<Path> sources = sourcepath();
            if (paths == null || sources == null) {
                return null;
            }
            if (snapshot == null) {
                snapshot = new ClasspathIndex.Classpath(paths, sources, !explicitSourcePath);
            }
            return snapshot;
        }

        private boolean guarded(String name) {
            if (guardedClasses.contains(name)) {
                return true;
            }
            for (String type : guardedClasses) {
                if (name.startsWith(type) && name.length() > type.length()
                        && name.charAt(type.length()) == '.') {
                    return true;
                }
            }
            for (String pkg : guardedPackages) {
                if (name.equals(pkg)
                        || (name.startsWith(pkg) && name.length() > pkg.length()
                                && name.charAt(pkg.length()) == '.')) {
                    return true;
                }
            }
            return false;
        }

        private void ensureEntered() {
            if (entered) {
                return;
            }
            entered = true;
            com.sun.source.util.JavacTask task = context.get(com.sun.source.util.JavacTask.class);
            if (task instanceof JavacTaskImpl impl) {
                impl.ensureEntered();
            }
        }

        private static List<String> binaryNames(String name) {
            String[] parts = name.split("\\.");
            List<String> out = new ArrayList<>();
            out.add(name);
            for (int split = 0; split < parts.length - 1; split++) {
                StringBuilder binary = new StringBuilder();
                for (int i = 0; i < split; i++) {
                    if (i > 0) {
                        binary.append('.');
                    }
                    binary.append(parts[i]);
                }
                if (split > 0) {
                    binary.append('.');
                }
                for (int i = split; i < parts.length; i++) {
                    if (i > split) {
                        binary.append('$');
                    }
                    binary.append(parts[i]);
                }
                out.add(binary.toString());
            }
            return out;
        }

        private boolean platformClass(String name) {
            Boolean cached = bootClasses.get(name);
            if (cached != null) {
                return cached;
            }
            boolean found = bootClass(name)
                    || (release && ctSym != null
                            && ClasspathIndex.ctSymContains(session, ctSym, name));
            bootClasses.put(name, found);
            return found;
        }

        private static boolean bootClass(String name) {
            ClassLoader loader = ClassLoader.getSystemClassLoader();
            for (String binary : binaryNames(name)) {
                int dot = binary.lastIndexOf('.');
                if (dot <= 0 || !ClasspathIndex.bootPackage(binary.substring(0, dot))) {
                    continue;
                }
                try {
                    Module module = Class.forName(binary, false, loader).getModule();
                    if (module.isNamed() && ModuleLayer.boot().modules().contains(module)) {
                        return true;
                    }
                } catch (ClassNotFoundException | LinkageError | RuntimeException e) {
                }
            }
            return false;
        }

        private static String packageName(String name) {
            int dot = name.lastIndexOf('.');
            return dot < 0 ? "" : name.substring(0, dot);
        }

        private boolean platformPackage(String packageName) {
            if (packageName.isEmpty()) {
                return false;
            }
            Boolean cached = platformPackages.get(packageName);
            if (cached != null) {
                return cached;
            }
            boolean found = ClasspathIndex.bootPackage(packageName)
                    || (release && ctSym != null
                            && ClasspathIndex.ctSymContainsPackage(session, ctSym, packageName));
            platformPackages.put(packageName, found);
            return found;
        }

        private void ensurePackageCompleter(Symbol.PackageSymbol pkg) {
            Symbol.Completer original = pkg.completer;
            if (original == null || original == Symbol.Completer.NULL_COMPLETER) {
                return;
            }
            pkg.completer = owner -> {
                if (!(owner instanceof Symbol.PackageSymbol p)) {
                    original.complete(owner);
                    return;
                }
                boolean done = false;
                ClasspathIndex.Classpath paths = snapshot();
                if (paths != null && fast) {
                    try {
                        ClasspathIndex.PackageResult result =
                                ClasspathIndex.packageClasses(session, paths, p.fullname.toString(), version);
                        if (!result.fallback) {
                            populatePackage(p, result);
                            done = true;
                        }
                    } catch (Throwable e) {
                        trace.count(failure("packages.error", e));
                    }
                }
                if (done) {
                    trace.count("packages.fast");
                } else {
                    trace.count("packages.javac");
                    original.complete(p);
                }
            };
        }

        private void populatePackage(Symbol.PackageSymbol pkg, ClasspathIndex.PackageResult result) {
            if (pkg.members_field == null) {
                pkg.members_field = com.sun.tools.javac.code.Scope.WriteableScope.create(pkg);
            }
            Symbol.ModuleSymbol module = syms.unnamedModule;
            for (Symbol current = pkg; current instanceof Symbol.PackageSymbol p; current = p.owner) {
                p.flags_field |= com.sun.tools.javac.code.Flags.EXISTS;
            }
            for (ClasspathIndex.Entry member : result.classes) {
                com.sun.tools.javac.util.Name flat = names.fromString(member.qualifiedName);
                Symbol.ClassSymbol symbol = syms.getClass(module, flat);
                if (symbol == null) {
                    try {
                        symbol = syms.enterClass(module, flat);
                    } catch (Throwable e) {
                        continue;
                    }
                }
                if (symbol.classfile == null) {
                    symbol.classfile = new ClassFileObject(member);
                }
                if (symbol.owner == pkg) {
                    pkg.members_field.enterIfAbsent(symbol);
                }
            }
            if (result.packageInfo != null) {
                com.sun.tools.javac.util.Name flat = names.fromString(result.packageInfo.qualifiedName);
                Symbol.ClassSymbol symbol = syms.getClass(module, flat);
                if (symbol == null) {
                    try {
                        symbol = syms.enterClass(module, flat);
                    } catch (Throwable e) {
                        symbol = null;
                    }
                }
                if (symbol != null) {
                    if (symbol.classfile == null) {
                        symbol.classfile = new ClassFileObject(result.packageInfo);
                    }
                    pkg.package_info = symbol;
                }
            }
            pkg.flags_field |= com.sun.tools.javac.code.Flags.EXISTS;
        }

        private Symbol.ClassSymbol symbol(String name, ClasspathIndex.Entry entry) {
            Symbol.ModuleSymbol module = syms.unnamedModule;
            com.sun.tools.javac.util.Name flat = names.fromString(name);
            Symbol.ClassSymbol symbol = syms.getClass(module, flat);
            if (symbol == null) {
                symbol = syms.enterClass(module, flat);
            }
            if (symbol.classfile == null && symbol.members_field == null) {
                symbol.classfile = new ClassFileObject(entry);
            }
            if (symbol.owner instanceof Symbol.PackageSymbol pkg) {
                ensurePackageCompleter(pkg);
            }
            if (symbol.members_field == null) {
                symbol.complete();
            }
            if (symbol.exists() && name.equals(symbol.getQualifiedName().toString())) {
                return symbol;
            }
            return null;
        }

        private Symbol.ClassSymbol fallback(javax.lang.model.element.ModuleElement module,
                CharSequence name, boolean unbound, String reason) {
            trace.count("elements." + reason);
            return unbound ? super.getTypeElement(name) : super.getTypeElement(module, name);
        }

        @Override
        public Symbol.ClassSymbol getTypeElement(CharSequence name) {
            return lookup(null, name, true);
        }

        @Override
        public Symbol.ClassSymbol getTypeElement(javax.lang.model.element.ModuleElement module, CharSequence name) {
            module.getClass();
            return lookup(module, name, false);
        }

        private Symbol.ClassSymbol lookup(javax.lang.model.element.ModuleElement module,
                CharSequence name, boolean unbound) {
            if (!fast || name == null) {
                return fallback(module, name, unbound, "disabled");
            }
            String text = name.toString();
            if (text.indexOf('$') >= 0 || !javax.lang.model.SourceVersion.isName(text)) {
                return fallback(module, name, unbound, "name");
            }
            if (guarded(text)) {
                return fallback(module, name, unbound, "guarded");
            }
            if (!unbound && module != syms.unnamedModule) {
                return fallback(module, name, unbound, "module");
            }
            ensureEntered();
            boolean platformType = platformClass(text);
            if (platformType || platformPackage(packageName(text))) {
                if (unbound && platformType) {
                    Symbol.ClassSymbol cached = platformSymbols.get(text);
                    if (cached != null) {
                        trace.count("elements.fast");
                        return cached;
                    }
                    Symbol.ClassSymbol result = fallback(module, name, unbound, "platform");
                    if (result != null) {
                        platformSymbols.put(text, result);
                    }
                    return result;
                }
                return fallback(module, name, unbound, "platform");
            }
            ClasspathIndex.Classpath paths = snapshot();
            if (paths == null) {
                return fallback(module, name, unbound, "classpath");
            }
            try {
                boolean nestedNeeded = !release && unbound;
                ClasspathIndex.Lookup lookup =
                        ClasspathIndex.find(session, paths, text, version, nestedNeeded);
                if (lookup.entry != null) {
                    Symbol.ClassSymbol symbol = symbol(text, lookup.entry);
                    if (symbol != null) {
                        trace.count("elements.fast");
                        return symbol;
                    }
                    return fallback(module, name, unbound, "symbol");
                }
                if (!lookup.complete) {
                    return fallback(module, name, unbound, "incomplete");
                }
                if (nestedNeeded && lookup.nested == ClasspathIndex.Existence.ABSENT) {
                    trace.count("elements.fast");
                    return null;
                }
            } catch (Symbol.CompletionFailure failure) {
                trace.count("elements.failure");
                failure.dcfh.handleAPICompletionFailure(failure);
                return null;
            } catch (Throwable e) {
                return fallback(module, name, unbound, failure("error", e));
            }
            return fallback(module, name, unbound, "absent");
        }
    }

    private static boolean emulate(com.sun.tools.javac.util.Context context,
            com.sun.tools.javac.main.JavaCompiler javac, String[] present, Tripwire trip, Trace trace)
            throws ReflectiveOperationException {
        com.sun.tools.javac.util.Log log = com.sun.tools.javac.util.Log.instance(context);
        Object handler = member(javac, com.sun.tools.javac.main.JavaCompiler.class, "deferredDiagnosticHandler");
        if (!(Boolean) member(javac, com.sun.tools.javac.main.JavaCompiler.class, "processAnnotations")
                || log.nerrors > 0 || handler == null || deferredErrors(handler)) {
            trace.count("skip.setup");
            return false;
        }
        com.sun.tools.javac.processing.JavacProcessingEnvironment env =
                com.sun.tools.javac.processing.JavacProcessingEnvironment.instance(context);
        com.sun.tools.javac.code.Symtab syms = com.sun.tools.javac.code.Symtab.instance(context);
        com.sun.tools.javac.util.Names names = com.sun.tools.javac.util.Names.instance(context);
        boolean modules = com.sun.tools.javac.code.Source.Feature.MODULES
                .allowedInSource(com.sun.tools.javac.code.Source.instance(context));
        int count = Integer.parseInt(present[0]);
        Object filer = env.getFiler();
        java.lang.reflect.Field files = filer.getClass().getDeclaredField("fileManager");
        files.setAccessible(true);
        files.set(filer, new GuardedFiles((javax.tools.JavaFileManager) files.get(filer), trip));
        Set<javax.lang.model.element.TypeElement> annotations = new java.util.LinkedHashSet<>();
        for (int i = 0; i < count; i++) {
            String module = present[1 + 2 * i];
            String qualified = present[2 + 2 * i];
            com.sun.tools.javac.code.Symbol.ModuleSymbol owner = !modules ? syms.noModule
                    : module.isEmpty() ? syms.unnamedModule : syms.enterModule(names.fromString(module));
            int dot = qualified.lastIndexOf('.');
            com.sun.tools.javac.code.Symbol.PackageSymbol pkg = new com.sun.tools.javac.code.Symbol.PackageSymbol(
                    names.fromString(qualified.substring(0, dot)), syms.rootPackage);
            pkg.modle = owner;
            annotations.add(new com.sun.tools.javac.code.Symbol.ClassSymbol(0,
                    names.fromString(qualified.substring(dot + 1)), pkg));
        }
        com.sun.tools.javac.util.List<Object> nil = com.sun.tools.javac.util.List.nil();
        invoke(env, "discoverAndRunProcs", new Class<?>[] {Set.class, com.sun.tools.javac.util.List.class,
            com.sun.tools.javac.util.List.class, com.sun.tools.javac.util.List.class}, annotations, nil, nil, nil);
        if (trip.tripped) {
            return false;
        }
        if (log.nerrors > 0 || deferredErrors(handler)) {
            trace.count("skip.errors");
            return false;
        }
        if (!((java.util.Collection<?>) member(filer, filer.getClass(), "fileObjectHistory")).isEmpty()) {
            trace.count("skip.generated");
            return false;
        }
        try {
            invoke(javac, "reportDeferredDiagnosticAndClearHandler", new Class<?>[0]);
        } catch (NoSuchMethodException e) {
            invoke(handler, "reportDeferredDiagnostics", new Class<?>[0]);
            log.popDiagnosticHandler((com.sun.tools.javac.util.Log.DiagnosticHandler) handler);
            java.lang.reflect.Field field = com.sun.tools.javac.main.JavaCompiler.class
                    .getDeclaredField("deferredDiagnosticHandler");
            field.setAccessible(true);
            field.set(javac, null);
        }
        invoke(filer, "warnIfUnclosedFiles", new Class<?>[0]);
        invoke(env, "warnIfUnmatchedOptions", new Class<?>[0]);
        env.close();
        return true;
    }

    private static boolean werror(String[] options, Collector collector) {
        boolean werror = Arrays.stream(options).anyMatch(o -> o.equals("-Werror") || o.startsWith("-Werror:"));
        for (int i = 0; werror && i < collector.fields.size(); i += 10) {
            String kind = collector.fields.get(i);
            if (kind.equals(Diagnostic.Kind.WARNING.name()) || kind.equals(Diagnostic.Kind.MANDATORY_WARNING.name())) {
                return true;
            }
        }
        return false;
    }

    public static Object[] probe(String[] options, String[] files, boolean capture, boolean forwardErr) {
        return process(options, files, new String[0], capture, forwardErr, true, new Trace());
    }

    public static Object[] process(String[] options, String[] files, String[] classNames, boolean capture,
            boolean forwardErr) {
        return process(options, files, classNames, capture, forwardErr, false, null);
    }

    private static Object[] process(String[] options, String[] files, String[] classNames, boolean capture,
            boolean forwardErr, boolean probe, Trace trace) {
        JavaCompiler compiler = ToolProvider.getSystemJavaCompiler();
        Collector collector = new Collector();
        StringWriter out = new StringWriter();
        collector.out = out;
        if (compiler == null) {
            return new Object[] {"unavailable", new String[0], new String[0], new String[0], new String[0], "", "",
                new String[0], new String[0], new String[0], new String[0], new int[0][], null};
        }
        String status = "abnormal";
        boolean skipping = false;
        Routed[] routed = null;
        AnnotatedRoots roots = null;
        long backup = 0;
        boolean changed = true;
        boolean[] sent = {false};
        int[] marks = new int[3];
        List<String> rewritten = new ArrayList<>();
        List<int[]> origins = new ArrayList<>();
        Object[] outputs = null;
        List<String> failures = new ArrayList<>();
        RecordingFileManager fileManager = new RecordingFileManager();
        StandardJavaFileManager standard = null;
        PrintStream savedOut = System.out;
        ByteArrayOutputStream stdout = new ByteArrayOutputStream();
        PrintStream outer = capturing;
        if (capture) {
            System.setOut(new PrintStream(stdout, true));
            capturing = System.out;
        }
        PrintStream savedErr = System.err;
        if (forwardErr) {
            System.setErr(new PrintStream(new ErrForwarder(), true, savedErr.charset()));
        }
        try {
            try {
                standard = CachingJavacFileManager.create(collector);
            } catch (Throwable e) {
                if (trace != null) {
                    trace.count(failure("files.create", e));
                }
                standard = null;
            }
            if (standard == null) {
                standard = compiler.getStandardFileManager(collector, null, null);
            }
            collector.outputs = fileManager;
            Iterable<? extends JavaFileObject> units = standard.getJavaFileObjects(files);
            JavaCompiler.CompilationTask task = compiler.getTask(out, standard, collector,
                    Arrays.asList(options), classNames.length == 0 ? null : Arrays.asList(classNames), units);
            if (task instanceof com.sun.tools.javac.api.BasicJavacTask basic) {
                collector.context = basic.getContext();
                collector.discovered = Arrays.asList(options).contains(OptionalLombok.OPTION);
                if (standard instanceof CachingJavacFileManager cached) {
                    cached.installFSInfo(basic.getContext());
                    cached.configure(basic.getContext(), ProcessorLoaders.mode(!capture));
                    collector.files = cached;
                }
            }
            if (task instanceof JavacTask javacTask) {
                javacTask.addTaskListener(collector);
            }
            String[] present = null;
            if (probe && task instanceof JavacTaskImpl impl) {
                trace.mark(Trace.PRELUDE);
                present = decision(impl.getContext(), standard, trace);
            }
            if (present == DROPPED) {
                status = "dropped";
            } else if (present != null) {
                routed = new Routed[] {new Routed(true, capture ? savedOut : null), new Routed(false, null)};
                skipping = true;
                try {
                    status = task instanceof JavacTaskImpl impl && skip(impl, standard, present, trace) ? "skip"
                            : "fallback";
                } finally {
                    routed[1].restore();
                    routed[0].restore();
                }
            } else {
                Reemitter reemitter = null;
                if (task instanceof JavacTask javacTask) {
                    reemitter = new Reemitter(javacTask);
                    if (reemitter.available()) {
                        javacTask.addTaskListener(reemitter);
                        collector.listeners++;
                    } else {
                        reemitter = null;
                    }
                }
                Reemitter edits = reemitter;
                Context context = collector.context;
                JavaFileManager initial = context == null || !(standard instanceof CachingJavacFileManager) ? null
                        : context.get(JavaFileManager.class);
                RecordingFileManager recorded = fileManager;
                Trace reported = trace;
                collector.onAnalysis = () -> {
                    if (collector.frontErrors > 0) {
                        return;
                    }
                    List<String> done = new ArrayList<>();
                    List<String> failed = new ArrayList<>();
                    if (edits != null) {
                        pairs(edits.results(), done);
                        pairs(edits.failures, failed);
                    }
                    System.out.flush();
                    early(result("ok", new ArrayList<>(collector.fields), recorded, done,
                            edits == null ? List.of() : edits.origins, outputs(initial, context, collector), failed,
                            out.toString(), stdout.toString(), reported, collector.enters()));
                    sent[0] = true;
                    marks[0] = collector.fields.size();
                    marks[1] = out.getBuffer().length();
                    marks[2] = stdout.size();
                };
                if (standard instanceof CachingJavacFileManager cached) {
                    cached.intercepted = () -> {
                        Object[] replaced = outputs(initial, context, collector);
                        return replaced != null && replaced[1].equals("");
                    };
                }
                collector.synthesizeGenerate = Arrays.asList(options).contains("-XDmerapi.synthesizeGenerate=true");
                if (probe) {
                    verdict(true);
                }
                if (trace != null && trace.roots != null && task instanceof JavacTaskImpl impl
                        && standard instanceof CachingJavacFileManager cached) {
                    AnnotatedRoots chosen = trace.roots;
                    trace.roots = null;
                    long id = backup();
                    cached.outputs = path -> {
                        if (path.getFileSystem() != java.nio.file.FileSystems.getDefault()
                                || !keep(id, path.toAbsolutePath().toString())) {
                            throw chosen.refuse("output");
                        }
                    };
                    backup = id;
                    roots = chosen;
                    roots.restrict(impl);
                    collector.roots = roots;
                    routed = new Routed[] {new Routed(true, capture ? savedOut : null), new Routed(false, null)};
                }
                Main.Result outcome;
                try {
                    outcome = task instanceof JavacTaskImpl impl ? impl.doCall()
                            : task.call() ? Main.Result.OK : Main.Result.ERROR;
                } finally {
                    if (roots != null) {
                        routed[1].restore();
                        routed[0].restore();
                    }
                }
                boolean success = outcome.isOK();
                if (fileManager.error != null) {
                    throw new IllegalStateException("Merapi cannot read the files written by the Filer: "
                            + fileManager.error);
                }
                boolean parallel = Arrays.asList(options).contains("-XDshould-stop.ifNoError=FLOW");
                status = switch (outcome) {
                    case ABNORMAL -> "abnormal";
                    case SYSERR -> "syserr";
                    default -> success || collector.werror || (parallel && collector.analysis && collector.frontErrors == 0) ? "ok"
                            : "error";
                };
                if (keysError != null) {
                    out.write("warning: Merapi cannot read javac's diagnostic keys (" + keysError
                            + "); javac's diagnostics from the host may be reported twice" + NL);
                }
                if (reemitter != null && (status.equals("ok") || status.equals("error")) && !sent[0]) {
                    pairs(reemitter.results(), rewritten);
                    origins.addAll(reemitter.origins);
                    pairs(reemitter.failures, failures);
                    outputs = outputs(initial, context, collector);
                    changed = reemitter.changed();
                }
            }
        } catch (IllegalArgumentException e) {
            out.write(e.getMessage() == null ? e.toString() : e.getMessage());
            out.write(NL);
            status = "usage";
        } catch (IllegalStateException e) {
            Throwable cause = e.getCause();
            boolean resource = cause instanceof OutOfMemoryError || cause instanceof StackOverflowError;
            boolean fatal = cause != null && cause.getClass().getName().equals("com.sun.tools.javac.util.FatalError");
            status = resource || fatal ? "syserr" : "abnormal";
            if (cause == null) {
                trace(out, "", e);
                status = "abnormal";
            }
        } catch (RuntimeException e) {
            if (e.getClass() == RuntimeException.class && e.getCause() != null && fromProcessor(e.getCause())) {
                trace(out, NL + NL + "An annotation processor threw an uncaught exception." + NL
                        + "Consult the following stack trace for details." + NL, e.getCause());
                status = "syserr";
            } else {
                trace(out, "Exception in thread \"main\" ", e);
                status = "uncaught";
            }
        } catch (OutOfMemoryError | StackOverflowError e) {
            trace(out, NL + NL + "The system is out of resources." + NL
                    + "Consult the following stack trace for details." + NL, e);
            status = "syserr";
        } catch (Throwable e) {
            trace(out, "", e);
            status = "abnormal";
        } finally {
            System.out.flush();
            if (capture) {
                System.setOut(savedOut);
                capturing = outer;
            }
            if (forwardErr) {
                System.err.flush();
                System.setErr(savedErr);
            }
            if (standard instanceof CachingJavacFileManager cached && (status.equals("ok") || status.equals("skip"))
                    && !errors(collector)) {
                cached.reusable();
            }
            if (standard != null) {
                try {
                    standard.close();
                } catch (java.io.IOException e) {
                    out.write(e.toString());
                }
            }
            if (skipping) {
                trace.mark(Trace.CLOSE);
            }
        }
        if (roots != null) {
            String reason = roots.doubt();
            if (reason == null) {
                reason = !status.equals("ok") || errors(collector) ? "errors"
                        : changed || outputs != null ? "changed-trees"
                        : collector.fields.stream().anyMatch(field -> field != null
                                && field.contains(AnnotatedRoots.class.getName())) ? "messages" : null;
            }
            if (reason != null) {
                trace.count("full." + reason);
                restore(backup);
                return process(options, files, classNames, capture, forwardErr, false, trace);
            }
            rewritten.clear();
            origins.clear();
            trace.annotated = roots.description();
            trace.count("annotated.units", roots.size());
            trace.count("annotated.roots", trace.annotated.length - roots.supported() - 1);
            trace.count("annotated.read", collector.units);
            if (capture) {
                stdout.writeBytes(routed[0].buffer.toByteArray());
                out.write(routed[1].buffer.toString(routed[1].original.charset()));
            } else {
                routed[1].replay();
                routed[0].replay();
            }
        }
        if (status.equals("skip") && (errors(collector) || out.getBuffer().length() > 0
                || werror(options, collector))) {
            trace.count("skip.diagnostics");
            status = "fallback";
        }
        if (status.equals("skip") && routed != null) {
            for (Routed r : routed) {
                r.replay();
            }
        }
        if (status.equals("fallback")) {
            verdict(true);
            return process(options, files, classNames, capture, forwardErr, false, trace);
        }
        if (status.equals("skip") || status.equals("dropped")) {
            return result(status, collector.fields, null, List.of(), List.of(), null, List.of(), "",
                    stdout.toString(), trace, new String[0]);
        }
        if (sent[0]) {
            byte[] bytes = stdout.toByteArray();
            return result(status, collector.fields.subList(marks[0], collector.fields.size()), null, List.of(),
                    List.of(), null, List.of(), out.getBuffer().substring(marks[1]),
                    new String(bytes, marks[2], bytes.length - marks[2]), null, new String[0]);
        }
        return result(status, collector.fields, fileManager, rewritten, origins, outputs, failures, out.toString(),
                stdout.toString(), trace, collector.enters());
    }
}
