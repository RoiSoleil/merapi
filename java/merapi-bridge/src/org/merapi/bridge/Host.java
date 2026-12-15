package org.merapi.bridge;

import java.io.ByteArrayOutputStream;
import java.io.PrintStream;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import com.sun.source.util.JavacTask;
import com.sun.source.util.TaskEvent;
import com.sun.source.util.TaskListener;
import com.sun.tools.javac.api.JavacTaskImpl;
import com.sun.tools.javac.main.Main;
import java.util.Set;
import javax.tools.Diagnostic;
import javax.tools.DiagnosticListener;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;
import javax.tools.ToolProvider;

public final class Host {
    private Host() {
    }

    static String keysError;

    static final class Collector implements DiagnosticListener<JavaFileObject>, TaskListener {
        final List<String> fields = new ArrayList<>();
        final Set<String> javacKeys = javacKeys();
        boolean analysis;
        int frontErrors;
        Runnable onAnalysis;
        boolean begun;
        String scanError;
        RecordingFileManager outputs;

        @Override
        public void finished(TaskEvent e) {
            if (outputs != null && (e.getKind() == TaskEvent.Kind.ANNOTATION_PROCESSING_ROUND
                    || e.getKind() == TaskEvent.Kind.ANNOTATION_PROCESSING)) {
                outputs.scan(context);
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
            try {
                Object bundle = Class.forName("com.sun.tools.javac.resources.compiler")
                        .getConstructor().newInstance();
                return ((java.util.ResourceBundle) bundle).keySet();
            } catch (ReflectiveOperationException | RuntimeException e) {
                keysError = e.toString();
                return Set.of();
            }
        }

        @Override
        public void started(TaskEvent e) {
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
            JavaFileObject source = d.getSource();
            String path = "";
            if (source != null) {
                java.net.URI uri = source.toUri();
                path = "file".equals(uri.getScheme()) ? java.nio.file.Path.of(uri).toString() : source.getName();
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
            if (!analysis && d.getKind() == Diagnostic.Kind.ERROR) {
                frontErrors++;
            }
        }
    }

    private static final String NL = System.lineSeparator();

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

    private static void pairs(Map<String, String> map, List<String> out) {
        for (Map.Entry<String, String> e : map.entrySet()) {
            out.add(e.getKey());
            out.add(e.getValue());
        }
    }

    private static Object[] result(String status, List<String> fields, RecordingFileManager fileManager,
            List<String> rewritten, List<String> failures, String out, String stdout) {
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
            failures.toArray(new String[0])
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
        for (int i = 0; i < collector.fields.size(); i += 9) {
            if (collector.fields.get(i).equals(Diagnostic.Kind.ERROR.name())) {
                return true;
            }
        }
        return false;
    }

    private static native void verdict(boolean host);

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
        ClassLoader loader = fm.hasLocation(javax.tools.StandardLocation.ANNOTATION_PROCESSOR_PATH)
                ? fm.getClassLoader(javax.tools.StandardLocation.ANNOTATION_PROCESSOR_PATH)
                : fm.getClassLoader(javax.tools.StandardLocation.CLASS_PATH);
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
            if (loader instanceof java.io.Closeable closeable) {
                closeable.close();
            }
        }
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
                        loader = fm.getClassLoader(javax.tools.StandardLocation.CLASS_PATH);
                    }
                    if (loader == null || !typeUseOnly(loader, candidate)) {
                        return true;
                    }
                }
            }
            return false;
        } finally {
            if (loader instanceof java.io.Closeable closeable) {
                closeable.close();
            }
        }
    }

    private static String[] decision(com.sun.tools.javac.util.Context context, StandardJavaFileManager fm) {
        List<String> types;
        boolean modules;
        try {
            com.sun.tools.javac.util.Options options = com.sun.tools.javac.util.Options.instance(context);
            modules = modules(options);
            types = supportedTypes(context, options, fm, modules);
        } catch (Throwable e) {
            return null;
        }
        if (types == null) {
            return null;
        }
        String[] mentions = present();
        if (mentions == null) {
            return DROPPED;
        }
        try {
            if (mentioned(types, mentions, fm)) {
                return null;
            }
        } catch (Throwable e) {
            return null;
        }
        verdict(false);
        return present() == null ? DROPPED : null;
    }

    public static Object[] probe(String[] options, String[] files, boolean capture, boolean forwardErr) {
        return process(options, files, new String[0], capture, forwardErr, true);
    }

    public static Object[] process(String[] options, String[] files, String[] classNames, boolean capture,
            boolean forwardErr) {
        return process(options, files, classNames, capture, forwardErr, false);
    }

    private static Object[] process(String[] options, String[] files, String[] classNames, boolean capture,
            boolean forwardErr, boolean probe) {
        JavaCompiler compiler = ToolProvider.getSystemJavaCompiler();
        Collector collector = new Collector();
        StringWriter out = new StringWriter();
        if (compiler == null) {
            return new Object[] {"unavailable", new String[0], new String[0], new String[0], new String[0], "", "",
                new String[0], new String[0]};
        }
        String status;
        boolean[] sent = {false};
        int[] marks = new int[3];
        List<String> rewritten = new ArrayList<>();
        List<String> failures = new ArrayList<>();
        RecordingFileManager fileManager = new RecordingFileManager();
        StandardJavaFileManager standard = null;
        PrintStream savedOut = System.out;
        ByteArrayOutputStream stdout = new ByteArrayOutputStream();
        if (capture) {
            System.setOut(new PrintStream(stdout, true));
        }
        PrintStream savedErr = System.err;
        if (forwardErr) {
            System.setErr(new PrintStream(new ErrForwarder(), true, savedErr.charset()));
        }
        try {
            standard = compiler.getStandardFileManager(collector, null, null);
            collector.outputs = fileManager;
            Iterable<? extends JavaFileObject> units = standard.getJavaFileObjects(files);
            JavaCompiler.CompilationTask task = compiler.getTask(out, standard, collector,
                    Arrays.asList(options), classNames.length == 0 ? null : Arrays.asList(classNames), units);
            Reemitter reemitter = null;
            if (task instanceof com.sun.tools.javac.api.BasicJavacTask basic) {
                collector.context = basic.getContext();
            }
            if (task instanceof JavacTask javacTask) {
                javacTask.addTaskListener(collector);
                reemitter = new Reemitter(javacTask);
                if (reemitter.available()) {
                    javacTask.addTaskListener(reemitter);
                } else {
                    reemitter = null;
                }
            }
            Reemitter edits = reemitter;
            RecordingFileManager recorded = fileManager;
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
                early(result("ok", new ArrayList<>(collector.fields), recorded, done, failed, out.toString(),
                        stdout.toString()));
                sent[0] = true;
                marks[0] = collector.fields.size();
                marks[1] = out.getBuffer().length();
                marks[2] = stdout.size();
            };
            String[] present = probe && task instanceof JavacTaskImpl impl ? decision(impl.getContext(), standard)
                    : null;
            if (present == DROPPED) {
                status = "dropped";
            } else {
                if (probe) {
                    verdict(true);
                }
                Main.Result outcome = task instanceof JavacTaskImpl impl ? impl.doCall()
                        : task.call() ? Main.Result.OK : Main.Result.ERROR;
                boolean success = outcome.isOK();
                if (fileManager.error != null) {
                    throw new IllegalStateException("Merapi cannot read the files written by the Filer: "
                            + fileManager.error);
                }
                boolean parallel = Arrays.asList(options).contains("-XDshould-stop.ifNoError=FLOW");
                status = switch (outcome) {
                    case ABNORMAL -> "abnormal";
                    case SYSERR -> "syserr";
                    default -> success || (parallel && collector.analysis && collector.frontErrors == 0) ? "ok"
                            : "error";
                };
                if (keysError != null) {
                    out.write("warning: Merapi cannot read javac's diagnostic keys (" + keysError
                            + "); javac's diagnostics from the host may be reported twice" + NL);
                }
                if (reemitter != null && status.equals("ok") && !sent[0]) {
                    pairs(reemitter.results(), rewritten);
                    pairs(reemitter.failures, failures);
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
            }
            if (forwardErr) {
                System.err.flush();
                System.setErr(savedErr);
            }
            if (standard != null) {
                try {
                    standard.close();
                } catch (java.io.IOException e) {
                    out.write(e.toString());
                }
            }
        }
        if (status.equals("dropped")) {
            return result(status, collector.fields, null, List.of(), List.of(), "", stdout.toString());
        }
        if (sent[0]) {
            byte[] bytes = stdout.toByteArray();
            return result(status, collector.fields.subList(marks[0], collector.fields.size()), null, List.of(),
                    List.of(), out.getBuffer().substring(marks[1]),
                    new String(bytes, marks[2], bytes.length - marks[2]));
        }
        return result(status, collector.fields, fileManager, rewritten, failures, out.toString(), stdout.toString());
    }
}
